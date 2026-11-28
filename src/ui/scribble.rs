use eframe::egui::{self, Color32, ColorImage, CornerRadius, Pos2, Rect, RichText, Stroke, TextureHandle, TextureOptions};
use uuid::Uuid;

use crate::kernel::csg::evaluate_node_local;
use crate::model::palette::{ACCENT_BLUE, BORDER_GRAY, TEXT_DARK, TEXT_MUTED};
use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode};
use crate::renderer::thumbnails::render_mesh_thumbnail_angled;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScribbleTool {
    Draw,
    Shape,
    Erase,
    EraseShape,
}

#[derive(Debug, Clone)]
pub struct ScribbleOp {
    pub points: Vec<[f32; 2]>,
    pub is_erase: bool,
}

pub struct ScribbleEditorState {
    pub target_node_id: Option<Uuid>,
    pub tool: ScribbleTool,
    pub brush_radius: f32,
    pub ops: Vec<ScribbleOp>,
    pub redo_ops: Vec<ScribbleOp>,
    pub active_stroke: Vec<[f32; 2]>,
    pub preview_tex: Option<TextureHandle>,
    pub preview_yaw: f32,
    pub preview_pitch: f32,
    pub dirty_preview: bool,
    pub height: f32,
}

impl ScribbleEditorState {
    pub fn open_for(
        node_id: Option<Uuid>,
        existing_contours: Vec<Vec<[f32; 2]>>,
        existing_subtract: Vec<Vec<[f32; 2]>>,
        height: f32,
    ) -> Self {
        let mut ops = Vec::new();
        for c in existing_contours {
            if c.len() >= 3 {
                ops.push(ScribbleOp { points: c, is_erase: false });
            }
        }
        for c in existing_subtract {
            if c.len() >= 3 {
                ops.push(ScribbleOp { points: c, is_erase: true });
            }
        }
        Self {
            target_node_id: node_id,
            tool: ScribbleTool::Draw,
            brush_radius: 1.8,
            ops,
            redo_ops: Vec::new(),
            active_stroke: Vec::new(),
            preview_tex: None,
            preview_yaw: -0.85,
            preview_pitch: 0.60,
            dirty_preview: true,
            height,
        }
    }

    pub fn split_contours(&self) -> (Vec<Vec<[f32; 2]>>, Vec<Vec<[f32; 2]>>) {
        let mut add = Vec::new();
        let mut sub = Vec::new();
        for op in &self.ops {
            let poly = if op.points.len() >= 3 {
                op.points.clone()
            } else if op.points.len() >= 2 {
                thicken_polyline(&op.points, self.brush_radius)
            } else {
                Vec::new()
            };
            if poly.len() >= 3 {
                if op.is_erase {
                    sub.push(poly);
                } else {
                    add.push(poly);
                }
            }
        }
        (add, sub)
    }
}

fn thicken_polyline(pts: &[[f32; 2]], r: f32) -> Vec<[f32; 2]> {
    if pts.len() < 2 {
        return Vec::new();
    }
    let mut left = Vec::with_capacity(pts.len());
    let mut right = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let prev = pts[i.saturating_sub(1)];
        let next = pts[(i + 1).min(pts.len() - 1)];
        let dx = next[0] - prev[0];
        let dy = next[1] - prev[1];
        let len = dx.hypot(dy).max(1e-4);
        let nx = -dy / len * r;
        let ny = dx / len * r;
        left.push([pts[i][0] + nx, pts[i][1] + ny]);
        right.push([pts[i][0] - nx, pts[i][1] - ny]);
    }
    right.reverse();
    left.extend(right);
    left
}

pub enum ScribbleAction {
    None,
    Done {
        target_id: Option<Uuid>,
        contours: Vec<Vec<[f32; 2]>>,
        subtract_contours: Vec<Vec<[f32; 2]>>,
        height: f32,
    },
    Cancel,
}

pub fn show_scribble_modal(ctx: &egui::Context, st: &mut ScribbleEditorState) -> ScribbleAction {
    let mut action = ScribbleAction::None;

    if st.dirty_preview {
        let (add, sub) = st.split_contours();
        let mut node = SceneNode::new_primitive(PrimitiveType::Scribble, ShapeMode::Solid, glam::Vec3::ZERO);
        if let SceneNode::Primitive(ref mut p) = node {
            p.params.contours = add;
            p.params.subtract_contours = sub;
            p.params.height = st.height;
        }
        let mesh = evaluate_node_local(&node);
        let rgba = render_mesh_thumbnail_angled(
            &mesh,
            165,
            165,
            false,
            [235, 243, 252, 255],
            st.preview_yaw,
            st.preview_pitch,
        );
        let img = ColorImage::from_rgba_unmultiplied([165, 165], &rgba);
        st.preview_tex = Some(ctx.load_texture("scribble_preview", img, TextureOptions::LINEAR));
        st.dirty_preview = false;
    }

    egui::Window::new("Scribble")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(675.0);
            ui.horizontal(|ui| {
                // Left 2D drawing canvas
                let canvas_size = egui::vec2(465.0, 390.0);
                let (rect, resp) = ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                let bg_blue = Color32::from_rgb(232, 242, 252);
                painter.rect_filled(rect, CornerRadius::same(4), bg_blue);

                let px_per_mm = 7.5;
                let center = rect.center();
                for step in (-30..=30).step_by(2) {
                    let off = step as f32 * px_per_mm;
                    let col = if step % 10 == 0 {
                        Color32::from_rgb(155, 195, 235)
                    } else {
                        Color32::from_rgb(205, 224, 245)
                    };
                    if (center.x + off) >= rect.left() && (center.x + off) <= rect.right() {
                        painter.line_segment(
                            [Pos2::new(center.x + off, rect.top()), Pos2::new(center.x + off, rect.bottom())],
                            Stroke::new(1.0, col),
                        );
                    }
                    if (center.y + off) >= rect.top() && (center.y + off) <= rect.bottom() {
                        painter.line_segment(
                            [Pos2::new(rect.left(), center.y + off), Pos2::new(rect.right(), center.y + off)],
                            Stroke::new(1.0, col),
                        );
                    }
                }
                painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.2, ACCENT_BLUE), egui::StrokeKind::Inside);

                let mm_to_scr = |p: [f32; 2]| Pos2::new(center.x + p[0] * px_per_mm, center.y - p[1] * px_per_mm);
                let scr_to_mm = |p: Pos2| [(p.x - center.x) / px_per_mm, (center.y - p.y) / px_per_mm];

                // Draw placed ops in chronological order so erasers visually carve out blue areas
                for op in &st.ops {
                    let pts: Vec<Pos2> = op.points.iter().map(|&p| mm_to_scr(p)).collect();
                    if pts.len() >= 3 {
                        let fill = if op.is_erase { bg_blue } else { Color32::from_rgb(59, 130, 246) };
                        let stroke = if op.is_erase {
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(215, 70, 60, 120))
                        } else {
                            Stroke::new(1.0, Color32::from_rgb(37, 99, 235))
                        };
                        painter.add(egui::Shape::Path(egui::epaint::PathShape {
                            points: pts,
                            closed: true,
                            fill,
                            stroke: stroke.into(),
                        }));
                    }
                }

                if st.active_stroke.len() >= 2 {
                    let pts: Vec<Pos2> = st.active_stroke.iter().map(|&p| mm_to_scr(p)).collect();
                    let col = match st.tool {
                        ScribbleTool::Erase | ScribbleTool::EraseShape => Color32::from_rgb(225, 75, 65),
                        _ => Color32::from_rgb(37, 99, 235),
                    };
                    painter.add(egui::Shape::line(pts, Stroke::new(st.brush_radius * px_per_mm * 1.4, col)));
                }

                // Interaction
                if let Some(pos) = resp.interact_pointer_pos() {
                    let mpt = scr_to_mm(pos);
                    if resp.dragged() {
                        let push = st
                            .active_stroke
                            .last()
                            .map(|last| (last[0] - mpt[0]).hypot(last[1] - mpt[1]) > 0.65)
                            .unwrap_or(true);
                        if push {
                            st.active_stroke.push(mpt);
                        }
                    }
                }
                if resp.drag_stopped() && st.active_stroke.len() >= 2 {
                    let raw = std::mem::take(&mut st.active_stroke);
                    let is_erase = matches!(st.tool, ScribbleTool::Erase | ScribbleTool::EraseShape);
                    let finished = match st.tool {
                        ScribbleTool::Shape | ScribbleTool::EraseShape if raw.len() >= 3 => raw,
                        _ => thicken_polyline(&raw, st.brush_radius),
                    };
                    if finished.len() >= 3 {
                        st.ops.push(ScribbleOp { points: finished, is_erase });
                        st.redo_ops.clear();
                        st.dirty_preview = true;
                    }
                }

                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("3D Preview (drag to spin)").strong().color(TEXT_DARK));
                    if let Some(ref tex) = st.preview_tex {
                        let (pr, prev_resp) = ui.allocate_exact_size(egui::vec2(165.0, 165.0), egui::Sense::drag());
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
                    ui.label(RichText::new("Tools").strong().color(TEXT_DARK));
                    ui.selectable_value(&mut st.tool, ScribbleTool::Draw, "✏ Draw");
                    ui.selectable_value(&mut st.tool, ScribbleTool::Shape, "⬟ Draw Shape");
                    ui.selectable_value(&mut st.tool, ScribbleTool::Erase, "🧹 Erase");
                    ui.selectable_value(&mut st.tool, ScribbleTool::EraseShape, "✂ Erase Shape");
                    ui.add_space(6.0);
                    ui.add(egui::Slider::new(&mut st.brush_radius, 0.8..=5.0).text("Brush"));
                    if ui.add(egui::Slider::new(&mut st.height, 1.0..=50.0).text("Height")).changed() {
                        st.dirty_preview = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!st.ops.is_empty(), egui::Button::new("↶ Undo")).clicked() {
                            if let Some(op) = st.ops.pop() {
                                st.redo_ops.push(op);
                                st.dirty_preview = true;
                            }
                        }
                        if ui.add_enabled(!st.redo_ops.is_empty(), egui::Button::new("↷ Redo")).clicked() {
                            if let Some(op) = st.redo_ops.pop() {
                                st.ops.push(op);
                                st.dirty_preview = true;
                            }
                        }
                    });
                    if ui.button("Clear All").clicked() {
                        st.ops.clear();
                        st.redo_ops.clear();
                        st.dirty_preview = true;
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Draw or erase directly on the blue canvas.").size(11.0).color(TEXT_MUTED));
                });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    action = ScribbleAction::Cancel;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Done").strong().color(Color32::WHITE)).fill(ACCENT_BLUE))
                        .clicked()
                    {
                        let (add, sub) = st.split_contours();
                        action = ScribbleAction::Done {
                            target_id: st.target_node_id,
                            contours: add,
                            subtract_contours: sub,
                            height: st.height,
                        };
                    }
                });
            });
        });

    action
}
