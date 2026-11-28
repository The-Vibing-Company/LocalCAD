use std::collections::HashMap;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2 as EguiVec2};
use glam::{EulerRot, Mat4, Quat, Vec3};
use uuid::Uuid;

use crate::gizmos::tools::{align_delta_on_axis, mirror_transform_matrix, selection_aabb, ActiveTool, AlignSlot, Axis3};
use crate::kernel::mesh::TriMesh;
use crate::model::palette::{ACCENT_BLUE, HANDLE_HOVER_RED, ORANGE_WORKPLANE, TEXT_DARK};
use crate::model::scene::{snap_value, SceneDocument, Transform3D, WorkplaneFrame};
use crate::renderer::camera::Camera;
use crate::renderer::viewport::LineVertex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleKind {
    Corner(usize),  // 0:(minX,minY), 1:(maxX,minY), 2:(maxX,maxY), 3:(minX,maxY)
    EdgeMid(usize), // 0:minY, 1:maxX, 2:maxY, 3:minX
    TopHeight,
    LiftCone,
    Rotate(Axis3),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DimField {
    LengthX,
    WidthY,
    HeightZ,
    ElevationZ,
    AngleDeg(Axis3),
    RulerOffX,
    RulerOffY,
    RulerOffZ,
}

#[derive(Debug, Clone)]
pub struct DimensionEdit {
    pub field: DimField,
    pub text: String,
    pub just_opened: bool,
}

#[derive(Debug, Clone)]
pub struct DragGizmoState {
    pub kind: HandleKind,
    pub initial_aabb: (Vec3, Vec3),
    pub initial_transforms: Vec<(Uuid, Transform3D)>,
    pub drag_plane_origin: Vec3,
    pub drag_plane_normal: Vec3,
    pub start_hit: Vec3,
    pub current_delta_angle_deg: f32,
    pub current_lift_delta: f32,
    pub ruler_angle_center: Pos2,
    pub start_pointer_angle: f32,
}

#[derive(Debug, Clone)]
pub struct AlignHit {
    pub axis: Axis3,
    pub slot: AlignSlot,
    pub screen_pos: Pos2,
    pub world_pos: Vec3,
}

#[derive(Debug, Clone)]
pub struct MirrorHit {
    pub axis: Axis3,
    pub screen_pos: Pos2,
    pub world_pos: Vec3,
}

pub fn handle_world_positions(min: Vec3, max: Vec3, frame: &WorkplaneFrame) -> [(HandleKind, Vec3); 13] {
    let cx = (min.x + max.x) * 0.5;
    let cy = (min.y + max.y) * 0.5;
    let cz = (min.z + max.z) * 0.5;
    let l2w = |x: f32, y: f32, z: f32| frame.local_to_world(Vec3::new(x, y, z));
    let span_x = (max.x - min.x).max(6.0);
    let span_y = (max.y - min.y).max(6.0);
    let span_z = (max.z - min.z).max(6.0);
    let rot_off = 9.0;

    [
        (HandleKind::Corner(0), l2w(min.x, min.y, min.z)),
        (HandleKind::Corner(1), l2w(max.x, min.y, min.z)),
        (HandleKind::Corner(2), l2w(max.x, max.y, min.z)),
        (HandleKind::Corner(3), l2w(min.x, max.y, min.z)),
        (HandleKind::EdgeMid(0), l2w(cx, min.y, min.z)),
        (HandleKind::EdgeMid(1), l2w(max.x, cy, min.z)),
        (HandleKind::EdgeMid(2), l2w(cx, max.y, min.z)),
        (HandleKind::EdgeMid(3), l2w(min.x, cy, min.z)),
        (HandleKind::TopHeight, l2w(cx, cy, max.z)),
        (HandleKind::LiftCone, l2w(cx, cy, max.z + 8.0)),
        (HandleKind::Rotate(Axis3::Z), l2w(max.x + rot_off, min.y - rot_off, min.z)),
        (HandleKind::Rotate(Axis3::X), l2w(max.x + rot_off, cy, cz + span_z * 0.3)),
        (HandleKind::Rotate(Axis3::Y), l2w(cx + span_x * 0.3, min.y - rot_off, cz + span_y * 0.05)),
    ]
}

pub fn build_selection_lines(
    doc: &SceneDocument,
    selected: &[Uuid],
    meshes: &HashMap<Uuid, TriMesh>,
    frame: &WorkplaneFrame,
    out_lines: &mut Vec<LineVertex>,
) {
    let Some((min, max)) = selection_aabb(doc, selected, meshes, Some(frame)) else {
        return;
    };
    let blue = [0.10, 0.52, 1.0, 0.95];
    let p = |x: f32, y: f32, z: f32| frame.local_to_world(Vec3::new(x, y, z)).to_array();
    let c000 = p(min.x, min.y, min.z);
    let c100 = p(max.x, min.y, min.z);
    let c110 = p(max.x, max.y, min.z);
    let c010 = p(min.x, max.y, min.z);
    let c001 = p(min.x, min.y, max.z);
    let c101 = p(max.x, min.y, max.z);
    let c111 = p(max.x, max.y, max.z);
    let c011 = p(min.x, max.y, max.z);

    let edges = [
        (c000, c100), (c100, c110), (c110, c010), (c010, c000),
        (c001, c101), (c101, c111), (c111, c011), (c011, c001),
        (c000, c001), (c100, c101), (c110, c111), (c010, c011),
    ];
    for (a, b) in edges {
        out_lines.push(LineVertex { pos: a, color: blue });
        out_lines.push(LineVertex { pos: b, color: blue });
    }
}

pub fn paint_gizmos_and_overlays(
    ui: &mut egui::Ui,
    vp_rect: Rect,
    camera: &Camera,
    doc: &SceneDocument,
    selected: &[Uuid],
    meshes: &HashMap<Uuid, TriMesh>,
    frame: &WorkplaneFrame,
    active_tool: ActiveTool,
    hovered_handle: Option<HandleKind>,
    drag_state: Option<&DragGizmoState>,
    dim_edit: &mut Option<DimensionEdit>,
    align_ref_id: Option<Uuid>,
    hovered_align: Option<(Axis3, AlignSlot)>,
    hovered_mirror: Option<Axis3>,
    workplane_hover: Option<(Vec3, Vec3)>,
) -> (Vec<AlignHit>, Vec<MirrorHit>, Option<DimField>) {
    let painter = ui.painter_at(vp_rect);
    let mut align_hits = Vec::new();
    let mut mirror_hits = Vec::new();
    let mut clicked_dim: Option<DimField> = None;

    // 1. Workplane tool hover target
    if active_tool == ActiveTool::Workplane {
        if let Some((pt, n)) = workplane_hover {
            let temp = WorkplaneFrame::from_point_normal(pt, n);
            let s = 14.0;
            let corners = [
                temp.local_to_world(Vec3::new(-s, -s, 0.0)),
                temp.local_to_world(Vec3::new(s, -s, 0.0)),
                temp.local_to_world(Vec3::new(s, s, 0.0)),
                temp.local_to_world(Vec3::new(-s, s, 0.0)),
            ];
            let pts: Vec<Pos2> = corners.iter().filter_map(|&w| camera.world_to_screen(w, vp_rect)).collect();
            if pts.len() == 4 {
                painter.add(egui::Shape::convex_polygon(
                    pts,
                    Color32::from_rgba_unmultiplied(245, 166, 35, 70),
                    Stroke::new(1.8, ORANGE_WORKPLANE),
                ));
            }
            if let (Some(a), Some(b)) = (
                camera.world_to_screen(pt, vp_rect),
                camera.world_to_screen(pt + n * 16.0, vp_rect),
            ) {
                painter.line_segment([a, b], Stroke::new(2.5, ORANGE_WORKPLANE));
                painter.circle_filled(a, 4.0, ORANGE_WORKPLANE);
            }
        }
    }

    // 2. Ruler overlay
    if doc.ruler.visible {
        let r_origin = Vec3::from_array(doc.ruler.origin);
        let x_end = r_origin + frame.x_vec() * 90.0;
        let y_end = r_origin + frame.y_vec() * 90.0;
        if let (Some(so), Some(sx), Some(sy)) = (
            camera.world_to_screen(r_origin, vp_rect),
            camera.world_to_screen(x_end, vp_rect),
            camera.world_to_screen(y_end, vp_rect),
        ) {
            painter.line_segment([so, sx], Stroke::new(2.5, ORANGE_WORKPLANE));
            painter.line_segment([so, sy], Stroke::new(2.5, ORANGE_WORKPLANE));
            painter.circle_filled(so, 7.0, ORANGE_WORKPLANE);
            painter.circle_stroke(so, 7.0, Stroke::new(1.5, Color32::WHITE));
        }
    }

    // 3. Selection handles or Align/Mirror gizmos
    if let Some((min, max)) = selection_aabb(doc, selected, meshes, Some(frame)) {
        match active_tool {
            ActiveTool::Align if selected.len() >= 2 => {
                let ref_aabb = align_ref_id
                    .and_then(|rid| doc.nodes.get(&rid).zip(meshes.get(&rid)))
                    .map(|(n, m)| crate::gizmos::tools::node_world_aabb(m, n.transform().to_mat4(), Some(frame)))
                    .unwrap_or((min, max));
                let (rmin, rmax) = ref_aabb;
                let rcx = (rmin.x + rmax.x) * 0.5;
                let rcy = (rmin.y + rmax.y) * 0.5;
                let rcz = (rmin.z + rmax.z) * 0.5;

                // X rail along min.y - 10
                let rail_y = rmin.y - 12.0;
                let rail_x = rmin.x - 12.0;
                let slots_x = [
                    (AlignSlot::Min, Vec3::new(rmin.x, rail_y, rmin.z)),
                    (AlignSlot::Center, Vec3::new(rcx, rail_y, rmin.z)),
                    (AlignSlot::Max, Vec3::new(rmax.x, rail_y, rmin.z)),
                ];
                let slots_y = [
                    (AlignSlot::Min, Vec3::new(rail_x, rmin.y, rmin.z)),
                    (AlignSlot::Center, Vec3::new(rail_x, rcy, rmin.z)),
                    (AlignSlot::Max, Vec3::new(rail_x, rmax.y, rmin.z)),
                ];
                let slots_z = [
                    (AlignSlot::Min, Vec3::new(rail_x, rail_y, rmin.z)),
                    (AlignSlot::Center, Vec3::new(rail_x, rail_y, rcz)),
                    (AlignSlot::Max, Vec3::new(rail_x, rail_y, rmax.z)),
                ];

                for (axis, list) in [(Axis3::X, &slots_x), (Axis3::Y, &slots_y), (Axis3::Z, &slots_z)] {
                    let s0 = camera.world_to_screen(frame.local_to_world(list[0].1), vp_rect);
                    let s2 = camera.world_to_screen(frame.local_to_world(list[2].1), vp_rect);
                    if let (Some(a), Some(b)) = (s0, s2) {
                        painter.line_segment([a, b], Stroke::new(1.5, Color32::from_gray(90)));
                    }
                    for &(slot, lpos) in list {
                        let wpos = frame.local_to_world(lpos);
                        if let Some(sp) = camera.world_to_screen(wpos, vp_rect) {
                            let is_hov = hovered_align == Some((axis, slot));
                            let col = if is_hov { HANDLE_HOVER_RED } else { Color32::from_rgb(31, 36, 45) };
                            painter.circle_filled(sp, if is_hov { 7.5 } else { 6.0 }, col);
                            painter.circle_stroke(sp, if is_hov { 7.5 } else { 6.0 }, Stroke::new(1.5, Color32::WHITE));
                            align_hits.push(AlignHit { axis, slot, screen_pos: sp, world_pos: wpos });
                        }
                    }
                }

                // Orange ghost preview when hovering an Align dot
                if let Some((h_axis, h_slot)) = hovered_align {
                    for &sid in selected {
                        if Some(sid) == align_ref_id {
                            continue;
                        }
                        if let (Some(node), Some(m)) = (doc.nodes.get(&sid), meshes.get(&sid)) {
                            let n_aabb = crate::gizmos::tools::node_world_aabb(m, node.transform().to_mat4(), Some(frame));
                            let d_local = align_delta_on_axis(n_aabb, ref_aabb, h_axis, h_slot);
                            let g_min = n_aabb.0 + d_local;
                            let g_max = n_aabb.1 + d_local;
                            draw_wire_aabb(&painter, camera, vp_rect, frame, g_min, g_max, ORANGE_WORKPLANE);
                        }
                    }
                }
            }
            ActiveTool::Mirror => {
                let cx = (min.x + max.x) * 0.5;
                let cy = (min.y + max.y) * 0.5;
                let cz = (min.z + max.z) * 0.5;
                let arrows = [
                    (Axis3::X, Vec3::new(cx, min.y - 12.0, min.z)),
                    (Axis3::Y, Vec3::new(min.x - 12.0, cy, min.z)),
                    (Axis3::Z, Vec3::new(cx, cy, max.z + 12.0)),
                ];
                for (axis, lpos) in arrows {
                    let wpos = frame.local_to_world(lpos);
                    if let Some(sp) = camera.world_to_screen(wpos, vp_rect) {
                        let is_hov = hovered_mirror == Some(axis);
                        let col = if is_hov { HANDLE_HOVER_RED } else { Color32::from_rgb(31, 36, 45) };
                        let label = match axis { Axis3::X => "↔ X", Axis3::Y => "↕ Y", Axis3::Z => "⇅ Z" };
                        let pill = Rect::from_center_size(sp, EguiVec2::new(34.0, 22.0));
                        painter.rect_filled(pill, CornerRadius::same(11), col);
                        painter.rect_stroke(pill, CornerRadius::same(11), Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
                        painter.text(sp, egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), Color32::WHITE);
                        mirror_hits.push(MirrorHit { axis, screen_pos: sp, world_pos: wpos });
                    }
                }
                if let Some(h_axis) = hovered_mirror {
                    let pivot_world = frame.local_to_world(Vec3::new(cx, cy, cz));
                    let axis_world = match h_axis {
                        Axis3::X => frame.x_vec(),
                        Axis3::Y => frame.y_vec(),
                        Axis3::Z => frame.normal_vec(),
                    };
                    for &sid in selected {
                        if let (Some(node), Some(m)) = (doc.nodes.get(&sid), meshes.get(&sid)) {
                            let mm = mirror_transform_matrix(node.transform().to_mat4(), pivot_world, axis_world);
                            let (gmin, gmax) = crate::gizmos::tools::node_world_aabb(m, mm, Some(frame));
                            draw_wire_aabb(&painter, camera, vp_rect, frame, gmin, gmax, ORANGE_WORKPLANE);
                        }
                    }
                }
            }
            _ => {
                // Standard Tinkercad selection handles
                let handles = handle_world_positions(min, max, frame);
                for (kind, wpos) in handles {
                    let Some(sp) = camera.world_to_screen(wpos, vp_rect) else { continue; };
                    let active = hovered_handle == Some(kind) || drag_state.map(|d| d.kind == kind).unwrap_or(false);
                    match kind {
                        HandleKind::Corner(_) | HandleKind::TopHeight => {
                            let r = Rect::from_center_size(sp, EguiVec2::splat(if active { 11.0 } else { 9.0 }));
                            painter.rect_filled(r, CornerRadius::same(1), if active { HANDLE_HOVER_RED } else { Color32::WHITE });
                            painter.rect_stroke(r, CornerRadius::same(1), Stroke::new(1.3, Color32::from_rgb(45, 50, 58)), egui::StrokeKind::Outside);
                        }
                        HandleKind::EdgeMid(_) => {
                            let r = Rect::from_center_size(sp, EguiVec2::splat(if active { 10.0 } else { 8.0 }));
                            painter.rect_filled(r, CornerRadius::same(1), if active { HANDLE_HOVER_RED } else { Color32::from_rgb(31, 36, 45) });
                            painter.rect_stroke(r, CornerRadius::same(1), Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Outside);
                        }
                        HandleKind::LiftCone => {
                            let pts = vec![
                                sp + EguiVec2::new(0.0, -9.0),
                                sp + EguiVec2::new(-6.0, 4.0),
                                sp + EguiVec2::new(6.0, 4.0),
                            ];
                            painter.add(egui::Shape::convex_polygon(
                                pts,
                                if active { HANDLE_HOVER_RED } else { Color32::from_rgb(31, 36, 45) },
                                Stroke::new(1.0, Color32::WHITE),
                            ));
                        }
                        HandleKind::Rotate(axis) => {
                            let col = if active { HANDLE_HOVER_RED } else { Color32::from_rgb(45, 50, 58) };
                            let label = match axis { Axis3::Z => "↻", Axis3::X => "⟳", Axis3::Y => "⟲" };
                            painter.circle_filled(sp, 9.5, Color32::from_rgba_unmultiplied(255, 255, 255, 220));
                            painter.circle_stroke(sp, 9.5, Stroke::new(1.4, col));
                            painter.text(sp, egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(13.0), col);
                        }
                    }
                }

                // Protractor dial when dragging rotation
                if let Some(ds) = drag_state {
                    if let HandleKind::Rotate(axis) = ds.kind {
                        draw_protractor(&painter, ds.ruler_angle_center, ds.start_pointer_angle, ds.current_delta_angle_deg, axis);
                    }
                }

                // Dimension & Elevation badges
                let show_dims = hovered_handle.is_some() || drag_state.is_some() || dim_edit.is_some() || doc.ruler.visible;
                if show_dims {
                    let size = max - min;
                    let unit = doc.grid.unit;
                    let sx = unit.from_mm(size.x);
                    let sy = unit.from_mm(size.y);
                    let sz = unit.from_mm(size.z);
                    let elev = unit.from_mm(min.z);

                    if let Some(sp_x) = camera.world_to_screen(frame.local_to_world(Vec3::new((min.x + max.x) * 0.5, min.y - 6.0, min.z)), vp_rect) {
                        if draw_dim_badge(ui, &painter, sp_x, format!("{:.2}", sx), DimField::LengthX, dim_edit) {
                            clicked_dim = Some(DimField::LengthX);
                        }
                    }
                    if let Some(sp_y) = camera.world_to_screen(frame.local_to_world(Vec3::new(max.x + 8.0, (min.y + max.y) * 0.5, min.z)), vp_rect) {
                        if draw_dim_badge(ui, &painter, sp_y, format!("{:.2}", sy), DimField::WidthY, dim_edit) {
                            clicked_dim = Some(DimField::WidthY);
                        }
                    }
                    if let Some(sp_z) = camera.world_to_screen(frame.local_to_world(Vec3::new((min.x + max.x) * 0.5 + 10.0, (min.y + max.y) * 0.5, max.z)), vp_rect) {
                        if draw_dim_badge(ui, &painter, sp_z, format!("{:.2}", sz), DimField::HeightZ, dim_edit) {
                            clicked_dim = Some(DimField::HeightZ);
                        }
                    }
                    if elev.abs() > 0.01 || matches!(hovered_handle, Some(HandleKind::LiftCone)) || matches!(drag_state.map(|d| d.kind), Some(HandleKind::LiftCone)) {
                        if let Some(sp_e) = camera.world_to_screen(frame.local_to_world(Vec3::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5, max.z + 15.0)), vp_rect) {
                            if draw_dim_badge(ui, &painter, sp_e, format!("Z {:+.2}", elev), DimField::ElevationZ, dim_edit) {
                                clicked_dim = Some(DimField::ElevationZ);
                            }
                        }
                    }
                }

                // Ruler offsets if Ruler is visible
                if doc.ruler.visible {
                    let r_orig_local = frame.world_to_local(Vec3::from_array(doc.ruler.origin));
                    let ref_pt = if doc.ruler.use_midpoint { (min + max) * 0.5 } else { min };
                    let off = ref_pt - r_orig_local;
                    let unit = doc.grid.unit;
                    if let Some(sp) = camera.world_to_screen(frame.local_to_world(Vec3::new((r_orig_local.x + ref_pt.x) * 0.5, ref_pt.y, min.z)), vp_rect) {
                        if draw_dim_badge(ui, &painter, sp, format!("ΔX {:.2}", unit.from_mm(off.x)), DimField::RulerOffX, dim_edit) {
                            clicked_dim = Some(DimField::RulerOffX);
                        }
                    }
                    if let Some(sp) = camera.world_to_screen(frame.local_to_world(Vec3::new(ref_pt.x, (r_orig_local.y + ref_pt.y) * 0.5, min.z)), vp_rect) {
                        if draw_dim_badge(ui, &painter, sp, format!("ΔY {:.2}", unit.from_mm(off.y)), DimField::RulerOffY, dim_edit) {
                            clicked_dim = Some(DimField::RulerOffY);
                        }
                    }
                }
            }
        }
    }

    (align_hits, mirror_hits, clicked_dim)
}

fn draw_wire_aabb(
    painter: &egui::Painter,
    camera: &Camera,
    vp_rect: Rect,
    frame: &WorkplaneFrame,
    min: Vec3,
    max: Vec3,
    color: Color32,
) {
    let corners = [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(max.x, max.y, max.z),
        Vec3::new(min.x, max.y, max.z),
    ];
    let scr: Vec<Option<Pos2>> = corners
        .iter()
        .map(|&c| camera.world_to_screen(frame.local_to_world(c), vp_rect))
        .collect();
    let pairs = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for (a, b) in pairs {
        if let (Some(pa), Some(pb)) = (scr[a], scr[b]) {
            painter.line_segment([pa, pb], Stroke::new(1.5, color));
        }
    }
}

fn draw_protractor(painter: &egui::Painter, center: Pos2, start_ang: f32, delta_deg: f32, axis: Axis3) {
    let radius = 74.0;
    painter.circle_filled(center, radius, Color32::from_rgba_unmultiplied(255, 255, 255, 195));
    painter.circle_stroke(center, radius, Stroke::new(1.5, ACCENT_BLUE));
    painter.circle_stroke(center, radius * 0.62, Stroke::new(1.0, Color32::from_rgb(170, 195, 225)));

    for deg in (0..360).step_by(5) {
        let rad = (deg as f32).to_radians() + start_ang;
        let is_major = deg % 45 == 0;
        let r0 = if is_major { radius * 0.62 } else { radius * 0.88 };
        let p0 = center + EguiVec2::new(rad.cos() * r0, rad.sin() * r0);
        let p1 = center + EguiVec2::new(rad.cos() * radius, rad.sin() * radius);
        painter.line_segment([p0, p1], Stroke::new(if is_major { 1.4 } else { 0.8 }, Color32::from_gray(110)));
    }

    let cur_ang = start_ang + delta_deg.to_radians();
    let p_start = center + EguiVec2::new(start_ang.cos() * radius, start_ang.sin() * radius);
    let p_cur = center + EguiVec2::new(cur_ang.cos() * radius, cur_ang.sin() * radius);
    painter.line_segment([center, p_start], Stroke::new(1.5, Color32::from_gray(120)));
    painter.line_segment([center, p_cur], Stroke::new(2.2, HANDLE_HOVER_RED));

    let badge = Rect::from_center_size(center + EguiVec2::new(0.0, -radius - 16.0), EguiVec2::new(72.0, 22.0));
    painter.rect_filled(badge, CornerRadius::same(4), Color32::WHITE);
    painter.rect_stroke(badge, CornerRadius::same(4), Stroke::new(1.2, ACCENT_BLUE), egui::StrokeKind::Outside);
    let ax = match axis { Axis3::X => "X", Axis3::Y => "Y", Axis3::Z => "Z" };
    painter.text(badge.center(), egui::Align2::CENTER_CENTER, format!("{ax} {delta_deg:.1}°"), egui::FontId::proportional(11.5), TEXT_DARK);
}

fn draw_dim_badge(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    center: Pos2,
    label: String,
    field: DimField,
    dim_edit: &Option<DimensionEdit>,
) -> bool {
    if let Some(ed) = dim_edit {
        if ed.field == field {
            return false; // Rendered by interactive TextEdit Area in app loop
        }
    }
    let rect = Rect::from_center_size(center, EguiVec2::new(56.0, 20.0));
    painter.rect_filled(rect, CornerRadius::same(4), Color32::WHITE);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.1, Color32::from_rgb(160, 175, 195)), egui::StrokeKind::Outside);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, &label, egui::FontId::proportional(11.0), TEXT_DARK);
    let resp = ui.interact(rect, ui.scope_id().with(("dim_badge", field)), egui::Sense::click());
    resp.clicked()
}

pub fn hit_test_handle(
    pointer: Pos2,
    vp_rect: Rect,
    camera: &Camera,
    doc: &SceneDocument,
    selected: &[Uuid],
    meshes: &HashMap<Uuid, TriMesh>,
    frame: &WorkplaneFrame,
) -> Option<HandleKind> {
    let (min, max) = selection_aabb(doc, selected, meshes, Some(frame))?;
    let handles = handle_world_positions(min, max, frame);
    let mut best: Option<(HandleKind, f32)> = None;
    for (kind, wpos) in handles {
        if let Some(sp) = camera.world_to_screen(wpos, vp_rect) {
            let d = sp.distance(pointer);
            if d < 14.0 && best.map(|b| d < b.1).unwrap_or(true) {
                best = Some((kind, d));
            }
        }
    }
    best.map(|b| b.0)
}

/// Ray-plane intersection helper
pub fn intersect_ray_plane(origin: Vec3, dir: Vec3, plane_pt: Vec3, plane_n: Vec3) -> Option<Vec3> {
    let denom = dir.dot(plane_n);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (plane_pt - origin).dot(plane_n) / denom;
    if t >= 0.0 {
        Some(origin + dir * t)
    } else {
        None
    }
}

/// Apply handle scaling / lifting / rotation during active drag
pub fn apply_handle_drag(
    ds: &mut DragGizmoState,
    pointer: Pos2,
    vp_rect: Rect,
    camera: &Camera,
    doc: &mut SceneDocument,
    frame: &WorkplaneFrame,
    shift: bool,
    alt: bool,
) {
    let (ray_o, ray_d) = camera.screen_to_ray(pointer, vp_rect);
    let snap = if shift { 0.0 } else { doc.grid.snap };
    let (min0, max0) = ds.initial_aabb;
    let size0 = (max0 - min0).max(Vec3::splat(0.5));

    match ds.kind {
        HandleKind::Rotate(axis) => {
            let cur_ang = (pointer.y - ds.ruler_angle_center.y).atan2(pointer.x - ds.ruler_angle_center.x);
            let mut delta_deg = (cur_ang - ds.start_pointer_angle).to_degrees();
            // Wrap to [-180, 180]
            while delta_deg > 180.0 { delta_deg -= 360.0; }
            while delta_deg < -180.0 { delta_deg += 360.0; }
            let dist = pointer.distance(ds.ruler_angle_center);
            let step = if shift {
                45.0
            } else if dist < 74.0 {
                22.5
            } else {
                1.0
            };
            delta_deg = (delta_deg / step).round() * step;
            ds.current_delta_angle_deg = delta_deg;

            let pivot_local = (min0 + max0) * 0.5;
            let pivot_world = frame.local_to_world(pivot_local);
            let axis_world = match axis {
                Axis3::X => frame.x_vec(),
                Axis3::Y => frame.y_vec(),
                Axis3::Z => frame.normal_vec(),
            };
            let q = Quat::from_axis_angle(axis_world.normalize(), delta_deg.to_radians());
            let rot_mat = Mat4::from_translation(pivot_world)
                * Mat4::from_quat(q)
                * Mat4::from_translation(-pivot_world);

            for (id, t0) in &ds.initial_transforms {
                if let Some(node) = doc.nodes.get_mut(id) {
                    *node.transform_mut() = Transform3D::from_mat4(rot_mat * t0.to_mat4());
                }
            }
        }
        HandleKind::LiftCone => {
            let Some(hit) = intersect_ray_plane(ray_o, ray_d, ds.drag_plane_origin, ds.drag_plane_normal) else {
                return;
            };
            let dz = snap_value((hit - ds.start_hit).dot(frame.normal_vec()), snap);
            ds.current_lift_delta = dz;
            let delta_world = frame.normal_vec() * dz;
            for (id, t0) in &ds.initial_transforms {
                if let Some(node) = doc.nodes.get_mut(id) {
                    let mut next = *t0;
                    next.set_pos(t0.pos_vec() + delta_world);
                    *node.transform_mut() = next;
                }
            }
        }
        HandleKind::Corner(idx) => {
            let Some(hit) = intersect_ray_plane(ray_o, ray_d, ds.drag_plane_origin, ds.drag_plane_normal) else {
                return;
            };
            let d_local = frame.world_to_local(hit) - frame.world_to_local(ds.start_hit);
            let (sx_sign, sy_sign) = match idx {
                0 => (-1.0, -1.0),
                1 => (1.0, -1.0),
                2 => (1.0, 1.0),
                _ => (-1.0, 1.0),
            };
            let anchor_local = if alt {
                Vec3::new((min0.x + max0.x) * 0.5, (min0.y + max0.y) * 0.5, min0.z)
            } else {
                Vec3::new(
                    if sx_sign > 0.0 { min0.x } else { max0.x },
                    if sy_sign > 0.0 { min0.y } else { max0.y },
                    min0.z,
                )
            };
            let mult = if alt { 2.0 } else { 1.0 };
            let nx = snap_value((size0.x + sx_sign * d_local.x * mult).max(0.5), snap);
            let ny = snap_value((size0.y + sy_sign * d_local.y * mult).max(0.5), snap);
            let mut sx = (nx / size0.x).max(0.02);
            let mut sy = (ny / size0.y).max(0.02);
            let mut sz = 1.0;
            if shift {
                let u = sx.max(sy);
                sx = u;
                sy = u;
                sz = u;
            }
            apply_workplane_scale(ds, doc, frame, anchor_local, Vec3::new(sx, sy, sz));
        }
        HandleKind::EdgeMid(idx) => {
            let Some(hit) = intersect_ray_plane(ray_o, ray_d, ds.drag_plane_origin, ds.drag_plane_normal) else {
                return;
            };
            let d_local = frame.world_to_local(hit) - frame.world_to_local(ds.start_hit);
            let mult = if alt { 2.0 } else { 1.0 };
            let mut scale = Vec3::ONE;
            let anchor_local = match idx {
                0 => {
                    let ny = snap_value((size0.y - d_local.y * mult).max(0.5), snap);
                    scale.y = (ny / size0.y).max(0.02);
                    Vec3::new((min0.x + max0.x) * 0.5, if alt { (min0.y + max0.y) * 0.5 } else { max0.y }, min0.z)
                }
                1 => {
                    let nx = snap_value((size0.x + d_local.x * mult).max(0.5), snap);
                    scale.x = (nx / size0.x).max(0.02);
                    Vec3::new(if alt { (min0.x + max0.x) * 0.5 } else { min0.x }, (min0.y + max0.y) * 0.5, min0.z)
                }
                2 => {
                    let ny = snap_value((size0.y + d_local.y * mult).max(0.5), snap);
                    scale.y = (ny / size0.y).max(0.02);
                    Vec3::new((min0.x + max0.x) * 0.5, if alt { (min0.y + max0.y) * 0.5 } else { min0.y }, min0.z)
                }
                _ => {
                    let nx = snap_value((size0.x - d_local.x * mult).max(0.5), snap);
                    scale.x = (nx / size0.x).max(0.02);
                    Vec3::new(if alt { (min0.x + max0.x) * 0.5 } else { max0.x }, (min0.y + max0.y) * 0.5, min0.z)
                }
            };
            apply_workplane_scale(ds, doc, frame, anchor_local, scale);
        }
        HandleKind::TopHeight => {
            let Some(hit) = intersect_ray_plane(ray_o, ray_d, ds.drag_plane_origin, ds.drag_plane_normal) else {
                return;
            };
            let dz = (hit - ds.start_hit).dot(frame.normal_vec());
            let nz = snap_value((size0.z + dz).max(0.5), snap);
            let sz = (nz / size0.z).max(0.02);
            let anchor_local = Vec3::new((min0.x + max0.x) * 0.5, (min0.y + max0.y) * 0.5, min0.z);
            apply_workplane_scale(ds, doc, frame, anchor_local, Vec3::new(1.0, 1.0, sz));
        }
    }
}

pub fn apply_workplane_scale(
    ds: &DragGizmoState,
    doc: &mut SceneDocument,
    frame: &WorkplaneFrame,
    anchor_local: Vec3,
    scale_factors: Vec3,
) {
    let f_mat = frame.to_world_mat4();
    let f_inv = f_mat.inverse();
    let local_scale = Mat4::from_translation(anchor_local)
        * Mat4::from_scale(scale_factors)
        * Mat4::from_translation(-anchor_local);
    let world_op = f_mat * local_scale * f_inv;

    for (id, t0) in &ds.initial_transforms {
        if let Some(node) = doc.nodes.get_mut(id) {
            *node.transform_mut() = Transform3D::from_mat4(world_op * t0.to_mat4());
        }
    }
}

pub fn apply_exact_dimension_edit(
    field: DimField,
    value_user_unit: f32,
    doc: &mut SceneDocument,
    selected: &[Uuid],
    meshes: &HashMap<Uuid, TriMesh>,
    frame: &WorkplaneFrame,
) {
    let Some((min0, max0)) = selection_aabb(doc, selected, meshes, Some(frame)) else {
        return;
    };
    let size0 = (max0 - min0).max(Vec3::splat(0.1));
    let val_mm = doc.grid.unit.to_mm(value_user_unit);

    match field {
        DimField::LengthX => {
            if val_mm <= 0.1 { return; }
            let sx = val_mm / size0.x;
            let anchor = Vec3::new(min0.x, (min0.y + max0.y) * 0.5, min0.z);
            scale_selected_about(doc, selected, frame, anchor, Vec3::new(sx, 1.0, 1.0));
        }
        DimField::WidthY => {
            if val_mm <= 0.1 { return; }
            let sy = val_mm / size0.y;
            let anchor = Vec3::new((min0.x + max0.x) * 0.5, min0.y, min0.z);
            scale_selected_about(doc, selected, frame, anchor, Vec3::new(1.0, sy, 1.0));
        }
        DimField::HeightZ => {
            if val_mm <= 0.1 { return; }
            let sz = val_mm / size0.z;
            let anchor = Vec3::new((min0.x + max0.x) * 0.5, (min0.y + max0.y) * 0.5, min0.z);
            scale_selected_about(doc, selected, frame, anchor, Vec3::new(1.0, 1.0, sz));
        }
        DimField::ElevationZ => {
            let dz = val_mm - min0.z;
            let delta = frame.normal_vec() * dz;
            for &id in selected {
                if let Some(n) = doc.nodes.get_mut(&id) {
                    let p = n.transform().pos_vec() + delta;
                    n.transform_mut().set_pos(p);
                }
            }
        }
        DimField::RulerOffX => {
            let r_orig = frame.world_to_local(Vec3::from_array(doc.ruler.origin));
            let ref_pt = if doc.ruler.use_midpoint { (min0 + max0) * 0.5 } else { min0 };
            let dx = (r_orig.x + val_mm) - ref_pt.x;
            let delta = frame.x_vec() * dx;
            for &id in selected {
                if let Some(n) = doc.nodes.get_mut(&id) {
                    let p = n.transform().pos_vec() + delta;
                    n.transform_mut().set_pos(p);
                }
            }
        }
        DimField::RulerOffY => {
            let r_orig = frame.world_to_local(Vec3::from_array(doc.ruler.origin));
            let ref_pt = if doc.ruler.use_midpoint { (min0 + max0) * 0.5 } else { min0 };
            let dy = (r_orig.y + val_mm) - ref_pt.y;
            let delta = frame.y_vec() * dy;
            for &id in selected {
                if let Some(n) = doc.nodes.get_mut(&id) {
                    let p = n.transform().pos_vec() + delta;
                    n.transform_mut().set_pos(p);
                }
            }
        }
        DimField::AngleDeg(_) | DimField::RulerOffZ => {}
    }
    let _ = EulerRot::XYZ;
}

fn scale_selected_about(
    doc: &mut SceneDocument,
    selected: &[Uuid],
    frame: &WorkplaneFrame,
    anchor_local: Vec3,
    scale_factors: Vec3,
) {
    let f_mat = frame.to_world_mat4();
    let f_inv = f_mat.inverse();
    let local_scale = Mat4::from_translation(anchor_local)
        * Mat4::from_scale(scale_factors)
        * Mat4::from_translation(-anchor_local);
    let world_op = f_mat * local_scale * f_inv;
    for &id in selected {
        if let Some(node) = doc.nodes.get_mut(&id) {
            let next = Transform3D::from_mat4(world_op * node.transform().to_mat4());
            *node.transform_mut() = next;
        }
    }
}
