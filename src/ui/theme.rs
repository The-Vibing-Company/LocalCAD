use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

use crate::model::palette::{ACCENT_BLUE, BORDER_GRAY, PANEL_BG, TEXT_DARK};

pub fn apply_tinkercad_theme(ctx: &egui::Context) {
    let mut vis = Visuals::light();
    vis.window_fill = PANEL_BG;
    vis.panel_fill = PANEL_BG;
    vis.faint_bg_color = Color32::from_rgb(245, 247, 250);
    vis.extreme_bg_color = Color32::WHITE;
    vis.window_stroke = Stroke::new(1.0, BORDER_GRAY);
    vis.window_corner_radius = CornerRadius::same(6);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_DARK);
    vis.widgets.inactive.bg_fill = Color32::from_rgb(244, 246, 249);
    vis.widgets.inactive.weak_bg_fill = Color32::from_rgb(244, 246, 249);
    vis.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_GRAY);
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_DARK);
    vis.widgets.inactive.corner_radius = CornerRadius::same(4);

    vis.widgets.hovered.bg_fill = Color32::from_rgb(232, 240, 252);
    vis.widgets.hovered.weak_bg_fill = Color32::from_rgb(232, 240, 252);
    vis.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_BLUE);
    vis.widgets.hovered.fg_stroke = Stroke::new(1.2, TEXT_DARK);
    vis.widgets.hovered.corner_radius = CornerRadius::same(4);

    vis.widgets.active.bg_fill = Color32::from_rgb(214, 232, 255);
    vis.widgets.active.bg_stroke = Stroke::new(1.2, ACCENT_BLUE);
    vis.widgets.active.fg_stroke = Stroke::new(1.2, TEXT_DARK);
    vis.widgets.active.corner_radius = CornerRadius::same(4);

    vis.selection.bg_fill = ACCENT_BLUE;
    vis.selection.stroke = Stroke::new(1.0, ACCENT_BLUE);
    ctx.set_visuals(vis);
}

/// Draws Tinkercad's 9-tile colorful logo badge
pub fn draw_tinkercad_logo(ui: &mut egui::Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    let colors = [
        Color32::from_rgb(232, 76, 61),
        Color32::from_rgb(242, 140, 40),
        Color32::from_rgb(241, 196, 15),
        Color32::from_rgb(46, 204, 113),
        Color32::from_rgb(26, 188, 156),
        Color32::from_rgb(46, 134, 222),
        Color32::from_rgb(59, 91, 219),
        Color32::from_rgb(142, 68, 173),
        Color32::from_rgb(232, 67, 147),
    ];
    let letters = ["L", "O", "C", "A", "L", "C", "A", "D", "3"];
    let cell = 9.0;
    let gap = 1.2;
    for r in 0..3 {
        for c in 0..3 {
            let idx = r * 3 + c;
            let x = rect.left() + c as f32 * (cell + gap);
            let y = rect.top() + r as f32 * (cell + gap);
            let cr = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(cell, cell));
            painter.rect_filled(cr, CornerRadius::same(2), colors[idx]);
            painter.text(
                cr.center(),
                egui::Align2::CENTER_CENTER,
                letters[idx],
                egui::FontId::proportional(7.5),
                Color32::WHITE,
            );
        }
    }
    resp.on_hover_text("LocalCAD Projects Dashboard")
}
