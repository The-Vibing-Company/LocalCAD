use crate::model::scene::{SceneDocument, Transform3D};
use glam::{EulerRot, Mat4, Quat, Vec3};
use uuid::Uuid;

const MAX_HISTORY_STEPS: usize = 200;

#[derive(Debug, Clone)]
pub struct HistorySnapshot {
    pub doc: SceneDocument,
    pub selected_ids: Vec<Uuid>,
    pub editing_group_id: Option<Uuid>,
}

#[derive(Debug, Default)]
pub struct HistoryStack {
    undo_stack: Vec<HistorySnapshot>,
    redo_stack: Vec<HistorySnapshot>,
    pending_tx: Option<HistorySnapshot>,
}

impl HistoryStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_tx = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn push(&mut self, doc: &SceneDocument, selected_ids: &[Uuid], editing_group_id: Option<Uuid>) {
        self.redo_stack.clear();
        self.undo_stack.push(HistorySnapshot {
            doc: doc.clone(),
            selected_ids: selected_ids.to_vec(),
            editing_group_id,
        });
        if self.undo_stack.len() > MAX_HISTORY_STEPS {
            self.undo_stack.remove(0);
        }
    }

    /// Begin a continuous transaction (e.g., drag or slider scrub). Only commits when `commit_transaction` runs.
    pub fn begin_transaction(
        &mut self,
        doc: &SceneDocument,
        selected_ids: &[Uuid],
        editing_group_id: Option<Uuid>,
    ) {
        if self.pending_tx.is_none() {
            self.pending_tx = Some(HistorySnapshot {
                doc: doc.clone(),
                selected_ids: selected_ids.to_vec(),
                editing_group_id,
            });
        }
    }

    pub fn commit_transaction(&mut self, current_doc: &SceneDocument) {
        if let Some(snap) = self.pending_tx.take() {
            if &snap.doc != current_doc {
                self.redo_stack.clear();
                self.undo_stack.push(snap);
                if self.undo_stack.len() > MAX_HISTORY_STEPS {
                    self.undo_stack.remove(0);
                }
            }
        }
    }

    pub fn cancel_transaction(&mut self) {
        self.pending_tx = None;
    }

    pub fn undo(
        &mut self,
        current_doc: &mut SceneDocument,
        selected_ids: &mut Vec<Uuid>,
        editing_group_id: &mut Option<Uuid>,
    ) -> bool {
        self.pending_tx = None;
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(HistorySnapshot {
            doc: current_doc.clone(),
            selected_ids: selected_ids.clone(),
            editing_group_id: *editing_group_id,
        });
        *current_doc = prev.doc;
        *selected_ids = prev.selected_ids;
        *editing_group_id = prev.editing_group_id;
        true
    }

    pub fn redo(
        &mut self,
        current_doc: &mut SceneDocument,
        selected_ids: &mut Vec<Uuid>,
        editing_group_id: &mut Option<Uuid>,
    ) -> bool {
        self.pending_tx = None;
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(HistorySnapshot {
            doc: current_doc.clone(),
            selected_ids: selected_ids.clone(),
            editing_group_id: *editing_group_id,
        });
        *current_doc = next.doc;
        *selected_ids = next.selected_ids;
        *editing_group_id = next.editing_group_id;
        true
    }
}

/// Tracks Tinkercad's "Smart Duplicate & Repeat" (Ctrl+D)
#[derive(Debug, Default, Clone)]
pub struct SmartRepeatState {
    pub tracked_id: Option<Uuid>,
    pub initial_transform: Option<Transform3D>,
    pub delta_pos: Vec3,
    pub delta_rot: Quat,
    pub delta_scale: Vec3,
    pub has_delta: bool,
}

impl SmartRepeatState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn record_duplicate(&mut self, new_id: Uuid, current: &Transform3D, reuse_delta: bool) {
        if !reuse_delta {
            self.delta_pos = Vec3::ZERO;
            self.delta_rot = Quat::IDENTITY;
            self.delta_scale = Vec3::ONE;
            self.has_delta = false;
        }
        self.tracked_id = Some(new_id);
        self.initial_transform = Some(*current);
    }

    /// Computes delta from initial duplicate transform to its current modified transform,
    /// then returns the next repeated transform.
    pub fn compute_next_transform(&mut self, current_of_tracked: &Transform3D) -> Transform3D {
        if let Some(init) = self.initial_transform {
            let dp = current_of_tracked.pos_vec() - init.pos_vec();
            let q_init = Quat::from_euler(EulerRot::XYZ, init.rotation[0], init.rotation[1], init.rotation[2]);
            let q_curr = Quat::from_euler(
                EulerRot::XYZ,
                current_of_tracked.rotation[0],
                current_of_tracked.rotation[1],
                current_of_tracked.rotation[2],
            );
            let dq = q_curr * q_init.inverse();
            let ds = Vec3::new(
                if init.scale[0].abs() > 1e-5 { current_of_tracked.scale[0] / init.scale[0] } else { 1.0 },
                if init.scale[1].abs() > 1e-5 { current_of_tracked.scale[1] / init.scale[1] } else { 1.0 },
                if init.scale[2].abs() > 1e-5 { current_of_tracked.scale[2] / init.scale[2] } else { 1.0 },
            );

            let moved = dp.length_squared() > 1e-6
                || dq.angle_between(Quat::IDENTITY) > 1e-4
                || (ds - Vec3::ONE).length_squared() > 1e-6;

            if moved {
                self.delta_pos = dp;
                self.delta_rot = dq;
                self.delta_scale = ds;
                self.has_delta = true;
            }
        }

        if !self.has_delta {
            return *current_of_tracked;
        }

        let q_curr = Quat::from_euler(
            EulerRot::XYZ,
            current_of_tracked.rotation[0],
            current_of_tracked.rotation[1],
            current_of_tracked.rotation[2],
        );
        let next_q = (self.delta_rot * q_curr).normalize();
        let (rx, ry, rz) = next_q.to_euler(EulerRot::XYZ);
        let next_pos = current_of_tracked.pos_vec() + self.delta_pos;
        let next_scale = current_of_tracked.scale_vec() * self.delta_scale;
        let _ = Mat4::IDENTITY;

        Transform3D {
            position: next_pos.to_array(),
            rotation: [rx, ry, rz],
            scale: next_scale.to_array(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode};

    #[test]
    fn undo_redo_roundtrip() {
        let mut doc = SceneDocument::new_empty();
        let mut sel = Vec::new();
        let mut edit_grp = None;
        let mut history = HistoryStack::new();

        history.push(&doc, &sel, edit_grp);
        let id = doc.add_root_node(SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::ZERO));
        sel.push(id);
        assert_eq!(doc.root_ids.len(), 1);

        assert!(history.undo(&mut doc, &mut sel, &mut edit_grp));
        assert_eq!(doc.root_ids.len(), 0);
        assert!(sel.is_empty());

        assert!(history.redo(&mut doc, &mut sel, &mut edit_grp));
        assert_eq!(doc.root_ids.len(), 1);
        assert_eq!(sel, vec![id]);
    }

    #[test]
    fn smart_repeat_chains_translation_and_rotation() {
        let mut sr = SmartRepeatState::default();
        let t0 = Transform3D::default();
        let id1 = Uuid::new_v4();
        sr.record_duplicate(id1, &t0, false);

        // User moves id1 by (+10, 0, 0) and rotates Z by 30 deg
        let t1 = Transform3D {
            position: [10.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 30.0_f32.to_radians()],
            scale: [1.0, 1.0, 1.0],
        };
        let t2 = sr.compute_next_transform(&t1);
        assert!((t2.position[0] - 20.0).abs() < 1e-4);
        assert!((t2.rotation[2] - 60.0_f32.to_radians()).abs() < 1e-4);

        let id2 = Uuid::new_v4();
        sr.record_duplicate(id2, &t2, true);
        let t3 = sr.compute_next_transform(&t2);
        assert!((t3.position[0] - 30.0).abs() < 1e-4);
        assert!((t3.rotation[2] - 90.0_f32.to_radians()).abs() < 1e-4);
    }
}
