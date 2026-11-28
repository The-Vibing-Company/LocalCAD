use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, Key, Pos2, Rect, RichText, Stroke, TextureHandle,
    TextureOptions,
};
use uuid::Uuid;

use crate::kernel::csg::evaluate_node_local;
use crate::model::palette::{ACCENT_BLUE, BORDER_GRAY, ORANGE_WORKPLANE, TEXT_DARK, TEXT_MUTED};
use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode, ShapeParams};
use crate::renderer::thumbnails::render_mesh_thumbnail_angled;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchMode {
    Extrude,
    Revolve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchDrawTool {
    Polygon,
    Rectangle,
    Circle,
    Freehand,
    EditVertices,
}

#[derive(Debug, Clone)]
pub struct SketchEntry {
    pub points: Vec<[f32; 2]>,
    pub is_cutout: bool,
}

pub struct SketchEditorState {
    pub target_node_id: Option<Uuid>,
    pub mode: SketchMode,
    pub tool: SketchDrawTool,
    pub is_cutout: bool,
    pub snap_mm: f32,
    pub entries: Vec<SketchEntry>,
    pub undo_stack: Vec<Vec<SketchEntry>>,
    pub redo_stack: Vec<Vec<SketchEntry>>,
    pub active_poly: Vec<[f32; 2]>,
    pub drag_start: Option<[f32; 2]>,
    pub drag_current: Option<[f32; 2]>,
    pub dragging_vertex: Option<(usize, usize)>,

    // Extrude params
    pub height: f32,
    pub scale_top: f32,
    pub twist_degrees: f32,

    // Revolve params
    pub revolve_degrees: f32,
    pub sides: u32,
    pub revolve_offset: f32,

    // Orbitable 3D preview
    pub preview_yaw: f32,
    pub preview_pitch: f32,
    pub preview_tex: Option<TextureHandle>,
    pub dirty_preview: bool,
}

impl SketchEditorState {
    pub fn open_extrude(node_id: Option<Uuid>, params: Option<&ShapeParams>) -> Self {
        let mut entries = Vec::new();
        let (height, scale_top, twist_degrees) = if let Some(p) = params {
            for c in &p.contours {
                if c.len() >= 3 {
                    entries.push(SketchEntry { points: c.clone(), is_cutout: false });
                }
            }
            for c in &p.subtract_contours {
                if c.len() >= 3 {
                    entries.push(SketchEntry { points: c.clone(), is_cutout: true });
                }
            }
            (p.height, p.scale_top, p.twist_degrees)
        } else {
            let def = ShapeParams::default_for(PrimitiveType::ExtrudeSketch);
            for c in def.contours {
                entries.push(SketchEntry { points: c, is_cutout: false });
            }
            (def.height, def.scale_top, def.twist_degrees)
        };

        Self {
            target_node_id: node_id,
            mode: SketchMode::Extrude,
            tool: SketchDrawTool::Polygon,
            is_cutout: false,
            snap_mm: 1.0,
            entries,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_poly: Vec::new(),
            drag_start: None,
            drag_current: None,
            dragging_vertex: None,
            height,
            scale_top,
            twist_degrees,
            revolve_degrees: 360.0,
            sides: 32,
            revolve_offset: 0.0,
            preview_yaw: -0.85,
            preview_pitch: 0.55,
            preview_tex: None,
            dirty_preview: true,
        }
    }

    pub fn open_revolve(node_id: Option<Uuid>, params: Option<&ShapeParams>) -> Self {
        let mut entries = Vec::new();
        let (revolve_degrees, sides, revolve_offset) = if let Some(p) = params {
            for c in &p.contours {
                if c.len() >= 3 {
                    entries.push(SketchEntry { points: c.clone(), is_cutout: false });
                }
            }
            for c in &p.subtract_contours {
                if c.len() >= 3 {
                    entries.push(SketchEntry { points: c.clone(), is_cutout: true });
                }
            }
            (p.revolve_degrees, p.sides, p.revolve_offset)
        } else {
            let def = ShapeParams::default_for(PrimitiveType::RevolveSketch);
            for c in def.contours {
                entries.push(SketchEntry { points: c, is_cutout: false });
            }
            (def.revolve_degrees, def.sides, def.revolve_offset)
        };

        Self {
            target_node_id: node_id,
            mode: SketchMode::Revolve,
            tool: SketchDrawTool::Polygon,
            is_cutout: false,
            snap_mm: 1.0,
            entries,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_poly: Vec::new(),
            drag_start: None,
            drag_current: None,
            dragging_vertex: None,
            height: 10.0,
            scale_top: 1.0,
            twist_degrees: 0.0,
            revolve_degrees,
            sides,
            revolve_offset,
            preview_yaw: -0.85,
            preview_pitch: 0.42,
            preview_tex: None,
            dirty_preview: true,
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.entries.clone());
        if self.undo_stack.len() > 80 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn split_contours(&self) -> (Vec<Vec<[f32; 2]>>, Vec<Vec<[f32; 2]>>) {
        let mut add = Vec::new();
        let mut sub = Vec::new();
        for e in &self.entries {
            if e.points.len() >= 3 {
                if e.is_cutout {
                    sub.push(e.points.clone());
                } else {
                    add.push(e.points.clone());
                }
            }
        }
        (add, sub)
    }

    fn build_preview_node(&self) -> SceneNode {
        let kind = match self.mode {
            SketchMode::Extrude => PrimitiveType::ExtrudeSketch,
            SketchMode::Revolve => PrimitiveType::RevolveSketch,
        };
        let mut node = SceneNode::new_primitive(kind, ShapeMode::Solid, glam::Vec3::ZERO);
        if let SceneNode::Primitive(ref mut p) = node {
            let (add, sub) = self.split_contours();
            p.params.contours = add;
            p.params.subtract_contours = sub;
            p.params.height = self.height;
            p.params.scale_top = self.scale_top;
            p.params.twist_degrees = self.twist_degrees;
            p.params.revolve_degrees = self.revolve_degrees;
            p.params.sides = self.sides;
            p.params.revolve_offset = self.revolve_offset;
        }
        node
    }
}

pub enum SketchAction {
    None,
    DoneExtrude {
        target_id: Option<Uuid>,
        contours: Vec<Vec<[f32; 2]>>,
        subtract_contours: Vec<Vec<[f32; 2]>>,
        height: f32,
        scale_top: f32,
        twist_degrees: f32,
    },
    DoneRevolve {
        target_id: Option<Uuid>,
        contours: Vec<Vec<[f32; 2]>>,
        subtract_contours: Vec<Vec<[f32; 2]>>,
        revolve_degrees: f32,
        sides: u32,
        revolve_offset: f32,
    },
    Cancel,
}

pub fn show_sketch_modal(ctx: &egui::Context, st: &mut SketchEditorState) -> SketchAction {
    let mut action = SketchAction::None;

    if st.dirty_preview {
        let node = st.build_preview_node();
        let mesh = evaluate_node_local(&node);
        let rgba = render_mesh_thumbnail_angled(
            &mesh,
            180,
            180,
            false,
            [236, 244, 253, 255],
            st.preview_yaw,
            st.preview_pitch,
        );
        let img = ColorImage::from_rgba_unmultiplied([180, 180], &rgba);
        st.preview_tex = Some(ctx.load_texture("sketch_preview", img, TextureOptions::LINEAR));
        st.dirty_preview = false;
    }

    let title = match st.mode {
        SketchMode::Extrude => "Extrude Sketch",
        SketchMode::Revolve => "Revolve Sketch",
    };

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(720.0);

            // Top tool bar inside sketch modal
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.tool, SketchDrawTool::Polygon, "⬟ Polygon");
                ui.selectable_value(&mut st.tool, SketchDrawTool::Rectangle, "▭ Rect");
                ui.selectable_value(&mut st.tool, SketchDrawTool::Circle, "◯ Circle");
                ui.selectable_value(&mut st.tool, SketchDrawTool::Freehand, "〰 Freehand");
                ui.selectable_value(&mut st.tool, SketchDrawTool::EditVertices, "⌖ Edit Pts");

                ui.separator();
                if ui.selectable_label(!st.is_cutout, RichText::new("● Add Solid").color(ACCENT_BLUE)).clicked() {
                    st.is_cutout = false;
                }
                if ui.selectable_label(st.is_cutout, RichText::new("⊘ Cut Hole").color(Color32::from_rgb(215, 65, 55))).clicked() {
                    st.is_cutout = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("sketch_snap_cb")
                        .width(72.0)
                        .selected_text(if st.snap_mm <= 0.0 { "Snap: Off".to_string() } else { format!("Snap: {}mm", st.snap_mm) })
                        .show_ui(ui, |ui| {
                            for (val, lbl) in [(0.0, "Off"), (0.5, "0.5mm"), (1.0, "1mm"), (2.0, "2mm"), (5.0, "5mm")] {
                                ui.selectable_value(&mut st.snap_mm, val, lbl);
                            }
                        });
                });
            });
            ui.separator();

            ui.horizontal(|ui| {
                // Left 2D sketch canvas
                let canvas_size = egui::vec2(480.0, 400.0);
                let (rect, resp) = ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(233, 243, 253));

                let px_per_mm = 8.0;
                // In Revolve mode, shift X=0 axis slightly left so users have roomy +X drawing area
                let origin = match st.mode {
                    SketchMode::Extrude => rect.center(),
                    SketchMode::Revolve => Pos2::new(rect.left() + 140.0, rect.bottom() - 75.0),
                };

                let mm_to_scr = |p: [f32; 2]| Pos2::new(origin.x + p[0] * px_per_mm, origin.y - p[1] * px_per_mm);
                let scr_to_mm_raw = |p: Pos2| [(p.x - origin.x) / px_per_mm, (origin.y - p.y) / px_per_mm];
                let snap_pt = |p: [f32; 2]| -> [f32; 2] {
                    if st.snap_mm <= 1e-4 {
                        p
                    } else {
                        [(p[0] / st.snap_mm).round() * st.snap_mm, (p[1] / st.snap_mm).round() * st.snap_mm]
                    }
                };

                // Dim x < 0 side in Revolve mode
                if st.mode == SketchMode::Revolve {
                    let neg_rect = Rect::from_min_max(rect.min, Pos2::new(origin.x, rect.bottom()));
                    painter.rect_filled(neg_rect, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(180, 195, 210, 55));
                }

                // Grid lines
                for step in -60..=60 {
                    let x = origin.x + step as f32 * px_per_mm;
                    if x >= rect.left() && x <= rect.right() {
                        let col = if step == 0 {
                            if st.mode == SketchMode::Revolve { ORANGE_WORKPLANE } else { Color32::from_rgb(100, 155, 220) }
                        } else if step % 10 == 0 {
                            Color32::from_rgb(160, 200, 238)
                        } else if step % 2 == 0 {
                            Color32::from_rgb(208, 226, 246)
                        } else {
                            continue;
                        };
                        let w = if step == 0 { 1.8 } else { 1.0 };
                        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(w, col));
                    }
                    let y = origin.y - step as f32 * px_per_mm;
                    if y >= rect.top() && y <= rect.bottom() {
                        let col = if step == 0 {
                            Color32::from_rgb(100, 155, 220)
                        } else if step % 10 == 0 {
                            Color32::from_rgb(160, 200, 238)
                        } else if step % 2 == 0 {
                            Color32::from_rgb(208, 226, 246)
                        } else {
                            continue;
                        };
                        let w = if step == 0 { 1.4 } else { 1.0 };
                        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(w, col));
                    }
                }

                if st.mode == SketchMode::Revolve {
                    painter.text(
                        Pos2::new(origin.x + 6.0, rect.top() + 8.0),
                        egui::Align2::LEFT_TOP,
                        "Revolution Axis (X=0)",
                        egui::FontId::proportional(10.5),
                        ORANGE_WORKPLANE,
                    );
                }

                // Draw placed sketch entries
                for entry in &st.entries {
                    let pts: Vec<Pos2> = entry.points.iter().map(|&p| mm_to_scr(p)).collect();
                    if pts.len() >= 3 {
                        let fill = if entry.is_cutout {
                            Color32::from_rgba_unmultiplied(231, 76, 60, 70)
                        } else {
                            Color32::from_rgba_unmultiplied(26, 133, 255, 85)
                        };
                        let stroke_c = if entry.is_cutout {
                            Color32::from_rgb(215, 65, 55)
                        } else {
                            ACCENT_BLUE
                        };
                        painter.add(egui::Shape::convex_polygon(pts.clone(), Color32::TRANSPARENT, Stroke::NONE));
                        // Fill via closed polygon overlay if simple, plus crisp outline
                        painter.add(egui::Shape::Path(egui::epaint::PathShape {
                            points: pts.clone(),
                            closed: true,
                            fill,
                            stroke: Stroke::new(1.8, stroke_c).into(),
                        }));

                        // Mirror ghost in Revolve mode
                        if st.mode == SketchMode::Revolve && !entry.is_cutout {
                            let ghost: Vec<Pos2> = entry
                                .points
                                .iter()
                                .map(|&[x, y]| mm_to_scr([-(x.max(0.0) + st.revolve_offset), y]))
                                .collect();
                            painter.add(egui::Shape::closed_line(
                                ghost,
                                Stroke::new(1.0, Color32::from_rgba_unmultiplied(99, 102, 241, 95)),
                            ));
                        }
                    }

                    if st.tool == SketchDrawTool::EditVertices {
                        for &sp in &pts {
                            painter.circle_filled(sp, 4.5, Color32::WHITE);
                            painter.circle_stroke(sp, 4.5, Stroke::new(1.4, ACCENT_BLUE));
                        }
                    }
                }

                // Draw active in-progress shape
                let hover_pos = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p));
                let cursor_mm = hover_pos.map(|p| snap_pt(scr_to_mm_raw(p)));

                if !st.active_poly.is_empty() {
                    let mut pts: Vec<Pos2> = st.active_poly.iter().map(|&p| mm_to_scr(p)).collect();
                    if st.tool == SketchDrawTool::Polygon {
                        if let Some(cm) = cursor_mm {
                            let last = *st.active_poly.last().unwrap();
                            let len = (cm[0] - last[0]).hypot(cm[1] - last[1]);
                            let sc = mm_to_scr(cm);
                            pts.push(sc);
                            painter.text(
                                sc + egui::vec2(8.0, -10.0),
                                egui::Align2::LEFT_BOTTOM,
                                format!("{len:.1} mm"),
                                egui::FontId::proportional(10.5),
                                TEXT_DARK,
                            );
                        }
                    }
                    painter.add(egui::Shape::line(pts, Stroke::new(2.0, ACCENT_BLUE)));
                    for &p in &st.active_poly {
                        painter.circle_filled(mm_to_scr(p), 3.5, ACCENT_BLUE);
                    }
                }

                if let (Some(a), Some(b)) = (st.drag_start, st.drag_current) {
                    match st.tool {
                        SketchDrawTool::Rectangle => {
                            let r = Rect::from_two_pos(mm_to_scr(a), mm_to_scr(b));
                            painter.rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(26, 133, 255, 60));
                            painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.6, ACCENT_BLUE), egui::StrokeKind::Inside);
                            let w = (b[0] - a[0]).abs();
                            let h = (b[1] - a[1]).abs();
                            painter.text(
                                r.center_top() - egui::vec2(0.0, 4.0),
                                egui::Align2::CENTER_BOTTOM,
                                format!("{w:.1} × {h:.1} mm"),
                                egui::FontId::proportional(11.0),
                                TEXT_DARK,
                            );
                        }
                        SketchDrawTool::Circle => {
                            let r_mm = (b[0] - a[0]).hypot(b[1] - a[1]);
                            let c_scr = mm_to_scr(a);
                            let r_px = r_mm * px_per_mm;
                            painter.circle_filled(c_scr, r_px, Color32::from_rgba_unmultiplied(26, 133, 255, 60));
                            painter.circle_stroke(c_scr, r_px, Stroke::new(1.6, ACCENT_BLUE));
                            painter.text(
                                c_scr + egui::vec2(0.0, -r_px - 6.0),
                                egui::Align2::CENTER_BOTTOM,
                                format!("R {r_mm:.1} mm"),
                                egui::FontId::proportional(11.0),
                                TEXT_DARK,
                            );
                        }
                        _ => {}
                    }
                }

                // Canvas mouse interactions
                match st.tool {
                    SketchDrawTool::Polygon => {
                        if resp.clicked() {
                            if let Some(cm) = cursor_mm {
                                let closed_by_first = st.active_poly.len() >= 3
                                    && mm_to_scr(st.active_poly[0]).distance(mm_to_scr(cm)) < 10.0;
                                if closed_by_first {
                                    let poly = std::mem::take(&mut st.active_poly);
                                    st.push_undo();
                                    st.entries.push(SketchEntry { points: poly, is_cutout: st.is_cutout });
                                    st.dirty_preview = true;
                                } else {
                                    st.active_poly.push(cm);
                                }
                            }
                        }
                        if (resp.secondary_clicked() || resp.double_clicked() || ui.input(|i| i.key_pressed(Key::Enter)))
                            && st.active_poly.len() >= 3
                        {
                            let poly = std::mem::take(&mut st.active_poly);
                            st.push_undo();
                            st.entries.push(SketchEntry { points: poly, is_cutout: st.is_cutout });
                            st.dirty_preview = true;
                        }
                    }
                    SketchDrawTool::Rectangle | SketchDrawTool::Circle => {
                        if resp.drag_started() {
                            st.drag_start = cursor_mm;
                            st.drag_current = cursor_mm;
                        }
                        if resp.dragged() {
                            if let Some(cm) = cursor_mm {
                                st.drag_current = Some(cm);
                            }
                        }
                        if resp.drag_stopped() {
                            if let (Some(a), Some(b)) = (st.drag_start.take(), st.drag_current.take()) {
                                let poly = if st.tool == SketchDrawTool::Rectangle {
                                    let x0 = a[0].min(b[0]);
                                    let x1 = a[0].max(b[0]);
                                    let y0 = a[1].min(b[1]);
                                    let y1 = a[1].max(b[1]);
                                    if (x1 - x0) > 0.4 && (y1 - y0) > 0.4 {
                                        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
                                    } else {
                                        Vec::new()
                                    }
                                } else {
                                    let r = (b[0] - a[0]).hypot(b[1] - a[1]);
                                    if r > 0.5 {
                                        (0..28)
                                            .map(|i| {
                                                let ang = std::f32::consts::TAU * (i as f32 / 28.0);
                                                [a[0] + r * ang.cos(), a[1] + r * ang.sin()]
                                            })
                                            .collect()
                                    } else {
                                        Vec::new()
                                    }
                                };
                                if poly.len() >= 3 {
                                    st.push_undo();
                                    st.entries.push(SketchEntry { points: poly, is_cutout: st.is_cutout });
                                    st.dirty_preview = true;
                                }
                            }
                        }
                    }
                    SketchDrawTool::Freehand => {
                        if resp.drag_started() {
                            st.active_poly.clear();
                            if let Some(p) = hover_pos {
                                st.active_poly.push(scr_to_mm_raw(p));
                            }
                        }
                        if resp.dragged() {
                            if let Some(p) = hover_pos {
                                let mp = scr_to_mm_raw(p);
                                let add = st
                                    .active_poly
                                    .last()
                                    .map(|l| (l[0] - mp[0]).hypot(l[1] - mp[1]) > 0.8)
                                    .unwrap_or(true);
                                if add {
                                    st.active_poly.push(mp);
                                }
                            }
                        }
                        if resp.drag_stopped() && st.active_poly.len() >= 3 {
                            let poly = std::mem::take(&mut st.active_poly);
                            st.push_undo();
                            st.entries.push(SketchEntry { points: poly, is_cutout: st.is_cutout });
                            st.dirty_preview = true;
                        }
                    }
                    SketchDrawTool::EditVertices => {
                        if resp.drag_started() {
                            if let Some(hp) = hover_pos {
                                let mut hit = None;
                                'find_v: for (ei, entry) in st.entries.iter().enumerate() {
                                    for (vi, &pt) in entry.points.iter().enumerate() {
                                        if mm_to_scr(pt).distance(hp) < 10.0 {
                                            hit = Some((ei, vi));
                                            break 'find_v;
                                        }
                                    }
                                }
                                if let Some((ei, vi)) = hit {
                                    st.push_undo();
                                    st.dragging_vertex = Some((ei, vi));
                                }
                            }
                        }
                        if resp.dragged() {
                            if let (Some((ei, vi)), Some(cm)) = (st.dragging_vertex, cursor_mm) {
                                if let Some(entry) = st.entries.get_mut(ei) {
                                    if let Some(v) = entry.points.get_mut(vi) {
                                        *v = cm;
                                        st.dirty_preview = true;
                                    }
                                }
                            }
                        }
                        if resp.drag_stopped() {
                            st.dragging_vertex = None;
                        }
                    }
                }

                // Border & coordinate readout
                painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.2, ACCENT_BLUE), egui::StrokeKind::Inside);
                if let Some(cm) = cursor_mm {
                    painter.text(
                        rect.left_bottom() + egui::vec2(8.0, -6.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("X: {:.1} mm   Y: {:.1} mm", cm[0], cm[1]),
                        egui::FontId::proportional(10.5),
                        TEXT_DARK,
                    );
                }

                ui.add_space(10.0);

                // Right sidebar: orbitable 3D preview + parameters + presets
                ui.vertical(|ui| {
                    ui.set_width(210.0);
                    ui.label(RichText::new("3D Preview (drag to orbit)").strong().color(TEXT_DARK));
                    if let Some(ref tex) = st.preview_tex {
                        let (pr, prev_resp) = ui.allocate_exact_size(egui::vec2(180.0, 180.0), egui::Sense::drag());
                        ui.painter().image(
                            tex.id(),
                            pr,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.painter().rect_stroke(pr, CornerRadius::same(4), Stroke::new(1.0, BORDER_GRAY), egui::StrokeKind::Inside);
                        if prev_resp.dragged() {
                            let d = prev_resp.drag_delta();
                            st.preview_yaw -= d.x * 0.015;
                            st.preview_pitch = (st.preview_pitch + d.y * 0.015).clamp(-1.4, 1.4);
                            st.dirty_preview = true;
                        }
                    }

                    ui.add_space(6.0);
                    match st.mode {
                        SketchMode::Extrude => {
                            ui.label(RichText::new("Extrude Settings").strong().color(TEXT_DARK));
                            if ui.add(egui::Slider::new(&mut st.height, 1.0..=80.0).text("Height")).changed() {
                                st.dirty_preview = true;
                            }
                            if ui.add(egui::Slider::new(&mut st.scale_top, 0.2..=2.0).text("Taper")).changed() {
                                st.dirty_preview = true;
                            }
                            if ui.add(egui::Slider::new(&mut st.twist_degrees, -180.0..=180.0).text("Twist°")).changed() {
                                st.dirty_preview = true;
                            }
                        }
                        SketchMode::Revolve => {
                            ui.label(RichText::new("Revolve Settings").strong().color(TEXT_DARK));
                            if ui.add(egui::Slider::new(&mut st.revolve_degrees, 15.0..=360.0).text("Angle°")).changed() {
                                st.dirty_preview = true;
                            }
                            if ui.add(egui::Slider::new(&mut st.sides, 8..=64).text("Sides")).changed() {
                                st.dirty_preview = true;
                            }
                            if ui.add(egui::Slider::new(&mut st.revolve_offset, 0.0..=20.0).text("Offset")).changed() {
                                st.dirty_preview = true;
                            }
                            ui.add_space(4.0);
                            ui.label(RichText::new("Profile Presets").size(11.5).color(TEXT_MUTED));
                            ui.horizontal(|ui| {
                                if ui.small_button("Vase").clicked() {
                                    st.push_undo();
                                    st.entries = vec![SketchEntry {
                                        points: ShapeParams::default_for(PrimitiveType::RevolveSketch).contours.remove(0),
                                        is_cutout: false,
                                    }];
                                    st.dirty_preview = true;
                                }
                                if ui.small_button("Bowl").clicked() {
                                    st.push_undo();
                                    st.entries = vec![SketchEntry {
                                        points: vec![[0.0, 0.0], [7.0, 0.0], [12.0, 10.0], [10.0, 10.0], [5.8, 2.0], [0.0, 2.0]],
                                        is_cutout: false,
                                    }];
                                    st.dirty_preview = true;
                                }
                                if ui.small_button("Wheel").clicked() {
                                    st.push_undo();
                                    st.entries = vec![SketchEntry {
                                        points: vec![[3.0, 0.0], [11.0, 0.0], [11.0, 6.0], [3.0, 6.0]],
                                        is_cutout: false,
                                    }];
                                    st.dirty_preview = true;
                                }
                            });
                        }
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!st.undo_stack.is_empty(), egui::Button::new("↶ Undo")).clicked() {
                            if let Some(prev) = st.undo_stack.pop() {
                                st.redo_stack.push(st.entries.clone());
                                st.entries = prev;
                                st.dirty_preview = true;
                            }
                        }
                        if ui.add_enabled(!st.redo_stack.is_empty(), egui::Button::new("↷ Redo")).clicked() {
                            if let Some(next) = st.redo_stack.pop() {
                                st.undo_stack.push(st.entries.clone());
                                st.entries = next;
                                st.dirty_preview = true;
                            }
                        }
                        if ui.button("Clear").clicked() {
                            st.push_undo();
                            st.entries.clear();
                            st.active_poly.clear();
                            st.dirty_preview = true;
                        }
                    });
                    ui.add_space(4.0);
                    let hint = match st.tool {
                        SketchDrawTool::Polygon => "Click points, click start or Right-click/Enter to close.",
                        SketchDrawTool::Rectangle => "Drag diagonally to draw rectangle.",
                        SketchDrawTool::Circle => "Drag from center to set radius.",
                        SketchDrawTool::Freehand => "Drag to draw closed shape.",
                        SketchDrawTool::EditVertices => "Drag white handles to reshape.",
                    };
                    ui.label(RichText::new(hint).size(11.0).color(TEXT_MUTED));
                });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    action = SketchAction::Cancel;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Done").strong().color(Color32::WHITE)).fill(ACCENT_BLUE))
                        .clicked()
                    {
                        let (add, sub) = st.split_contours();
                        action = match st.mode {
                            SketchMode::Extrude => SketchAction::DoneExtrude {
                                target_id: st.target_node_id,
                                contours: add,
                                subtract_contours: sub,
                                height: st.height,
                                scale_top: st.scale_top,
                                twist_degrees: st.twist_degrees,
                            },
                            SketchMode::Revolve => SketchAction::DoneRevolve {
                                target_id: st.target_node_id,
                                contours: add,
                                subtract_contours: sub,
                                revolve_degrees: st.revolve_degrees,
                                sides: st.sides,
                                revolve_offset: st.revolve_offset,
                            },
                        };
                    }
                });
            });
        });

    action
}
