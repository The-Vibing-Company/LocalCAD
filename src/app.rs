use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Pos2, Rect, Stroke, TextureHandle};
use glam::{Mat4, Vec3};
use uuid::Uuid;

use crate::gizmos::handles::{
    apply_exact_dimension_edit, build_selection_lines, intersect_ray_plane,
    paint_gizmos_and_overlays, DimField, DimensionEdit, HandleKind,
};
use crate::gizmos::interaction::{
    handle_keyboard_shortcuts, handle_viewport_pointer, InteractionEvent, PointerAction,
};
use crate::gizmos::tools::{node_world_aabb, selection_aabb, ActiveTool, AlignSlot, Axis3};
use crate::io::glb::export_glb;
use crate::io::obj::{export_obj_and_mtl, import_obj};
use crate::io::project::{
    delete_project_on_disk, export_lcad_zip, import_lcad_zip, list_projects, load_custom_shapes,
    load_favorites, load_project_from_disk, save_custom_shapes, save_favorites,
    save_project_to_disk, ProjectSummary,
};
use crate::io::stl::{export_binary_stl, import_stl};
use crate::io::svg::{export_svg_slice, import_svg_contours};
use crate::io::threemf::export_3mf;
use crate::kernel::csg::{evaluate_node_manifold_world, evaluate_node_world};
use crate::kernel::mesh::TriMesh;
use crate::kernel::worker::CsgWorker;
use crate::model::history::{HistoryStack, SmartRepeatState};
use crate::model::palette::ACCENT_BLUE;
use crate::model::scene::{
    snap_value, CustomShapeAsset, GroupNode, PrimitiveNode, PrimitiveType, SceneDocument,
    SceneNode, ShapeMode, ShapeParams, Transform3D, WorkplaneFrame,
};
use crate::renderer::camera::Camera;
use crate::renderer::thumbnails::{
    build_catalog_thumbnails, render_scene_png_thumbnail, CatalogThumbKey,
};
use crate::renderer::viewport::{
    init_viewport_gpu, make_paint_callback, DrawNodeItem, LineVertex, ViewportPaintCallback,
};
use crate::ui::grid_bar::show_grid_bar;
use crate::ui::inspector::show_shape_inspector;
use crate::ui::modals::{show_active_modal, ExportFormat, ExportScope, ModalKind};
use crate::ui::scribble::{show_scribble_modal, ScribbleAction, ScribbleEditorState};
use crate::ui::shapes_panel::{show_shapes_panel, DragSpawnPayload, ShapeCategory};
use crate::ui::sketch::{show_sketch_modal, SketchAction, SketchEditorState};
use crate::ui::theme::apply_tinkercad_theme;
use crate::ui::top_bar::show_top_bars;
use crate::ui::view_cube::show_view_cube_and_nav;

struct EditingGroupContext {
    group_id: Uuid,
    original_group: GroupNode,
    saved_root_ids: Vec<Uuid>,
    saved_nodes: HashMap<Uuid, SceneNode>,
}

pub struct LocalCadApp {
    doc: SceneDocument,
    selected_ids: Vec<Uuid>,
    clipboard: Vec<SceneNode>,
    history: HistoryStack,
    smart_repeat: SmartRepeatState,
    editing_group: Option<EditingGroupContext>,

    workplane: WorkplaneFrame,
    active_tool: ActiveTool,
    camera: Camera,

    csg_worker: CsgWorker,
    meshes: HashMap<Uuid, Arc<TriMesh>>,
    mesh_hashes: HashMap<Uuid, u64>,
    raw_meshes_cache: HashMap<Uuid, TriMesh>,

    catalog_thumbs: HashMap<CatalogThumbKey, TextureHandle>,
    favorites: Vec<(PrimitiveType, ShapeMode)>,
    custom_shapes: Vec<CustomShapeAsset>,
    projects_cache: Vec<ProjectSummary>,

    // Interaction state
    pointer_action: PointerAction,
    hovered_handle: Option<HandleKind>,
    dim_edit: Option<DimensionEdit>,
    align_ref_id: Option<Uuid>,
    hovered_align: Option<(Axis3, AlignSlot)>,
    hovered_mirror: Option<Axis3>,
    workplane_hover: Option<(Vec3, Vec3)>,
    dragging_cube: bool,
    last_cube_pos: Pos2,

    // UI state
    renaming_project: bool,
    shapes_collapsed: bool,
    shape_category: ShapeCategory,
    shape_search: String,
    inspector_collapsed: bool,
    color_picker_open: bool,
    custom_color_tab: bool,
    hex_input: String,
    pending_drag_spawn: Option<DragSpawnPayload>,
    pending_spawn_pos: Vec3,
    scribble_modal: Option<ScribbleEditorState>,
    sketch_modal: Option<SketchEditorState>,
    modal: ModalKind,

    // Auto-save & timing
    last_frame_time: Instant,
    dirty_since: Option<Instant>,
}

impl LocalCadApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_tinkercad_theme(&cc.egui_ctx);
        init_viewport_gpu(cc);

        let catalog_thumbs = build_catalog_thumbnails(&cc.egui_ctx);
        let favorites = load_favorites();
        let custom_shapes = load_custom_shapes();
        let projects_cache = list_projects(&cc.egui_ctx);

        // Open most recent project or start fresh
        let doc = projects_cache
            .first()
            .and_then(|p| load_project_from_disk(p.meta.id).ok())
            .unwrap_or_else(SceneDocument::new_empty);

        let mut csg_worker = CsgWorker::spawn(cc.egui_ctx.clone());
        let mut meshes = HashMap::new();
        let mut mesh_hashes = HashMap::new();
        let mut raw_meshes_cache = HashMap::new();
        for &id in &doc.root_ids {
            if let Some(node) = doc.nodes.get(&id) {
                let (h, m) = csg_worker.evaluate_sync(node);
                raw_meshes_cache.insert(id, m.clone());
                meshes.insert(id, Arc::new(m));
                mesh_hashes.insert(id, h);
            }
        }

        Self {
            doc,
            selected_ids: Vec::new(),
            clipboard: Vec::new(),
            history: HistoryStack::new(),
            smart_repeat: SmartRepeatState::default(),
            editing_group: None,
            workplane: WorkplaneFrame::default(),
            active_tool: ActiveTool::Select,
            camera: Camera::default(),
            csg_worker,
            meshes,
            mesh_hashes,
            raw_meshes_cache,
            catalog_thumbs,
            favorites,
            custom_shapes,
            projects_cache,
            pointer_action: PointerAction::None,
            hovered_handle: None,
            dim_edit: None,
            align_ref_id: None,
            hovered_align: None,
            hovered_mirror: None,
            workplane_hover: None,
            dragging_cube: false,
            last_cube_pos: Pos2::ZERO,
            renaming_project: false,
            shapes_collapsed: false,
            shape_category: ShapeCategory::BasicShapes,
            shape_search: String::new(),
            inspector_collapsed: false,
            color_picker_open: false,
            custom_color_tab: false,
            hex_input: "#E84C3D".to_string(),
            pending_drag_spawn: None,
            pending_spawn_pos: Vec3::ZERO,
            scribble_modal: None,
            sketch_modal: None,
            modal: ModalKind::None,
            last_frame_time: Instant::now(),
            dirty_since: None,
        }
    }

    fn mark_dirty(&mut self) {
        self.dirty_since = Some(Instant::now());
        for &id in &self.doc.root_ids {
            if let Some(node) = self.doc.nodes.get(&id) {
                self.csg_worker.request_eval(node);
            }
        }
    }

    fn spawn_payload_at(&mut self, payload: DragSpawnPayload, local_pos: Vec3) {
        let mut node = match payload {
            DragSpawnPayload::Primitive(kind, mode) => {
                if kind == PrimitiveType::Scribble {
                    self.pending_spawn_pos = local_pos;
                    self.scribble_modal = Some(ScribbleEditorState::open_for(None, Vec::new(), Vec::new(), 10.0));
                    return;
                }
                if kind == PrimitiveType::ExtrudeSketch {
                    self.pending_spawn_pos = local_pos;
                    self.sketch_modal = Some(SketchEditorState::open_extrude(None, None));
                    return;
                }
                if kind == PrimitiveType::RevolveSketch {
                    self.pending_spawn_pos = local_pos;
                    self.sketch_modal = Some(SketchEditorState::open_revolve(None, None));
                    return;
                }
                SceneNode::new_primitive(kind, mode, Vec3::ZERO)
            }
            DragSpawnPayload::Custom(asset) => asset.node.clone_with_fresh_ids(),
        };

        let world_pos = self.workplane.local_to_world(local_pos);
        let mut mat = self.workplane.to_world_mat4();
        mat.w_axis = world_pos.extend(1.0);
        let mut t = Transform3D::from_mat4(mat);
        t.scale = node.transform().scale;
        *node.transform_mut() = t;

        self.history
            .push(&self.doc, &self.selected_ids, self.editing_group.as_ref().map(|e| e.group_id));
        let (h, mesh) = self.csg_worker.evaluate_sync(&node);
        let id = self.doc.add_root_node(node);
        self.raw_meshes_cache.insert(id, mesh.clone());
        self.meshes.insert(id, Arc::new(mesh));
        self.mesh_hashes.insert(id, h);
        self.selected_ids = vec![id];
        self.smart_repeat.reset();
        self.dirty_since = Some(Instant::now());
    }

    fn process_events(&mut self, events: Vec<InteractionEvent>, ctx: &egui::Context) {
        for ev in events {
            match ev {
                InteractionEvent::CommitHistory => {
                    self.mark_dirty();
                }
                InteractionEvent::Undo => {
                    if self.editing_group.is_some() {
                        self.exit_group_edit();
                    }
                    let mut eg = None;
                    if self.history.undo(&mut self.doc, &mut self.selected_ids, &mut eg) {
                        self.mark_dirty();
                    }
                }
                InteractionEvent::Redo => {
                    if self.editing_group.is_some() {
                        self.exit_group_edit();
                    }
                    let mut eg = None;
                    if self.history.redo(&mut self.doc, &mut self.selected_ids, &mut eg) {
                        self.mark_dirty();
                    }
                }
                InteractionEvent::CopySelection => {
                    self.clipboard = self
                        .selected_ids
                        .iter()
                        .filter_map(|id| self.doc.nodes.get(id).cloned())
                        .collect();
                }
                InteractionEvent::PasteClipboard => {
                    if !self.clipboard.is_empty() {
                        self.history.push(&self.doc, &self.selected_ids, None);
                        let mut new_sel = Vec::new();
                        for orig in &self.clipboard {
                            let mut c = orig.clone_with_fresh_ids();
                            let p = c.transform().pos_vec() + self.workplane.x_vec() * 10.0 + self.workplane.y_vec() * 10.0;
                            c.transform_mut().set_pos(p);
                            let id = self.doc.add_root_node(c);
                            new_sel.push(id);
                        }
                        self.selected_ids = new_sel;
                        self.mark_dirty();
                    }
                }
                InteractionEvent::DuplicateSelection => {
                    if !self.selected_ids.is_empty() {
                        self.history.push(&self.doc, &self.selected_ids, None);
                        if self.selected_ids.len() == 1
                            && self.smart_repeat.tracked_id == Some(self.selected_ids[0])
                        {
                            let src_id = self.selected_ids[0];
                            if let Some(orig) = self.doc.nodes.get(&src_id).cloned() {
                                let next_t = self.smart_repeat.compute_next_transform(orig.transform());
                                let mut cloned = orig.clone_with_fresh_ids();
                                *cloned.transform_mut() = next_t;
                                let cid = self.doc.add_root_node(cloned);
                                self.smart_repeat.record_duplicate(cid, &next_t, true);
                                self.selected_ids = vec![cid];
                            }
                        } else {
                            let mut new_sel = Vec::new();
                            for &id in &self.selected_ids {
                                if let Some(orig) = self.doc.nodes.get(&id).cloned() {
                                    let cloned = orig.clone_with_fresh_ids();
                                    let t = *cloned.transform();
                                    let cid = self.doc.add_root_node(cloned);
                                    new_sel.push(cid);
                                    if self.selected_ids.len() == 1 {
                                        self.smart_repeat.record_duplicate(cid, &t, false);
                                    }
                                }
                            }
                            self.selected_ids = new_sel;
                        }
                        self.mark_dirty();
                    }
                }
                InteractionEvent::DeleteSelection => {
                    if !self.selected_ids.is_empty() {
                        self.history.push(&self.doc, &self.selected_ids, None);
                        for id in self.selected_ids.drain(..) {
                            if let Some(n) = self.doc.nodes.get(&id) {
                                if !n.locked() {
                                    self.doc.remove_root_node(id);
                                    self.meshes.remove(&id);
                                    self.raw_meshes_cache.remove(&id);
                                }
                            }
                        }
                        self.smart_repeat.reset();
                        self.mark_dirty();
                    }
                }
                InteractionEvent::GroupSelection => {
                    if self.selected_ids.len() >= 2 {
                        self.history.push(&self.doc, &self.selected_ids, None);
                        let mut children = Vec::new();
                        let mut first_col = [232, 76, 61];
                        let mut any_solid = false;
                        for &id in &self.selected_ids {
                            if let Some(n) = self.doc.remove_root_node(id) {
                                if n.mode() == ShapeMode::Solid && !any_solid {
                                    first_col = n.color();
                                    any_solid = true;
                                }
                                children.push(n);
                                self.meshes.remove(&id);
                                self.raw_meshes_cache.remove(&id);
                            }
                        }
                        let mode = if any_solid { ShapeMode::Solid } else { ShapeMode::Hole };
                        let group = SceneNode::Group(GroupNode {
                            id: Uuid::new_v4(),
                            name: "Group".to_string(),
                            mode,
                            color: first_col,
                            multicolor: false,
                            transparent: false,
                            locked: false,
                            hidden: false,
                            transform: Transform3D::default(),
                            children,
                        });
                        let (h, mesh) = self.csg_worker.evaluate_sync(&group);
                        let gid = self.doc.add_root_node(group);
                        self.raw_meshes_cache.insert(gid, mesh.clone());
                        self.meshes.insert(gid, Arc::new(mesh));
                        self.mesh_hashes.insert(gid, h);
                        self.selected_ids = vec![gid];
                        self.dirty_since = Some(Instant::now());
                    }
                }
                InteractionEvent::UngroupSelection => {
                    let has_group = self
                        .selected_ids
                        .iter()
                        .any(|id| matches!(self.doc.nodes.get(id), Some(SceneNode::Group(_))));
                    if has_group {
                        self.history.push(&self.doc, &self.selected_ids, None);
                        let mut next_sel = Vec::new();
                        for id in self.selected_ids.drain(..) {
                            if let Some(SceneNode::Group(g)) = self.doc.remove_root_node(id) {
                                self.meshes.remove(&id);
                                self.raw_meshes_cache.remove(&id);
                                let parent_mat = g.transform.to_mat4();
                                for mut child in g.children {
                                    let child_world = Transform3D::from_mat4(parent_mat * child.transform().to_mat4());
                                    *child.transform_mut() = child_world;
                                    let cid = self.doc.add_root_node(child);
                                    next_sel.push(cid);
                                }
                            } else {
                                next_sel.push(id);
                            }
                        }
                        self.selected_ids = next_sel;
                        self.mark_dirty();
                    }
                }
                InteractionEvent::FitSelection => {
                    if let Some((min, max)) = selection_aabb(&self.doc, &self.selected_ids, &self.raw_meshes_cache, None) {
                        self.camera.fit_aabb(min, max);
                    } else if let Some((min, max)) = selection_aabb(&self.doc, &self.doc.root_ids, &self.raw_meshes_cache, None) {
                        self.camera.fit_aabb(min, max);
                    } else {
                        self.camera.reset_home();
                    }
                }
                InteractionEvent::DropToWorkplane => {
                    if !self.selected_ids.is_empty() {
                        self.history.push(&self.doc, &self.selected_ids, None);
                        for &id in &self.selected_ids {
                            if let (Some(n), Some(m)) = (self.doc.nodes.get(&id), self.raw_meshes_cache.get(&id)) {
                                if n.locked() { continue; }
                                let (lmin, _) = node_world_aabb(m, n.transform().to_mat4(), Some(&self.workplane));
                                let delta = self.workplane.normal_vec() * (-lmin.z);
                                if let Some(nm) = self.doc.nodes.get_mut(&id) {
                                    let p = nm.transform().pos_vec() + delta;
                                    nm.transform_mut().set_pos(p);
                                }
                            }
                        }
                        self.mark_dirty();
                    }
                }
                InteractionEvent::ShowAllHidden => {
                    self.history.push(&self.doc, &self.selected_ids, None);
                    for node in self.doc.nodes.values_mut() {
                        node.set_hidden(false);
                    }
                    self.mark_dirty();
                }
                InteractionEvent::RequestOpenGroup(gid) => {
                    self.enter_group_edit(gid);
                }
                InteractionEvent::ExitGroupEdit => {
                    self.exit_group_edit();
                }
                InteractionEvent::OpenExtrudeSketch => {
                    self.pending_spawn_pos = Vec3::ZERO;
                    self.sketch_modal = Some(SketchEditorState::open_extrude(None, None));
                }
                InteractionEvent::OpenRevolveSketch => {
                    self.pending_spawn_pos = Vec3::ZERO;
                    self.sketch_modal = Some(SketchEditorState::open_revolve(None, None));
                }
                InteractionEvent::OpenScribble => {
                    self.pending_spawn_pos = Vec3::ZERO;
                    self.scribble_modal = Some(ScribbleEditorState::open_for(None, Vec::new(), Vec::new(), 10.0));
                }
            }
        }
        let _ = ctx;
    }

    fn enter_group_edit(&mut self, gid: Uuid) {
        if self.editing_group.is_some() {
            return;
        }
        let Some(SceneNode::Group(g)) = self.doc.nodes.get(&gid).cloned() else {
            return;
        };
        let saved_root_ids = self.doc.root_ids.clone();
        let saved_nodes = self.doc.nodes.clone();
        self.doc.remove_root_node(gid);
        let parent_mat = g.transform.to_mat4();
        self.selected_ids.clear();
        for mut child in g.children.clone() {
            let wt = Transform3D::from_mat4(parent_mat * child.transform().to_mat4());
            *child.transform_mut() = wt;
            let cid = self.doc.add_root_node(child);
            self.selected_ids.push(cid);
        }
        self.editing_group = Some(EditingGroupContext {
            group_id: gid,
            original_group: g,
            saved_root_ids,
            saved_nodes,
        });
        self.mark_dirty();
    }

    fn exit_group_edit(&mut self) {
        let Some(ctx_grp) = self.editing_group.take() else {
            return;
        };
        // Collect edited children back into group
        let mut new_children = Vec::new();
        let inv_parent = ctx_grp.original_group.transform.to_mat4().inverse();
        for &id in &self.doc.root_ids {
            if !ctx_grp.saved_nodes.contains_key(&id) {
                if let Some(mut n) = self.doc.nodes.remove(&id) {
                    let lt = Transform3D::from_mat4(inv_parent * n.transform().to_mat4());
                    *n.transform_mut() = lt;
                    new_children.push(n);
                }
            }
        }
        self.doc.root_ids = ctx_grp.saved_root_ids;
        self.doc.nodes = ctx_grp.saved_nodes;
        let mut updated_group = ctx_grp.original_group;
        updated_group.children = new_children;
        self.doc.nodes.insert(ctx_grp.group_id, SceneNode::Group(updated_group));
        self.selected_ids = vec![ctx_grp.group_id];
        self.mark_dirty();
    }

    fn perform_export(&mut self, fmt: ExportFormat, scope: ExportScope) {
        let target_ids: Vec<Uuid> = match scope {
            ExportScope::Everything => self.doc.root_ids.clone(),
            ExportScope::Selected => self.selected_ids.clone(),
        };
        let nodes: Vec<SceneNode> = target_ids
            .iter()
            .filter_map(|id| self.doc.nodes.get(id).cloned())
            .filter(|n| !n.hidden() && (scope == ExportScope::Selected || n.mode() == ShapeMode::Solid))
            .collect();
        if nodes.is_empty() {
            if let ModalKind::Export { ref mut status, .. } = self.modal {
                *status = Some("Nothing to export (no visible solid shapes).".to_string());
            }
            return;
        }

        let ext = match fmt {
            ExportFormat::Stl => "stl",
            ExportFormat::Obj => "obj",
            ExportFormat::Glb => "glb",
            ExportFormat::ThreeMf => "3mf",
            ExportFormat::Svg => "svg",
        };
        let default_name = format!("{}.{ext}", self.doc.name.replace(' ', "_"));
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(ext.to_uppercase(), &[ext])
            .save_file()
        else {
            return;
        };

        let world_meshes: Vec<(String, TriMesh)> = nodes
            .iter()
            .map(|n| (n.name().to_string(), evaluate_node_world(n)))
            .collect();

        let result: Result<(), String> = match fmt {
            ExportFormat::Stl => {
                let refs: Vec<&TriMesh> = world_meshes.iter().map(|(_, m)| m).collect();
                std::fs::write(&path, export_binary_stl(&refs)).map_err(|e| e.to_string())
            }
            ExportFormat::Obj => {
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
                let refs: Vec<(&str, &TriMesh)> = world_meshes.iter().map(|(n, m)| (n.as_str(), m)).collect();
                let (obj, mtl) = export_obj_and_mtl(&refs, stem);
                let mtl_path = path.with_extension("mtl");
                std::fs::write(&mtl_path, mtl)
                    .and_then(|_| std::fs::write(&path, obj))
                    .map_err(|e| e.to_string())
            }
            ExportFormat::Glb => {
                let refs: Vec<(&str, &TriMesh)> = world_meshes.iter().map(|(n, m)| (n.as_str(), m)).collect();
                std::fs::write(&path, export_glb(&refs)).map_err(|e| e.to_string())
            }
            ExportFormat::ThreeMf => {
                let refs: Vec<(&str, &TriMesh)> = world_meshes.iter().map(|(n, m)| (n.as_str(), m)).collect();
                export_3mf(&refs).and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string()))
            }
            ExportFormat::Svg => {
                let mans: Vec<_> = nodes.iter().map(evaluate_node_manifold_world).collect();
                let svg = export_svg_slice(&mans);
                std::fs::write(&path, svg).map_err(|e| e.to_string())
            }
        };

        if let ModalKind::Export { ref mut status, .. } = self.modal {
            *status = Some(match result {
                Ok(()) => format!("Exported to {}", path.display()),
                Err(e) => format!("Export failed: {e}"),
            });
        }
    }

    fn perform_import(&mut self, scale: f32, svg_height: f32) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("CAD & 3D Files", &["stl", "obj", "svg", "lcad"])
            .pick_file()
        else {
            return;
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        let res: Result<(), String> = (|| {
            match ext.as_str() {
                "lcad" => {
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    let loaded = import_lcad_zip(&bytes)?;
                    self.load_document(loaded);
                    Ok(())
                }
                "stl" => {
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    let mut sm = import_stl(&bytes)?;
                    if (scale - 1.0).abs() > 1e-4 {
                        for p in &mut sm.positions {
                            p[0] *= scale; p[1] *= scale; p[2] *= scale;
                        }
                    }
                    let mut params = ShapeParams::default_for(PrimitiveType::ImportedMesh);
                    params.imported_mesh = Some(sm);
                    let node = SceneNode::Primitive(PrimitiveNode {
                        id: Uuid::new_v4(),
                        primitive_type: PrimitiveType::ImportedMesh,
                        name: path.file_stem().and_then(|s| s.to_str()).unwrap_or("STL Mesh").to_string(),
                        mode: ShapeMode::Solid,
                        color: [142, 148, 156],
                        transparent: false,
                        locked: false,
                        hidden: false,
                        transform: Transform3D::default(),
                        params,
                    });
                    self.history.push(&self.doc, &self.selected_ids, None);
                    let id = self.doc.add_root_node(node);
                    self.selected_ids = vec![id];
                    self.mark_dirty();
                    Ok(())
                }
                "obj" => {
                    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    let mut sm = import_obj(&text)?;
                    if (scale - 1.0).abs() > 1e-4 {
                        for p in &mut sm.positions {
                            p[0] *= scale; p[1] *= scale; p[2] *= scale;
                        }
                    }
                    let mut params = ShapeParams::default_for(PrimitiveType::ImportedMesh);
                    params.imported_mesh = Some(sm);
                    let node = SceneNode::Primitive(PrimitiveNode {
                        id: Uuid::new_v4(),
                        primitive_type: PrimitiveType::ImportedMesh,
                        name: path.file_stem().and_then(|s| s.to_str()).unwrap_or("OBJ Mesh").to_string(),
                        mode: ShapeMode::Solid,
                        color: [142, 148, 156],
                        transparent: false,
                        locked: false,
                        hidden: false,
                        transform: Transform3D::default(),
                        params,
                    });
                    self.history.push(&self.doc, &self.selected_ids, None);
                    let id = self.doc.add_root_node(node);
                    self.selected_ids = vec![id];
                    self.mark_dirty();
                    Ok(())
                }
                "svg" => {
                    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    let mut contours = import_svg_contours(&text)?;
                    if (scale - 1.0).abs() > 1e-4 {
                        for c in &mut contours {
                            for p in c {
                                p[0] *= scale; p[1] *= scale;
                            }
                        }
                    }
                    let mut params = ShapeParams::default_for(PrimitiveType::SvgExtrusion);
                    params.contours = contours;
                    params.height = svg_height;
                    let node = SceneNode::Primitive(PrimitiveNode {
                        id: Uuid::new_v4(),
                        primitive_type: PrimitiveType::SvgExtrusion,
                        name: path.file_stem().and_then(|s| s.to_str()).unwrap_or("SVG Shape").to_string(),
                        mode: ShapeMode::Solid,
                        color: [59, 91, 219],
                        transparent: false,
                        locked: false,
                        hidden: false,
                        transform: Transform3D::default(),
                        params,
                    });
                    self.history.push(&self.doc, &self.selected_ids, None);
                    let id = self.doc.add_root_node(node);
                    self.selected_ids = vec![id];
                    self.mark_dirty();
                    Ok(())
                }
                _ => Err(format!("Unsupported file extension: .{ext}")),
            }
        })();

        match res {
            Ok(()) => self.modal = ModalKind::None,
            Err(e) => {
                if let ModalKind::Import { ref mut status, .. } = self.modal {
                    *status = Some(e);
                }
            }
        }
    }

    fn load_document(&mut self, doc: SceneDocument) {
        self.editing_group = None;
        self.doc = doc;
        self.selected_ids.clear();
        self.history.clear();
        self.smart_repeat.reset();
        self.meshes.clear();
        self.mesh_hashes.clear();
        self.raw_meshes_cache.clear();
        for &id in &self.doc.root_ids {
            if let Some(node) = self.doc.nodes.get(&id) {
                let (h, m) = self.csg_worker.evaluate_sync(node);
                self.raw_meshes_cache.insert(id, m.clone());
                self.meshes.insert(id, Arc::new(m));
                self.mesh_hashes.insert(id, h);
            }
        }
        self.camera.reset_home();
    }

    fn autosave_now(&mut self) {
        let mut world_meshes = Vec::new();
        for &id in &self.doc.root_ids {
            if let (Some(n), Some(m)) = (self.doc.nodes.get(&id), self.raw_meshes_cache.get(&id)) {
                if !n.hidden() {
                    world_meshes.push((m.transformed(n.transform().to_mat4()), n.mode() == ShapeMode::Hole));
                }
            }
        }
        let refs: Vec<(&TriMesh, bool)> = world_meshes.iter().map(|(m, h)| (m, *h)).collect();
        let png = render_scene_png_thumbnail(&refs, 240, 150);
        let _ = save_project_to_disk(&self.doc, Some(&png));
    }
}

impl eframe::App for LocalCadApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        let dt = (now - self.last_frame_time).as_secs_f32().min(0.1);
        self.last_frame_time = now;

        if self.camera.tick_tween(dt) {
            ctx.request_repaint();
        }

        // Poll background CSG worker results
        for res in self.csg_worker.poll_results() {
            self.raw_meshes_cache.insert(res.node_id, res.mesh.clone());
            self.meshes.insert(res.node_id, Arc::new(res.mesh));
            self.mesh_hashes.insert(res.node_id, res.hash);
        }

        // Debounced auto-save (500ms)
        if let Some(t) = self.dirty_since {
            if now.duration_since(t).as_millis() >= 500 {
                self.dirty_since = None;
                self.autosave_now();
            }
        }

        let mut events = Vec::new();

        // Keyboard shortcuts
        if handle_keyboard_shortcuts(
            &ctx,
            &mut self.doc,
            &mut self.selected_ids,
            &self.raw_meshes_cache,
            &mut self.workplane,
            &mut self.active_tool,
            &mut events,
        ) {
            self.mark_dirty();
        }

        // Top 2-tier Tinkercad Header & Action Toolbar
        let can_group = self.selected_ids.len() >= 2;
        let can_ungroup = self
            .selected_ids
            .iter()
            .any(|id| matches!(self.doc.nodes.get(id), Some(SceneNode::Group(_))));
        let has_hidden = self.doc.nodes.values().any(|n| n.hidden());
        let editing_name = self.editing_group.as_ref().map(|e| e.original_group.name.as_str());

        let top_act = show_top_bars(
            ui,
            &mut self.doc.name,
            &mut self.renaming_project,
            !self.selected_ids.is_empty(),
            can_group,
            can_ungroup,
            !self.clipboard.is_empty(),
            has_hidden,
            self.history.can_undo(),
            self.history.can_redo(),
            self.active_tool,
            self.doc.notes_visible,
            editing_name,
        );

        if top_act.open_dashboard {
            self.autosave_now();
            self.projects_cache = list_projects(&ctx);
            self.modal = ModalKind::Dashboard { search: String::new() };
        }
        if top_act.open_import {
            self.modal = ModalKind::Import { svg_height: 10.0, scale: 1.0, status: None };
        }
        if top_act.open_export {
            self.modal = ModalKind::Export {
                scope: ExportScope::Everything,
                status: None,
            };
        }
        if top_act.open_shortcuts {
            self.modal = ModalKind::Shortcuts;
        }
        if top_act.open_extrude_sketch {
            events.push(InteractionEvent::OpenExtrudeSketch);
        }
        if top_act.open_revolve_sketch {
            events.push(InteractionEvent::OpenRevolveSketch);
        }
        if top_act.open_scribble {
            events.push(InteractionEvent::OpenScribble);
        }
        if top_act.copy { events.push(InteractionEvent::CopySelection); }
        if top_act.paste { events.push(InteractionEvent::PasteClipboard); }
        if top_act.duplicate { events.push(InteractionEvent::DuplicateSelection); }
        if top_act.delete { events.push(InteractionEvent::DeleteSelection); }
        if top_act.undo { events.push(InteractionEvent::Undo); }
        if top_act.redo { events.push(InteractionEvent::Redo); }
        if top_act.show_all { events.push(InteractionEvent::ShowAllHidden); }
        if top_act.group { events.push(InteractionEvent::GroupSelection); }
        if top_act.ungroup { events.push(InteractionEvent::UngroupSelection); }
        if top_act.exit_group_edit { events.push(InteractionEvent::ExitGroupEdit); }
        if top_act.toggle_notes_visibility {
            self.doc.notes_visible = !self.doc.notes_visible;
        }
        if let Some(t) = top_act.toggle_tool {
            if t == ActiveTool::Ruler {
                self.doc.ruler.visible = !self.doc.ruler.visible;
                self.active_tool = if self.doc.ruler.visible { ActiveTool::Ruler } else { ActiveTool::Select };
            } else {
                self.active_tool = if self.active_tool == t { ActiveTool::Select } else { t };
                self.align_ref_id = None;
            }
        }

        // Right Shapes Panel
        let sp_act = show_shapes_panel(
            ui,
            &mut self.shapes_collapsed,
            &mut self.shape_category,
            &mut self.shape_search,
            &self.catalog_thumbs,
            &self.favorites,
            &self.custom_shapes,
            !self.selected_ids.is_empty(),
        );
        if let Some(payload) = sp_act.click_spawn {
            // Place cleanly at origin (or offset slightly if origin occupied)
            let off = (self.doc.root_ids.len() as f32 % 4.0) * 6.0;
            self.spawn_payload_at(payload, Vec3::new(off, off, 0.0));
        }
        if let Some(payload) = sp_act.drag_started {
            self.pending_drag_spawn = Some(payload);
        }
        if let Some(fav_key) = sp_act.toggle_favorite {
            if let Some(idx) = self.favorites.iter().position(|&x| x == fav_key) {
                self.favorites.remove(idx);
            } else {
                self.favorites.push(fav_key);
            }
            save_favorites(&self.favorites);
        }
        if sp_act.save_selection_as_shape && !self.selected_ids.is_empty() {
            if let Some(node) = self.doc.nodes.get(&self.selected_ids[0]) {
                let mut cloned = node.clone_with_fresh_ids();
                *cloned.transform_mut() = Transform3D::default();
                let asset = CustomShapeAsset {
                    id: Uuid::new_v4(),
                    name: format!("Custom {}", self.custom_shapes.len() + 1),
                    node: cloned,
                };
                self.custom_shapes.push(asset);
                save_custom_shapes(&self.custom_shapes);
            }
        }

        // Central 3D Viewport
        let mut vp_rect = Rect::NOTHING;
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::from_rgb(
                self.doc.grid.bg_color[0],
                self.doc.grid.bg_color[1],
                self.doc.grid.bg_color[2],
            )))
            .show(ui, |ui| {
                vp_rect = ui.max_rect();
                let resp = ui.allocate_rect(vp_rect, egui::Sense::click_and_drag());

                // Build draw list & overlay lines
                let mut draw_items = Vec::new();
                for &id in &self.doc.root_ids {
                    let Some(node) = self.doc.nodes.get(&id) else { continue; };
                    if node.hidden() {
                        continue;
                    }
                    if let (Some(mesh), Some(&hash)) = (self.meshes.get(&id), self.mesh_hashes.get(&id)) {
                        draw_items.push(DrawNodeItem {
                            id,
                            hash,
                            mesh: Arc::clone(mesh),
                            model: node.transform().to_mat4(),
                            is_hole: node.mode() == ShapeMode::Hole,
                            is_transparent: node.transparent(),
                            is_selected: self.selected_ids.contains(&id),
                        });
                    }
                }

                let mut lines: Vec<LineVertex> = Vec::new();
                build_selection_lines(
                    &self.doc,
                    &self.selected_ids,
                    &self.raw_meshes_cache,
                    &self.workplane,
                    &mut lines,
                );

                // Ghost preview when dragging shape from right panel
                let pointer_pos = ui.input(|i| i.pointer.hover_pos());
                if self.pending_drag_spawn.is_some() {
                    if let Some(pos) = pointer_pos {
                        if vp_rect.contains(pos) {
                            let (ro, rd) = self.camera.screen_to_ray(pos, vp_rect);
                            if let Some(pt) = intersect_ray_plane(ro, rd, self.workplane.origin_vec(), self.workplane.normal_vec()) {
                                let l = self.workplane.world_to_local(pt);
                                let sx = snap_value(l.x, self.doc.grid.snap);
                                let sy = snap_value(l.y, self.doc.grid.snap);
                                let gcol = [0.10, 0.52, 1.0, 0.9];
                                let c = Vec3::new(sx, sy, 0.0);
                                for (a, b) in [
                                    (c + Vec3::new(-10.0, -10.0, 0.0), c + Vec3::new(10.0, -10.0, 0.0)),
                                    (c + Vec3::new(10.0, -10.0, 0.0), c + Vec3::new(10.0, 10.0, 0.0)),
                                    (c + Vec3::new(10.0, 10.0, 0.0), c + Vec3::new(-10.0, 10.0, 0.0)),
                                    (c + Vec3::new(-10.0, 10.0, 0.0), c + Vec3::new(-10.0, -10.0, 0.0)),
                                ] {
                                    lines.push(LineVertex { pos: self.workplane.local_to_world(a).to_array(), color: gcol });
                                    lines.push(LineVertex { pos: self.workplane.local_to_world(b).to_array(), color: gcol });
                                }
                            }
                        }
                    }
                    if !ui.input(|i| i.pointer.any_down()) {
                        let payload = self.pending_drag_spawn.take().unwrap();
                        if let Some(pos) = pointer_pos {
                            if vp_rect.contains(pos) {
                                let (ro, rd) = self.camera.screen_to_ray(pos, vp_rect);
                                if let Some(pt) = intersect_ray_plane(ro, rd, self.workplane.origin_vec(), self.workplane.normal_vec()) {
                                    let l = self.workplane.world_to_local(pt);
                                    let sx = snap_value(l.x, self.doc.grid.snap);
                                    let sy = snap_value(l.y, self.doc.grid.snap);
                                    self.spawn_payload_at(payload, Vec3::new(sx, sy, 0.0));
                                }
                            }
                        }
                    }
                }

                let aspect = vp_rect.width() / vp_rect.height().max(1.0);
                let cb = ViewportPaintCallback {
                    viewport_rect: vp_rect,
                    view_proj: self.camera.view_proj(aspect),
                    eye_pos: self.camera.eye().to_array(),
                    workplane: self.workplane,
                    grid_width: self.doc.grid.width,
                    grid_length: self.doc.grid.length,
                    show_shadows: self.doc.grid.show_shadows,
                    bg_color: [
                        self.doc.grid.bg_color[0] as f32 / 255.0,
                        self.doc.grid.bg_color[1] as f32 / 255.0,
                        self.doc.grid.bg_color[2] as f32 / 255.0,
                    ],
                    draw_items,
                    lines,
                };
                ui.painter().add(make_paint_callback(cb));

                // Draw gizmo handles, protractor, align dots, mirror arrows, dimension badges
                let drag_gizmo = if let PointerAction::DragHandle(ref ds) = self.pointer_action {
                    Some(ds)
                } else {
                    None
                };
                let (align_hits, mirror_hits, clicked_dim) = paint_gizmos_and_overlays(
                    ui,
                    vp_rect,
                    &self.camera,
                    &self.doc,
                    &self.selected_ids,
                    &self.raw_meshes_cache,
                    &self.workplane,
                    self.active_tool,
                    self.hovered_handle,
                    drag_gizmo,
                    &mut self.dim_edit,
                    self.align_ref_id,
                    self.hovered_align,
                    self.hovered_mirror,
                    self.workplane_hover,
                );

                if let Some(field) = clicked_dim {
                    if let Some((min, max)) = selection_aabb(&self.doc, &self.selected_ids, &self.raw_meshes_cache, Some(&self.workplane)) {
                        let unit = self.doc.grid.unit;
                        let init_val = match field {
                            DimField::LengthX => unit.from_mm(max.x - min.x),
                            DimField::WidthY => unit.from_mm(max.y - min.y),
                            DimField::HeightZ => unit.from_mm(max.z - min.z),
                            DimField::ElevationZ => unit.from_mm(min.z),
                            _ => 0.0,
                        };
                        self.dim_edit = Some(DimensionEdit {
                            field,
                            text: format!("{init_val:.2}"),
                            just_opened: true,
                        });
                    }
                }

                // Marquee rubber-band box
                if let PointerAction::Marquee { start, cur } = self.pointer_action {
                    let mr = Rect::from_two_pos(start, cur);
                    let painter = ui.painter_at(vp_rect);
                    painter.rect_filled(mr, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(26, 133, 255, 32));
                    painter.rect_stroke(mr, CornerRadius::ZERO, Stroke::new(1.2, ACCENT_BLUE), egui::StrokeKind::Inside);
                }

                // Viewport mouse controls
                let eg_id = self.editing_group.as_ref().map(|e| e.group_id);
                let committed = handle_viewport_pointer(
                    ui,
                    vp_rect,
                    &resp,
                    &mut self.camera,
                    &mut self.doc,
                    &mut self.selected_ids,
                    &self.raw_meshes_cache,
                    &mut self.workplane,
                    &mut self.active_tool,
                    &mut self.pointer_action,
                    &mut self.hovered_handle,
                    &align_hits,
                    &mirror_hits,
                    &mut self.align_ref_id,
                    &mut self.hovered_align,
                    &mut self.hovered_mirror,
                    &mut self.workplane_hover,
                    &mut self.history,
                    eg_id,
                    &mut events,
                );
                if committed {
                    self.mark_dirty();
                }

                // Workplane edge label
                let wp_label_pt = self.workplane.local_to_world(Vec3::new(0.0, -self.doc.grid.length * 0.5 + 4.0, 0.0));
                if let Some(sp) = self.camera.world_to_screen(wp_label_pt, vp_rect) {
                    if vp_rect.contains(sp) {
                        ui.painter_at(vp_rect).text(
                            sp,
                            egui::Align2::CENTER_BOTTOM,
                            if self.workplane.is_custom { "Workplane (Custom)" } else { "Workplane" },
                            egui::FontId::proportional(11.0),
                            Color32::from_rgb(43, 124, 211),
                        );
                    }
                }
            });

        // Inline editable dimension input popup
        if let Some(mut ed) = self.dim_edit.take() {
            let mut close = false;
            egui::Area::new(egui::Id::new("dim_edit_input"))
                .fixed_pos(vp_rect.center() - egui::vec2(45.0, 14.0))
                .order(egui::Order::Tooltip)
                .show(&ctx, |ui| {
                    Frame::NONE
                        .fill(Color32::WHITE)
                        .stroke(Stroke::new(1.5, ACCENT_BLUE))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(4))
                        .show(ui, |ui| {
                            let r = ui.add(egui::TextEdit::singleline(&mut ed.text).desired_width(75.0));
                            if ed.just_opened {
                                r.request_focus();
                                ed.just_opened = false;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                if let Ok(v) = ed.text.trim().parse::<f32>() {
                                    self.history.push(&self.doc, &self.selected_ids, None);
                                    apply_exact_dimension_edit(
                                        ed.field,
                                        v,
                                        &mut self.doc,
                                        &self.selected_ids,
                                        &self.raw_meshes_cache,
                                        &self.workplane,
                                    );
                                    self.mark_dirty();
                                }
                                close = true;
                            } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) || r.lost_focus() {
                                close = true;
                            }
                        });
                });
            if !close {
                self.dim_edit = Some(ed);
            }
        }

        // 3D Notes pins projected onto viewport
        if self.doc.notes_visible {
            let mut delete_note_idx = None;
            for (idx, note) in self.doc.notes.iter_mut().enumerate() {
                if let Some(sp) = self.camera.world_to_screen(Vec3::from_array(note.position), vp_rect) {
                    if !vp_rect.contains(sp) {
                        continue;
                    }
                    egui::Area::new(egui::Id::new(("note_pin", note.id)))
                        .fixed_pos(sp - egui::vec2(12.0, 12.0))
                        .order(egui::Order::Foreground)
                        .show(&ctx, |ui| {
                            ui.horizontal(|ui| {
                                if ui.small_button(format!("📝 {}", idx + 1)).clicked() {
                                    note.expanded = !note.expanded;
                                }
                                if note.expanded {
                                    Frame::NONE
                                        .fill(Color32::from_rgb(255, 251, 224))
                                        .stroke(Stroke::new(1.0, Color32::from_rgb(230, 200, 90)))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::same(6))
                                        .show(ui, |ui| {
                                            ui.add(egui::TextEdit::singleline(&mut note.text).desired_width(130.0));
                                            if ui.small_button("×").clicked() {
                                                delete_note_idx = Some(idx);
                                            }
                                        });
                                }
                            });
                        });
                }
            }
            if let Some(i) = delete_note_idx {
                self.doc.notes.remove(i);
                self.dirty_since = Some(Instant::now());
            }
        }

        // Top-Left ViewCube + Navigation Stack
        let nav = show_view_cube_and_nav(
            &ctx,
            vp_rect,
            &mut self.camera,
            &mut self.dragging_cube,
            &mut self.last_cube_pos,
        );
        if nav.home {
            self.camera.reset_home();
        }
        if nav.fit {
            events.push(InteractionEvent::FitSelection);
        }
        if nav.zoom_in {
            self.camera.distance = (self.camera.distance * 0.8).max(20.0);
        }
        if nav.zoom_out {
            self.camera.distance = (self.camera.distance * 1.25).min(1800.0);
        }
        if nav.toggle_ortho {
            self.camera.is_ortho = !self.camera.is_ortho;
        }

        // Floating Shape Inspector & Color Picker
        let insp_act = show_shape_inspector(
            &ctx,
            vp_rect,
            &mut self.doc,
            &self.selected_ids,
            &mut self.inspector_collapsed,
            &mut self.color_picker_open,
            &mut self.custom_color_tab,
            &mut self.hex_input,
        );
        if insp_act.begin_tx {
            self.history.begin_transaction(&self.doc, &self.selected_ids, None);
        }
        if insp_act.commit_tx {
            self.history.commit_transaction(&self.doc);
            self.mark_dirty();
        } else if insp_act.begin_tx {
            // Live slider scrub: trigger background eval right away without committing history yet
            for &id in &self.selected_ids {
                if let Some(n) = self.doc.nodes.get(&id) {
                    self.csg_worker.request_eval(n);
                }
            }
        }
        if let Some(sid) = insp_act.open_scribble {
            if let Some(SceneNode::Primitive(p)) = self.doc.nodes.get(&sid) {
                self.scribble_modal = Some(ScribbleEditorState::open_for(
                    Some(sid),
                    p.params.contours.clone(),
                    p.params.subtract_contours.clone(),
                    p.params.height,
                ));
            }
        }
        if let Some(sid) = insp_act.open_sketch {
            if let Some(SceneNode::Primitive(p)) = self.doc.nodes.get(&sid) {
                self.sketch_modal = Some(match p.primitive_type {
                    PrimitiveType::RevolveSketch => SketchEditorState::open_revolve(Some(sid), Some(&p.params)),
                    _ => SketchEditorState::open_extrude(Some(sid), Some(&p.params)),
                });
            }
        }

        // Bottom-Right Edit Grid & Snap Grid Bar
        let mut open_edit_grid = false;
        show_grid_bar(
            &ctx,
            vp_rect,
            &mut self.doc.grid,
            &mut open_edit_grid,
            &mut self.doc.ruler.visible,
            &mut self.doc.ruler.use_midpoint,
        );
        if open_edit_grid {
            self.modal = ModalKind::EditGrid;
        }

        // Scribble 2D Editor Modal
        if let Some(ref mut scrib) = self.scribble_modal {
            match show_scribble_modal(&ctx, scrib) {
                ScribbleAction::Done { target_id, contours, subtract_contours, height } => {
                    self.history.push(&self.doc, &self.selected_ids, None);
                    if let Some(nid) = target_id {
                        if let Some(SceneNode::Primitive(p)) = self.doc.nodes.get_mut(&nid) {
                            p.params.contours = contours;
                            p.params.subtract_contours = subtract_contours;
                            p.params.height = height;
                        }
                    } else {
                        let world_pos = self.workplane.local_to_world(self.pending_spawn_pos);
                        let mut node = SceneNode::new_primitive(PrimitiveType::Scribble, ShapeMode::Solid, world_pos);
                        let mut mat = self.workplane.to_world_mat4();
                        mat.w_axis = world_pos.extend(1.0);
                        *node.transform_mut() = Transform3D::from_mat4(mat);
                        if let SceneNode::Primitive(ref mut p) = node {
                            p.params.contours = contours;
                            p.params.subtract_contours = subtract_contours;
                            p.params.height = height;
                        }
                        let id = self.doc.add_root_node(node);
                        self.selected_ids = vec![id];
                    }
                    self.scribble_modal = None;
                    self.mark_dirty();
                }
                ScribbleAction::Cancel => {
                    self.scribble_modal = None;
                }
                ScribbleAction::None => {}
            }
        }

        // Extrude & Revolve Sketch Editor Modal
        if let Some(ref mut sk) = self.sketch_modal {
            match show_sketch_modal(&ctx, sk) {
                SketchAction::DoneExtrude {
                    target_id,
                    contours,
                    subtract_contours,
                    height,
                    scale_top,
                    twist_degrees,
                } => {
                    self.history.push(&self.doc, &self.selected_ids, None);
                    if let Some(nid) = target_id {
                        if let Some(SceneNode::Primitive(p)) = self.doc.nodes.get_mut(&nid) {
                            p.params.contours = contours;
                            p.params.subtract_contours = subtract_contours;
                            p.params.height = height;
                            p.params.scale_top = scale_top;
                            p.params.twist_degrees = twist_degrees;
                        }
                    } else {
                        let world_pos = self.workplane.local_to_world(self.pending_spawn_pos);
                        let mut node = SceneNode::new_primitive(PrimitiveType::ExtrudeSketch, ShapeMode::Solid, world_pos);
                        let mut mat = self.workplane.to_world_mat4();
                        mat.w_axis = world_pos.extend(1.0);
                        *node.transform_mut() = Transform3D::from_mat4(mat);
                        if let SceneNode::Primitive(ref mut p) = node {
                            p.params.contours = contours;
                            p.params.subtract_contours = subtract_contours;
                            p.params.height = height;
                            p.params.scale_top = scale_top;
                            p.params.twist_degrees = twist_degrees;
                        }
                        let id = self.doc.add_root_node(node);
                        self.selected_ids = vec![id];
                    }
                    self.sketch_modal = None;
                    self.mark_dirty();
                }
                SketchAction::DoneRevolve {
                    target_id,
                    contours,
                    subtract_contours,
                    revolve_degrees,
                    sides,
                    revolve_offset,
                } => {
                    self.history.push(&self.doc, &self.selected_ids, None);
                    if let Some(nid) = target_id {
                        if let Some(SceneNode::Primitive(p)) = self.doc.nodes.get_mut(&nid) {
                            p.params.contours = contours;
                            p.params.subtract_contours = subtract_contours;
                            p.params.revolve_degrees = revolve_degrees;
                            p.params.sides = sides;
                            p.params.revolve_offset = revolve_offset;
                        }
                    } else {
                        let world_pos = self.workplane.local_to_world(self.pending_spawn_pos);
                        let mut node = SceneNode::new_primitive(PrimitiveType::RevolveSketch, ShapeMode::Solid, world_pos);
                        let mut mat = self.workplane.to_world_mat4();
                        mat.w_axis = world_pos.extend(1.0);
                        *node.transform_mut() = Transform3D::from_mat4(mat);
                        if let SceneNode::Primitive(ref mut p) = node {
                            p.params.contours = contours;
                            p.params.subtract_contours = subtract_contours;
                            p.params.revolve_degrees = revolve_degrees;
                            p.params.sides = sides;
                            p.params.revolve_offset = revolve_offset;
                        }
                        let id = self.doc.add_root_node(node);
                        self.selected_ids = vec![id];
                    }
                    self.sketch_modal = None;
                    self.mark_dirty();
                }
                SketchAction::Cancel => {
                    self.sketch_modal = None;
                }
                SketchAction::None => {}
            }
        }

        // Modals (Edit Grid, Import, Export, Projects Dashboard, Shortcuts)
        let m_act = show_active_modal(
            &ctx,
            &mut self.modal,
            &mut self.doc.grid,
            !self.selected_ids.is_empty(),
            &self.projects_cache,
            self.doc.id,
        );
        if let Some((scale, svg_h)) = m_act.trigger_import_file {
            self.perform_import(scale, svg_h);
        }
        if let Some((fmt, scope)) = m_act.trigger_export {
            self.perform_export(fmt, scope);
        }
        if m_act.new_project {
            self.autosave_now();
            self.load_document(SceneDocument::new_empty());
        }
        if let Some(pid) = m_act.open_project {
            self.autosave_now();
            if let Ok(loaded) = load_project_from_disk(pid) {
                self.load_document(loaded);
            }
        }
        if let Some(pid) = m_act.duplicate_project {
            if let Ok(mut dup) = load_project_from_disk(pid) {
                dup.id = Uuid::new_v4();
                dup.name = format!("{} (Copy)", dup.name);
                let _ = save_project_to_disk(&dup, None);
                self.projects_cache = list_projects(&ctx);
            }
        }
        if let Some(pid) = m_act.delete_project {
            delete_project_on_disk(pid);
            self.projects_cache = list_projects(&ctx);
        }
        if m_act.export_lcad {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name(&format!("{}.lcad", self.doc.name.replace(' ', "_")))
                .add_filter("LocalCAD Project", &["lcad"])
                .save_file()
            {
                if let Ok(bytes) = export_lcad_zip(&self.doc) {
                    let _ = std::fs::write(path, bytes);
                }
            }
        }
        if m_act.import_lcad {
            self.perform_import(1.0, 10.0);
        }

        self.process_events(events, &ctx);
        let _ = Mat4::IDENTITY;
    }
}
