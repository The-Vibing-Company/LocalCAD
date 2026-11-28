use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Stroke};

use crate::model::palette::{BORDER_GRAY, PANEL_BG, TEXT_DARK};
use crate::model::scene::{GridSettings, GridUnit};

pub fn show_grid_bar(
    ctx: &egui::Context,
    vp_rect: Rect,
    grid: &mut GridSettings,
    open_edit_grid: &mut bool,
    ruler_visible: &mut bool,
    use_midpoint: &mut bool,
) {
    let pos = Pos2::new(vp_rect.right() - 285.0, vp_rect.bottom() - 42.0);
    egui::Area::new(egui::Id::new("grid_bar_area"))
        .fixed_pos(pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(PANEL_BG)
                .stroke(Stroke::new(1.0, BORDER_GRAY))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Edit Grid").size(12.0).color(TEXT_DARK)).clicked() {
                            *open_edit_grid = true;
                        }

                        let snap_label = if grid.snap <= 0.0 {
                            "Snap: Off".to_string()
                        } else {
                            format!(
                                "Snap: {} {}",
                                trim_num(grid.unit.from_mm(grid.snap)),
                                grid.unit.suffix()
                            )
                        };

                        egui::ComboBox::from_id_salt("snap_grid_combo")
                            .width(115.0)
                            .selected_text(RichText::new(snap_label).size(12.0).color(TEXT_DARK))
                            .show_ui(ui, |ui| {
                                let presets_mm: &[(f32, &str)] = match grid.unit {
                                    GridUnit::Millimeters => &[
                                        (0.0, "Off"),
                                        (0.1, "0.1 mm"),
                                        (0.25, "0.25 mm"),
                                        (0.5, "0.5 mm"),
                                        (1.0, "1.0 mm"),
                                        (2.0, "2.0 mm"),
                                        (5.0, "5.0 mm"),
                                    ],
                                    GridUnit::Inches => &[
                                        (0.0, "Off"),
                                        (25.4 / 64.0, "1/64 in"),
                                        (25.4 / 32.0, "1/32 in"),
                                        (25.4 / 16.0, "1/16 in"),
                                        (25.4 / 8.0, "1/8 in"),
                                        (25.4 / 4.0, "1/4 in"),
                                    ],
                                    GridUnit::Bricks => &[
                                        (0.0, "Off"),
                                        (4.0, "0.5 brick"),
                                        (8.0, "1 brick"),
                                        (16.0, "2 bricks"),
                                    ],
                                };
                                for &(val_mm, lbl) in presets_mm {
                                    if ui.selectable_label((grid.snap - val_mm).abs() < 1e-3, lbl).clicked() {
                                        grid.snap = val_mm;
                                    }
                                }
                            });

                        if *ruler_visible {
                            let mode_lbl = if *use_midpoint { "Mid" } else { "End" };
                            if ui.small_button(mode_lbl).on_hover_text("Toggle Ruler Midpoint / Endpoint").clicked() {
                                *use_midpoint = !*use_midpoint;
                            }
                            if ui.small_button("×R").on_hover_text("Dismiss Ruler").clicked() {
                                *ruler_visible = false;
                            }
                        }
                    });
                });
        });

    let _ = Color32::WHITE;
}

fn trim_num(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}
