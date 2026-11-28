use std::collections::HashMap;

use eframe::egui::{self, Key, Pos2, Rect};
use glam::Vec3;
use uuid::Uuid;

use crate::gizmos::handles::{
    apply_handle_drag, hit_test_handle, intersect_ray_plane, AlignHit, DragGizmoState, HandleKind,
    MirrorHit,
};
use crate::gizmos::tools::{align_delta_on_axis, mirror_transform_matrix, node_world_aabb, selection_aabb, ActiveTool, AlignSlot, Axis3};
use crate::kernel::mesh::TriMesh;
use crate::model::history::HistoryStack;
use crate::model::scene::{snap_value, NoteItem, SceneDocument, SceneNode, ShapeMode, Transform3D, WorkplaneFrame};
use crate::renderer::camera::Camera;

#[derive(Debug, Clone)]
pub enum PointerAction {
    None,
    Orbit { last: Pos2 },
    Pan { last: Pos2 },
    Marquee { start: Pos2, cur: Pos2 },
    DragShapes {
        start_wp_local: Vec3,
        initial_transforms: Vec<(Uuid, Transform3D)>,
        axis_lock: Option<Axis3>,
    },
    DragHandle(DragGizmoState),
    CruiseDrag {
        node_id: Uuid,
        initial_transform: Transform3D,
    },
}

pub enum InteractionEvent {
    CommitHistory,
    RequestOpenGroup(Uuid),
    ExitGroupEdit,
    CopySelection,
    PasteClipboard,
    DuplicateSelection,
    DeleteSelection,
    Undo,
    Redo,
    GroupSelection,
    UngroupSelection,
    FitSelection,
    DropToWorkplane,
    ShowAllHidden,
    OpenExtrudeSketch,
    OpenRevolveSketch,
    OpenScribble,
}

pub fn raycast_scene(
    ray_o: Vec3,
    ray_d: Vec3,
    doc: &SceneDocument,
    meshes: &HashMap<Uuid, TriMesh>,
    ignore_ids: &[Uuid],
) -> Option<(Uuid, f32, Vec3, Vec3)> {
    let mut best: Option<(Uuid, f32, Vec3, Vec3)> = None;
    for &id in &doc.root_ids {
        if ignore_ids.contains(&id) {
            continue;
        }
        let Some(node) = doc.nodes.get(&id) else { continue; };
        if node.hidden() {
            continue;
        }
        let Some(local_mesh) = meshes.get(&id) else { continue; };
        let mat = node.transform().to_mat4();
        let inv = mat.inverse();
        let l_orig = inv.transform_point3(ray_o);
        let l_dir = inv.transform_vector3(ray_d).normalize_or_zero();
        if l_dir.length_squared() < 1e-8 {
            continue;
        }
        if let Some((_lt, l_pt, l_n)) = local_mesh.ray_intersect(l_orig, l_dir) {
            let w_pt = mat.transform_point3(l_pt);
            let w_t = (w_pt - ray_o).dot(ray_d);
            let n_mat = inv.transpose();
            let w_n = n_mat.transform_vector3(l_n).normalize_or_zero();
            if w_t > 0.0 && best.map(|b| w_t < b.1).unwrap_or(true) {
                best = Some((id, w_t, w_pt, w_n));
            }
        }
    }
    best
}

pub fn handle_keyboard_shortcuts(
    ctx: &egui::Context,
    doc: &mut SceneDocument,
    selected: &mut Vec<Uuid>,
    meshes: &HashMap<Uuid, TriMesh>,
    frame: &mut WorkplaneFrame,
    active_tool: &mut ActiveTool,
    events: &mut Vec<InteractionEvent>,
) -> bool {
    if ctx.egui_wants_keyboard_input() {
        return false;
    }

    let mut mutated = false;
    ctx.input(|i| {
        let ctrl = i.modifiers.ctrl || i.modifiers.mac_cmd;
        let shift = i.modifiers.shift;

        if ctrl && i.key_pressed(Key::Z) && !shift {
            events.push(InteractionEvent::Undo);
        } else if (ctrl && i.key_pressed(Key::Y)) || (ctrl && shift && i.key_pressed(Key::Z)) {
            events.push(InteractionEvent::Redo);
        } else if ctrl && i.key_pressed(Key::C) {
            events.push(InteractionEvent::CopySelection);
        } else if ctrl && i.key_pressed(Key::V) {
            events.push(InteractionEvent::PasteClipboard);
        } else if ctrl && i.key_pressed(Key::D) {
            events.push(InteractionEvent::DuplicateSelection);
        } else if ctrl && i.key_pressed(Key::G) && !shift {
            events.push(InteractionEvent::GroupSelection);
        } else if ctrl && shift && i.key_pressed(Key::G) {
            events.push(InteractionEvent::UngroupSelection);
        } else if ctrl && i.key_pressed(Key::A) {
            selected.clear();
            for &id in &doc.root_ids {
                if let Some(n) = doc.nodes.get(&id) {
                    if !n.hidden() && !n.locked() {
                        selected.push(id);
                    }
                }
            }
        } else if ctrl && i.key_pressed(Key::L) {
            if !selected.is_empty() {
                events.push(InteractionEvent::CommitHistory);
                let any_unlocked = selected.iter().any(|id| doc.nodes.get(id).map(|n| !n.locked()).unwrap_or(false));
                for &id in selected.iter() {
                    if let Some(n) = doc.nodes.get_mut(&id) {
                        n.set_locked(any_unlocked);
                    }
                }
                mutated = true;
            }
        } else if ctrl && shift && i.key_pressed(Key::H) {
            events.push(InteractionEvent::ShowAllHidden);
        } else if ctrl && i.key_pressed(Key::H) {
            if !selected.is_empty() {
                events.push(InteractionEvent::CommitHistory);
                for &id in selected.iter() {
                    if let Some(n) = doc.nodes.get_mut(&id) {
                        n.set_hidden(true);
                    }
                }
                selected.clear();
                mutated = true;
            }
        } else if i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace) {
            events.push(InteractionEvent::DeleteSelection);
        } else if !ctrl && i.key_pressed(Key::F) {
            events.push(InteractionEvent::FitSelection);
        } else if !ctrl && i.key_pressed(Key::D) {
            events.push(InteractionEvent::DropToWorkplane);
        } else if !ctrl && i.key_pressed(Key::L) {
            if selected.len() >= 2 {
                *active_tool = if *active_tool == ActiveTool::Align { ActiveTool::Select } else { ActiveTool::Align };
            }
        } else if !ctrl && i.key_pressed(Key::M) {
            if !selected.is_empty() {
                *active_tool = if *active_tool == ActiveTool::Mirror { ActiveTool::Select } else { ActiveTool::Mirror };
            }
        } else if !ctrl && i.key_pressed(Key::W) {
            *active_tool = if *active_tool == ActiveTool::Workplane { ActiveTool::Select } else { ActiveTool::Workplane };
        } else if !ctrl && shift && i.key_pressed(Key::E) {
            events.push(InteractionEvent::OpenExtrudeSketch);
        } else if !ctrl && shift && i.key_pressed(Key::R) {
            events.push(InteractionEvent::OpenRevolveSketch);
        } else if !ctrl && shift && i.key_pressed(Key::S) {
            events.push(InteractionEvent::OpenScribble);
        } else if !ctrl && i.key_pressed(Key::R) {
            doc.ruler.visible = !doc.ruler.visible;
            if doc.ruler.visible {
                *active_tool = ActiveTool::Ruler;
            } else if *active_tool == ActiveTool::Ruler {
                *active_tool = ActiveTool::Select;
            }
        } else if !ctrl && i.key_pressed(Key::C) {
            *active_tool = if *active_tool == ActiveTool::Cruise { ActiveTool::Select } else { ActiveTool::Cruise };
        } else if !ctrl && i.key_pressed(Key::N) {
            *active_tool = if *active_tool == ActiveTool::Note { ActiveTool::Select } else { ActiveTool::Note };
        } else if !ctrl && i.key_pressed(Key::H) {
            if !selected.is_empty() {
                events.push(InteractionEvent::CommitHistory);
                for &id in selected.iter() {
                    if let Some(n) = doc.nodes.get_mut(&id) {
                        n.set_mode(ShapeMode::Hole);
                    }
                }
                mutated = true;
            }
        } else if !ctrl && !shift && i.key_pressed(Key::S) {
            if !selected.is_empty() {
                events.push(InteractionEvent::CommitHistory);
                for &id in selected.iter() {
                    if let Some(n) = doc.nodes.get_mut(&id) {
                        n.set_mode(ShapeMode::Solid);
                    }
                }
                mutated = true;
            }
        } else if i.key_pressed(Key::Escape) {
            if *active_tool != ActiveTool::Select {
                *active_tool = ActiveTool::Select;
            } else {
                events.push(InteractionEvent::ExitGroupEdit);
                selected.clear();
            }
        }

        // Arrow keys nudge by 1 snap step (Shift = 10x, Ctrl+Up/Down = Z axis)
        let step = if doc.grid.snap > 0.0 { doc.grid.snap } else { 1.0 } * if shift { 10.0 } else { 1.0 };
        let mut nudge = Vec3::ZERO;
        if i.key_pressed(Key::ArrowLeft) { nudge -= frame.x_vec() * step; }
        if i.key_pressed(Key::ArrowRight) { nudge += frame.x_vec() * step; }
        if i.key_pressed(Key::ArrowUp) {
            if ctrl { nudge += frame.normal_vec() * step; } else { nudge += frame.y_vec() * step; }
        }
        if i.key_pressed(Key::ArrowDown) {
            if ctrl { nudge -= frame.normal_vec() * step; } else { nudge -= frame.y_vec() * step; }
        }
        if nudge.length_squared() > 0.0 && !selected.is_empty() {
            events.push(InteractionEvent::CommitHistory);
            for &id in selected.iter() {
                if let Some(n) = doc.nodes.get_mut(&id) {
                    if !n.locked() {
                        let p = n.transform().pos_vec() + nudge;
                        n.transform_mut().set_pos(p);
                    }
                }
            }
            mutated = true;
        }
    });

    let _ = meshes;
    mutated
}

#[allow(clippy::too_many_arguments)]
pub fn handle_viewport_pointer(
    ui: &mut egui::Ui,
    vp_rect: Rect,
    response: &egui::Response,
    camera: &mut Camera,
    doc: &mut SceneDocument,
    selected: &mut Vec<Uuid>,
    meshes: &HashMap<Uuid, TriMesh>,
    frame: &mut WorkplaneFrame,
    active_tool: &mut ActiveTool,
    pointer_action: &mut PointerAction,
    hovered_handle: &mut Option<HandleKind>,
    align_hits: &[AlignHit],
    mirror_hits: &[MirrorHit],
    align_ref_id: &mut Option<Uuid>,
    hovered_align: &mut Option<(Axis3, AlignSlot)>,
    hovered_mirror: &mut Option<Axis3>,
    workplane_hover: &mut Option<(Vec3, Vec3)>,
    history: &mut HistoryStack,
    editing_group_id: Option<Uuid>,
    events: &mut Vec<InteractionEvent>,
) -> bool {
    let mut committed = false;
    let pointer_pos = ui.input(|i| i.pointer.hover_pos());
    let modifiers = ui.input(|i| i.modifiers);
    let ctrl = modifiers.ctrl || modifiers.mac_cmd;
    let shift = modifiers.shift;
    let alt = modifiers.alt;

    // Zoom with mouse wheel
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            camera.tween = None;
            let factor = (1.0 - scroll * 0.0018).clamp(0.65, 1.45);
            camera.distance = (camera.distance * factor).clamp(20.0, 1800.0);
        }
    }

    // Hover detection
    *hovered_handle = None;
    *hovered_align = None;
    *hovered_mirror = None;
    *workplane_hover = None;

    if let Some(pos) = pointer_pos {
        if vp_rect.contains(pos) && matches!(pointer_action, PointerAction::None) {
            match *active_tool {
                ActiveTool::Align => {
                    for ah in align_hits {
                        if ah.screen_pos.distance(pos) < 11.0 {
                            *hovered_align = Some((ah.axis, ah.slot));
                            break;
                        }
                    }
                }
                ActiveTool::Mirror => {
                    for mh in mirror_hits {
                        if mh.screen_pos.distance(pos) < 18.0 {
                            *hovered_mirror = Some(mh.axis);
                            break;
                        }
                    }
                }
                ActiveTool::Workplane => {
                    let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
                    if let Some((_id, _t, pt, n)) = raycast_scene(ro, rd, doc, meshes, &[]) {
                        *workplane_hover = Some((pt, n));
                    }
                }
                _ => {
                    *hovered_handle = hit_test_handle(pos, vp_rect, camera, doc, selected, meshes, frame);
                }
            }
        }
    }

    // Double-click on Group opens Edit Group mode
    if response.double_clicked() {
        if let Some(pos) = pointer_pos {
            let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
            if let Some((hit_id, _, _, _)) = raycast_scene(ro, rd, doc, meshes, &[]) {
                if matches!(doc.nodes.get(&hit_id), Some(SceneNode::Group(_))) {
                    events.push(InteractionEvent::RequestOpenGroup(hit_id));
                    return false;
                }
            }
        }
    }

    // Start pointer actions
    let primary_down = ui.input(|i| i.pointer.primary_pressed());
    let secondary_down = ui.input(|i| i.pointer.secondary_pressed());
    let middle_down = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle));

    if response.hovered() {
        if let Some(pos) = pointer_pos {
            if secondary_down && !shift {
                camera.tween = None;
                *pointer_action = PointerAction::Orbit { last: pos };
            } else if middle_down || (secondary_down && shift) {
                camera.tween = None;
                *pointer_action = PointerAction::Pan { last: pos };
            } else if primary_down && ctrl {
                camera.tween = None;
                *pointer_action = PointerAction::Orbit { last: pos };
            } else if primary_down {
                // Tool-specific clicks first
                if *active_tool == ActiveTool::Workplane {
                    if let Some((pt, n)) = *workplane_hover {
                        *frame = WorkplaneFrame::from_point_normal(pt, n);
                    } else {
                        *frame = WorkplaneFrame::default();
                    }
                    *active_tool = ActiveTool::Select;
                    return false;
                }
                if *active_tool == ActiveTool::Ruler {
                    let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
                    if let Some(pt) = intersect_ray_plane(ro, rd, frame.origin_vec(), frame.normal_vec()) {
                        let local = frame.world_to_local(pt);
                        let sx = snap_value(local.x, doc.grid.snap);
                        let sy = snap_value(local.y, doc.grid.snap);
                        doc.ruler.origin = frame.local_to_world(Vec3::new(sx, sy, 0.0)).to_array();
                        doc.ruler.visible = true;
                        *active_tool = ActiveTool::Select;
                    }
                    return false;
                }
                if *active_tool == ActiveTool::Note {
                    let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
                    let pt = raycast_scene(ro, rd, doc, meshes, &[])
                        .map(|(_, _, p, _)| p)
                        .or_else(|| intersect_ray_plane(ro, rd, frame.origin_vec(), frame.normal_vec()));
                    if let Some(p) = pt {
                        history.begin_transaction(doc, selected, editing_group_id);
                        doc.notes.push(NoteItem {
                            id: Uuid::new_v4(),
                            position: p.to_array(),
                            text: "New note".to_string(),
                            expanded: true,
                        });
                        doc.notes_visible = true;
                        history.commit_transaction(doc);
                        committed = true;
                        *active_tool = ActiveTool::Select;
                    }
                    return committed;
                }
                if *active_tool == ActiveTool::Align {
                    if let Some((axis, slot)) = *hovered_align {
                        if let Some(comb) = selection_aabb(doc, selected, meshes, Some(frame)) {
                            let ref_aabb = align_ref_id
                                .and_then(|rid| doc.nodes.get(&rid).zip(meshes.get(&rid)))
                                .map(|(n, m)| node_world_aabb(m, n.transform().to_mat4(), Some(frame)))
                                .unwrap_or(comb);
                            history.begin_transaction(doc, selected, editing_group_id);
                            for &sid in selected.iter() {
                                if Some(sid) == *align_ref_id {
                                    continue;
                                }
                                if let (Some(node), Some(m)) = (doc.nodes.get(&sid), meshes.get(&sid)) {
                                    if node.locked() { continue; }
                                    let na = node_world_aabb(m, node.transform().to_mat4(), Some(frame));
                                    let d_local = align_delta_on_axis(na, ref_aabb, axis, slot);
                                    let d_world = frame.x_vec() * d_local.x + frame.y_vec() * d_local.y + frame.normal_vec() * d_local.z;
                                    if let Some(nm) = doc.nodes.get_mut(&sid) {
                                        let p = nm.transform().pos_vec() + d_world;
                                        nm.transform_mut().set_pos(p);
                                    }
                                }
                            }
                            history.commit_transaction(doc);
                            committed = true;
                        }
                        return committed;
                    }
                    // Clicking one of the selected shapes sets it as Reference Object
                    let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
                    if let Some((hit_id, _, _, _)) = raycast_scene(ro, rd, doc, meshes, &[]) {
                        if selected.contains(&hit_id) {
                            *align_ref_id = if *align_ref_id == Some(hit_id) { None } else { Some(hit_id) };
                            return false;
                        }
                    }
                    *active_tool = ActiveTool::Select;
                    *align_ref_id = None;
                }
                if *active_tool == ActiveTool::Mirror {
                    if let Some(axis) = *hovered_mirror {
                        if let Some((min, max)) = selection_aabb(doc, selected, meshes, Some(frame)) {
                            history.begin_transaction(doc, selected, editing_group_id);
                            let pivot_world = frame.local_to_world((min + max) * 0.5);
                            let axis_world = match axis {
                                Axis3::X => frame.x_vec(),
                                Axis3::Y => frame.y_vec(),
                                Axis3::Z => frame.normal_vec(),
                            };
                            for &sid in selected.iter() {
                                if let Some(n) = doc.nodes.get_mut(&sid) {
                                    if n.locked() { continue; }
                                    let mm = mirror_transform_matrix(n.transform().to_mat4(), pivot_world, axis_world);
                                    *n.transform_mut() = Transform3D::from_mat4(mm);
                                }
                            }
                            history.commit_transaction(doc);
                            committed = true;
                        }
                        return committed;
                    }
                    *active_tool = ActiveTool::Select;
                }

                // Check gizmo handle click
                if let Some(hkind) = *hovered_handle {
                    if let Some((min, max)) = selection_aabb(doc, selected, meshes, Some(frame)) {
                        let initial_transforms: Vec<(Uuid, Transform3D)> = selected
                            .iter()
                            .filter_map(|id| doc.nodes.get(id).filter(|n| !n.locked()).map(|n| (*id, *n.transform())))
                            .collect();
                        if initial_transforms.is_empty() {
                            return false;
                        }
                        let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
                        let (plane_o, plane_n) = match hkind {
                            HandleKind::LiftCone | HandleKind::TopHeight => {
                                let (cam_r, _cam_u) = camera.right_up_vectors();
                                let n = frame.normal_vec().cross(cam_r).normalize_or_zero();
                                let n = if n.length_squared() < 1e-4 { Vec3::Y } else { n };
                                (frame.local_to_world(Vec3::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5, max.z)), n)
                            }
                            _ => (frame.origin_vec(), frame.normal_vec()),
                        };
                        let start_hit = intersect_ray_plane(ro, rd, plane_o, plane_n).unwrap_or(plane_o);
                        let pivot_world = frame.local_to_world((min + max) * 0.5);
                        let ruler_center = camera.world_to_screen(pivot_world, vp_rect).unwrap_or(pos);
                        let start_pointer_angle = (pos.y - ruler_center.y).atan2(pos.x - ruler_center.x);

                        history.begin_transaction(doc, selected, editing_group_id);
                        *pointer_action = PointerAction::DragHandle(DragGizmoState {
                            kind: hkind,
                            initial_aabb: (min, max),
                            initial_transforms,
                            drag_plane_origin: plane_o,
                            drag_plane_normal: plane_n,
                            start_hit,
                            current_delta_angle_deg: 0.0,
                            current_lift_delta: 0.0,
                            ruler_angle_center: ruler_center,
                            start_pointer_angle,
                        });
                        return false;
                    }
                }

                // Raycast scene objects
                let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
                if let Some((hit_id, _, _, _)) = raycast_scene(ro, rd, doc, meshes, &[]) {
                    if shift {
                        if let Some(idx) = selected.iter().position(|&x| x == hit_id) {
                            selected.remove(idx);
                        } else {
                            selected.push(hit_id);
                        }
                    } else if !selected.contains(&hit_id) {
                        selected.clear();
                        selected.push(hit_id);
                    }

                    // Alt+drag clones immediately!
                    if alt && !selected.is_empty() {
                        history.begin_transaction(doc, selected, editing_group_id);
                        let mut new_ids = Vec::new();
                        for &sid in selected.iter() {
                            if let Some(orig) = doc.nodes.get(&sid) {
                                let cloned = orig.clone_with_fresh_ids();
                                let cid = doc.add_root_node(cloned);
                                new_ids.push(cid);
                            }
                        }
                        *selected = new_ids;
                    }

                    if *active_tool == ActiveTool::Cruise && selected.len() == 1 {
                        let nid = selected[0];
                        if let Some(n) = doc.nodes.get(&nid) {
                            if !n.locked() {
                                history.begin_transaction(doc, selected, editing_group_id);
                                *pointer_action = PointerAction::CruiseDrag {
                                    node_id: nid,
                                    initial_transform: *n.transform(),
                                };
                                return false;
                            }
                        }
                    }

                    if let Some(wp_pt) = intersect_ray_plane(ro, rd, frame.origin_vec(), frame.normal_vec()) {
                        let initial_transforms: Vec<(Uuid, Transform3D)> = selected
                            .iter()
                            .filter_map(|id| doc.nodes.get(id).filter(|n| !n.locked()).map(|n| (*id, *n.transform())))
                            .collect();
                        if !initial_transforms.is_empty() {
                            history.begin_transaction(doc, selected, editing_group_id);
                            *pointer_action = PointerAction::DragShapes {
                                start_wp_local: frame.world_to_local(wp_pt),
                                initial_transforms,
                                axis_lock: None,
                            };
                        }
                    }
                } else {
                    if !shift {
                        selected.clear();
                    }
                    *pointer_action = PointerAction::Marquee { start: pos, cur: pos };
                }
            }
        }
    }

    // Active drag updates
    let any_down = ui.input(|i| {
        i.pointer.primary_down() || i.pointer.secondary_down() || i.pointer.middle_down()
    });

    if let Some(pos) = pointer_pos {
        match pointer_action {
            PointerAction::Orbit { last } => {
                let d = pos - *last;
                *last = pos;
                camera.yaw -= d.x * 0.008;
                camera.pitch = (camera.pitch + d.y * 0.008).clamp(-1.54, 1.54);
            }
            PointerAction::Pan { last } => {
                let d = pos - *last;
                *last = pos;
                let (right, up) = camera.right_up_vectors();
                let scale = camera.distance * 0.0014;
                camera.target -= right * d.x * scale - up * d.y * scale;
            }
            PointerAction::Marquee { cur, .. } => {
                *cur = pos;
            }
            PointerAction::DragShapes {
                start_wp_local,
                initial_transforms,
                axis_lock,
            } => {
                let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
                if let Some(wp_pt) = intersect_ray_plane(ro, rd, frame.origin_vec(), frame.normal_vec()) {
                    let mut dl = frame.world_to_local(wp_pt) - *start_wp_local;
                    if shift {
                        let lock = axis_lock.get_or_insert_with(|| {
                            if dl.x.abs() >= dl.y.abs() { Axis3::X } else { Axis3::Y }
                        });
                        match lock {
                            Axis3::X => dl.y = 0.0,
                            Axis3::Y | Axis3::Z => dl.x = 0.0,
                        }
                    } else {
                        *axis_lock = None;
                    }
                    let snap = if shift && dl.length() < 0.1 { 0.0 } else { doc.grid.snap };
                    let sx = snap_value(dl.x, snap);
                    let sy = snap_value(dl.y, snap);
                    let delta_world = frame.x_vec() * sx + frame.y_vec() * sy;
                    for (id, t0) in initial_transforms.iter() {
                        if let Some(n) = doc.nodes.get_mut(id) {
                            let mut next = *t0;
                            next.set_pos(t0.pos_vec() + delta_world);
                            *n.transform_mut() = next;
                        }
                    }
                }
            }
            PointerAction::DragHandle(ds) => {
                apply_handle_drag(ds, pos, vp_rect, camera, doc, frame, shift, alt);
            }
            PointerAction::CruiseDrag { node_id, .. } => {
                let (ro, rd) = camera.screen_to_ray(pos, vp_rect);
                if let Some((_hit_id, _t, pt, n)) = raycast_scene(ro, rd, doc, meshes, &[*node_id]) {
                    let target_frame = WorkplaneFrame::from_point_normal(pt, n);
                    let half_h = meshes.get(node_id).map(|m| (m.aabb_max.z - m.aabb_min.z) * 0.5).unwrap_or(10.0);
                    let place_pt = if shift { pt - n * half_h * 0.5 } else { pt };
                    if let Some(node) = doc.nodes.get_mut(node_id) {
                        let mut mat = target_frame.to_world_mat4();
                        mat.w_axis = place_pt.extend(1.0);
                        let mut next = Transform3D::from_mat4(mat);
                        next.scale = node.transform().scale;
                        *node.transform_mut() = next;
                    }
                }
            }
            PointerAction::None => {}
        }
    }

    // Finish pointer action on release
    if !any_down && !matches!(pointer_action, PointerAction::None) {
        if let PointerAction::Marquee { start, cur } = *pointer_action {
            let mrect = Rect::from_two_pos(start, cur);
            if mrect.width() > 5.0 && mrect.height() > 5.0 {
                for &id in &doc.root_ids {
                    let Some(node) = doc.nodes.get(&id) else { continue; };
                    if node.hidden() || node.locked() { continue; }
                    if let Some(m) = meshes.get(&id) {
                        let (wmin, wmax) = node_world_aabb(m, node.transform().to_mat4(), None);
                        let center = (wmin + wmax) * 0.5;
                        if let Some(sp) = camera.world_to_screen(center, vp_rect) {
                            if mrect.contains(sp) && !selected.contains(&id) {
                                selected.push(id);
                            }
                        }
                    }
                }
            }
        } else if matches!(
            pointer_action,
            PointerAction::DragShapes { .. } | PointerAction::DragHandle(_) | PointerAction::CruiseDrag { .. }
        ) {
            history.commit_transaction(doc);
            committed = true;
        }
        *pointer_action = PointerAction::None;
    }

    committed
}
