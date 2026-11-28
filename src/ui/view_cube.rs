use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2 as EguiVec2};
use glam::{Mat4, Vec3};

use crate::model::palette::{ACCENT_BLUE, ACCENT_BLUE_HOVER, BORDER_GRAY, TEXT_DARK};
use crate::renderer::camera::Camera;

pub struct NavAction {
    pub home: bool,
    pub fit: bool,
    pub zoom_in: bool,
    pub zoom_out: bool,
    pub toggle_ortho: bool,
}

/// Interactive 3D Tinkercad ViewCube + 5-button vertical navigation stack
pub fn show_view_cube_and_nav(
    ctx: &egui::Context,
    vp_rect: Rect,
    camera: &mut Camera,
    dragging_cube: &mut bool,
    last_cube_pos: &mut Pos2,
) -> NavAction {
    let mut nav = NavAction {
        home: false,
        fit: false,
        zoom_in: false,
        zoom_out: false,
        toggle_ortho: false,
    };

    let cube_origin = Pos2::new(vp_rect.left() + 18.0, vp_rect.top() + 18.0);
    let cube_rect = Rect::from_min_size(cube_origin, EguiVec2::splat(90.0));

    egui::Area::new(egui::Id::new("viewcube_area"))
        .fixed_pos(cube_origin)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(EguiVec2::splat(90.0), egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);

            // Project 3D cube using camera's view rotation (ignore translation)
            let eye = (camera.eye() - camera.target).normalize_or_zero();
            let up = if camera.pitch.abs() > 1.54 {
                Vec3::new(-camera.yaw.sin(), camera.yaw.cos(), 0.0)
            } else {
                Vec3::Z
            };
            let view = Mat4::look_at_rh(eye * 3.0, Vec3::ZERO, up);
            let proj = Mat4::perspective_rh(28.0_f32.to_radians(), 1.0, 0.5, 10.0);
            let vp = proj * view;

            let s = 0.62;
            let verts = [
                Vec3::new(-s, -s, -s),
                Vec3::new( s, -s, -s),
                Vec3::new( s,  s, -s),
                Vec3::new(-s,  s, -s),
                Vec3::new(-s, -s,  s),
                Vec3::new( s, -s,  s),
                Vec3::new( s,  s,  s),
                Vec3::new(-s,  s,  s),
            ];

            let faces: [([usize; 4], &str, f32, f32, Vec3); 6] = [
                ([4, 5, 6, 7], "TOP", 0.0, 89.0, Vec3::Z),
                ([3, 2, 1, 0], "BOTTOM", 0.0, -89.0, -Vec3::Z),
                ([0, 1, 5, 4], "FRONT", 0.0, 0.0, -Vec3::Y),
                ([2, 3, 7, 6], "BACK", 180.0, 0.0, Vec3::Y),
                ([1, 2, 6, 5], "RIGHT", 90.0, 0.0, Vec3::X),
                ([3, 0, 4, 7], "LEFT", -90.0, 0.0, -Vec3::X),
            ];

            let mut visible = Vec::new();
            for &(idx, label, yaw_deg, pitch_deg, normal) in &faces {
                if normal.dot(eye) > 0.05 {
                    let mut pts = Vec::with_capacity(4);
                    let mut avg_z = 0.0;
                    for &vi in &idx {
                        let c = vp.project_point3(verts[vi]);
                        avg_z += c.z;
                        pts.push(Pos2::new(
                            rect.center().x + c.x * 42.0,
                            rect.center().y - c.y * 42.0,
                        ));
                    }
                    visible.push((avg_z * 0.25, pts, label, yaw_deg, pitch_deg, normal));
                }
            }
            visible.sort_by(|a, b| b.0.total_cmp(&a.0));

            let pointer = ui.input(|i| i.pointer.hover_pos());
            let mut hovered_face: Option<(f32, f32)> = None;

            for (_z, pts, label, yaw_deg, pitch_deg, normal) in &visible {
                let is_hov = pointer.map(|p| point_in_quad(p, &pts)).unwrap_or(false);
                if is_hov {
                    hovered_face = Some((*yaw_deg, *pitch_deg));
                }
                let shade = (0.78 + 0.22 * normal.z.max(0.0)).clamp(0.75, 1.0);
                let fill = if is_hov {
                    ACCENT_BLUE_HOVER
                } else {
                    Color32::from_rgb(
                        (245.0 * shade) as u8,
                        (247.0 * shade) as u8,
                        (250.0 * shade) as u8,
                    )
                };
                painter.add(egui::Shape::convex_polygon(
                    pts.clone(),
                    fill,
                    Stroke::new(1.1, Color32::from_rgb(160, 170, 185)),
                ));
                let center = Pos2::new(
                    pts.iter().map(|p| p.x).sum::<f32>() * 0.25,
                    pts.iter().map(|p| p.y).sum::<f32>() * 0.25,
                );
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    *label,
                    egui::FontId::proportional(9.5),
                    if is_hov { Color32::WHITE } else { TEXT_DARK },
                );
            }

            if resp.drag_started() {
                if let Some(p) = pointer {
                    *dragging_cube = true;
                    *last_cube_pos = p;
                    camera.tween = None;
                }
            }
            if *dragging_cube && resp.dragged() {
                if let Some(p) = pointer {
                    let d = p - *last_cube_pos;
                    *last_cube_pos = p;
                    camera.yaw -= d.x * 0.014;
                    camera.pitch = (camera.pitch + d.y * 0.014).clamp(-1.54, 1.54);
                }
            }
            if !resp.dragged() {
                *dragging_cube = false;
            }
            if resp.clicked() {
                if let Some((y, p)) = hovered_face {
                    camera.snap_to_angles(y, p);
                }
            }
        });

    // Vertical 5-button navigation stack under ViewCube
    let stack_pos = Pos2::new(cube_rect.left() + 6.0, cube_rect.bottom() + 10.0);
    egui::Area::new(egui::Id::new("nav_stack_area"))
        .fixed_pos(stack_pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                if nav_icon_btn(ui, "🏠", "Home View", false).clicked() {
                    nav.home = true;
                }
                if nav_icon_btn(ui, "⛶", "Fit All / Selection in View (F)", false).clicked() {
                    nav.fit = true;
                }
                if nav_icon_btn(ui, "+", "Zoom In (+)", false).clicked() {
                    nav.zoom_in = true;
                }
                if nav_icon_btn(ui, "−", "Zoom Out (-)", false).clicked() {
                    nav.zoom_out = true;
                }
                let ortho_tip = if camera.is_ortho {
                    "Switch to Perspective View"
                } else {
                    "Switch to Flat (Orthographic) View"
                };
                if nav_icon_btn(ui, "◰", ortho_tip, camera.is_ortho).clicked() {
                    nav.toggle_ortho = true;
                }
            });
        });

    nav
}

fn nav_icon_btn(ui: &mut egui::Ui, icon: &str, tip: &str, active: bool) -> egui::Response {
    let fill = if active { ACCENT_BLUE } else { Color32::from_rgba_unmultiplied(255, 255, 255, 235) };
    let fg = if active { Color32::WHITE } else { TEXT_DARK };
    ui.add_sized(
        [32.0, 32.0],
        egui::Button::new(egui::RichText::new(icon).size(15.0).color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0, BORDER_GRAY))
            .corner_radius(CornerRadius::same(5)),
    )
    .on_hover_text(tip)
}

fn point_in_quad(p: Pos2, q: &[Pos2]) -> bool {
    if q.len() != 4 { return false; }
    let mut pos = 0;
    let mut neg = 0;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross > 0.0 { pos += 1; }
        if cross < 0.0 { neg += 1; }
    }
    pos == 4 || neg == 4
}
