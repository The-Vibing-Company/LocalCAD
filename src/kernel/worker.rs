use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui;
use uuid::Uuid;

use crate::kernel::csg::{evaluate_node_local, node_content_hash};
use crate::kernel::mesh::TriMesh;
use crate::model::scene::SceneNode;

pub struct EvalRequest {
    pub generation: u64,
    pub node_id: Uuid,
    pub hash: u64,
    pub node: SceneNode,
}

pub struct EvalResult {
    pub generation: u64,
    pub node_id: Uuid,
    pub hash: u64,
    pub mesh: TriMesh,
}

pub struct CsgWorker {
    tx: Sender<EvalRequest>,
    rx: Receiver<EvalResult>,
    pending_hashes: HashMap<Uuid, u64>,
    generation_counter: u64,
}

impl CsgWorker {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<EvalRequest>();
        let (res_tx, res_rx) = mpsc::channel::<EvalResult>();

        thread::Builder::new()
            .name("localcad-csg".to_string())
            .spawn(move || {
                let mut cache: HashMap<u64, TriMesh> = HashMap::new();
                while let Ok(first) = req_rx.recv() {
                    // Drain queued requests so we keep only the latest request per node_id
                    let mut latest: HashMap<Uuid, EvalRequest> = HashMap::new();
                    let mut order: Vec<Uuid> = Vec::new();
                    order.push(first.node_id);
                    latest.insert(first.node_id, first);

                    while let Ok(req) = req_rx.try_recv() {
                        if !latest.contains_key(&req.node_id) {
                            order.push(req.node_id);
                        }
                        latest.insert(req.node_id, req);
                    }

                    for id in order {
                        if let Some(req) = latest.remove(&id) {
                            let mesh = if let Some(cached) = cache.get(&req.hash) {
                                cached.clone()
                            } else {
                                let m = evaluate_node_local(&req.node);
                                if cache.len() > 256 {
                                    cache.clear();
                                }
                                cache.insert(req.hash, m.clone());
                                m
                            };
                            let _ = res_tx.send(EvalResult {
                                generation: req.generation,
                                node_id: req.node_id,
                                hash: req.hash,
                                mesh,
                            });
                            ctx.request_repaint();
                        }
                    }
                }
            })
            .expect("failed to spawn CSG worker thread");

        Self {
            tx: req_tx,
            rx: res_rx,
            pending_hashes: HashMap::new(),
            generation_counter: 0,
        }
    }

    pub fn request_eval(&mut self, node: &SceneNode) {
        let hash = node_content_hash(node);
        let id = node.id();
        if self.pending_hashes.get(&id).copied() == Some(hash) {
            return;
        }
        self.pending_hashes.insert(id, hash);
        self.generation_counter += 1;
        let _ = self.tx.send(EvalRequest {
            generation: self.generation_counter,
            node_id: id,
            hash,
            node: node.clone(),
        });
    }

    /// Evaluate synchronously for immediate startup or first-frame placement of simple primitives
    pub fn evaluate_sync(&mut self, node: &SceneNode) -> (u64, TriMesh) {
        let hash = node_content_hash(node);
        self.pending_hashes.insert(node.id(), hash);
        (hash, evaluate_node_local(node))
    }

    pub fn poll_results(&mut self) -> Vec<EvalResult> {
        let mut out = Vec::new();
        while let Ok(res) = self.rx.try_recv() {
            out.push(res);
        }
        out
    }
}
