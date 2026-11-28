use std::collections::HashMap;

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, TextureHandle};

use crate::model::palette::{ACCENT_BLUE, BORDER_GRAY, PANEL_BG, TEXT_DARK, TEXT_MUTED};
use crate::model::scene::{CustomShapeAsset, PrimitiveType, ShapeMode};
use crate::renderer::thumbnails::CatalogThumbKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeCategory {
    BasicShapes,
    TextAndNumbers,
    Favorites,
    MyShapes,
}

impl ShapeCategory {
    pub fn label(self) -> &'static str {
        match self {
            ShapeCategory::BasicShapes => "Basic Shapes",
            ShapeCategory::TextAndNumbers => "Text & Numbers",
            ShapeCategory::Favorites => "Favorites",
            ShapeCategory::MyShapes => "My Shapes",
        }
    }
}

#[derive(Clone)]
pub enum DragSpawnPayload {
    Primitive(PrimitiveType, ShapeMode),
    Custom(CustomShapeAsset),
}

pub struct ShapesPanelActions {
    pub click_spawn: Option<DragSpawnPayload>,
    pub drag_started: Option<DragSpawnPayload>,
    pub save_selection_as_shape: bool,
    pub toggle_favorite: Option<(PrimitiveType, ShapeMode)>,
}

#[allow(clippy::too_many_arguments)]
pub fn show_shapes_panel(
    ui: &mut egui::Ui,
    collapsed: &mut bool,
    category: &mut ShapeCategory,
    search: &mut String,
    thumbs: &HashMap<CatalogThumbKey, TextureHandle>,
    favorites: &[(PrimitiveType, ShapeMode)],
    custom_shapes: &[CustomShapeAsset],
    has_selection: bool,
) -> ShapesPanelActions {
    let mut act = ShapesPanelActions {
        click_spawn: None,
        drag_started: None,
        save_selection_as_shape: false,
        toggle_favorite: None,
    };

    if *collapsed {
        egui::Panel::right("shapes_panel_collapsed")
            .exact_size(28.0)
            .resizable(false)
            .frame(Frame::NONE.fill(PANEL_BG).stroke(Stroke::new(1.0, BORDER_GRAY)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(12.0);
                    if ui.button("◀").on_hover_text("Expand Shapes Panel").clicked() {
                        *collapsed = false;
                    }
                });
            });
        return act;
    }

    egui::Panel::right("shapes_panel")
        .exact_size(256.0)
        .resizable(false)
        .frame(
            Frame::NONE
                .fill(PANEL_BG)
                .inner_margin(Margin::same(10))
                .stroke(Stroke::new(1.0, BORDER_GRAY)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("shape_cat_combo")
                    .width(196.0)
                    .selected_text(RichText::new(category.label()).strong().color(TEXT_DARK))
                    .show_ui(ui, |ui| {
                        for cat in [
                            ShapeCategory::BasicShapes,
                            ShapeCategory::TextAndNumbers,
                            ShapeCategory::Favorites,
                            ShapeCategory::MyShapes,
                        ] {
                            ui.selectable_value(category, cat, cat.label());
                        }
                    });
                if ui.small_button("▶").on_hover_text("Collapse Shapes Panel").clicked() {
                    *collapsed = true;
                }
            });

            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(search)
                    .hint_text("Search shapes...")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);

            if *category == ShapeCategory::MyShapes {
                if ui
                    .add_enabled(
                        has_selection,
                        egui::Button::new("＋ Create Shape from Selection")
                            .fill(ACCENT_BLUE)
                            .corner_radius(CornerRadius::same(4)),
                    )
                    .clicked()
                {
                    act.save_selection_as_shape = true;
                }
                ui.add_space(6.0);
            }

            let q = search.trim().to_lowercase();

            egui::ScrollArea::vertical().show(ui, |ui| {
                if *category == ShapeCategory::MyShapes {
                    if custom_shapes.is_empty() {
                        ui.label(
                            RichText::new("Select any shape or group and click 'Create Shape' to save reusable local parts.")
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    } else {
                        for asset in custom_shapes {
                            if !q.is_empty() && !asset.name.to_lowercase().contains(&q) {
                                continue;
                            }
                            let resp = ui.add_sized(
                                [ui.available_width(), 34.0],
                                egui::Button::new(&asset.name).corner_radius(CornerRadius::same(4)),
                            );
                            if resp.clicked() {
                                act.click_spawn = Some(DragSpawnPayload::Custom(asset.clone()));
                            }
                            if resp.drag_started() {
                                act.drag_started = Some(DragSpawnPayload::Custom(asset.clone()));
                            }
                        }
                    }
                    return;
                }

                let items: Vec<(PrimitiveType, ShapeMode, String)> = match category {
                    ShapeCategory::BasicShapes => PrimitiveType::basic_shape_catalog()
                        .iter()
                        .map(|&(k, m, lbl)| (k, m, lbl.to_string()))
                        .collect(),
                    ShapeCategory::TextAndNumbers => {
                        let mut v = vec![(PrimitiveType::Text, ShapeMode::Solid, "Text".to_string())];
                        for ch in ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "!", "?"] {
                            v.push((PrimitiveType::Text, ShapeMode::Solid, format!("Char {ch}")));
                        }
                        v
                    }
                    ShapeCategory::Favorites => favorites
                        .iter()
                        .map(|&(k, m)| (k, m, k.display_name().to_string()))
                        .collect(),
                    ShapeCategory::MyShapes => Vec::new(),
                };

                let filtered: Vec<_> = items
                    .into_iter()
                    .filter(|(_, _, lbl)| q.is_empty() || lbl.to_lowercase().contains(&q))
                    .collect();

                if filtered.is_empty() {
                    ui.label(RichText::new("No shapes found").size(12.0).color(TEXT_MUTED));
                    return;
                }

                let col_w = 72.0;
                for row in filtered.chunks(3) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (kind, mode, label) in row {
                            let is_fav = favorites.contains(&(*kind, *mode));
                            let (tile_rect, resp) = ui.allocate_exact_size(
                                egui::vec2(col_w, 78.0),
                                egui::Sense::click_and_drag(),
                            );
                            let p = ui.painter_at(tile_rect);
                            let hovered = resp.hovered();
                            p.rect_filled(
                                tile_rect,
                                CornerRadius::same(6),
                                if hovered { Color32::from_rgb(238, 246, 255) } else { Color32::from_rgb(248, 249, 251) },
                            );
                            p.rect_stroke(
                                tile_rect,
                                CornerRadius::same(6),
                                Stroke::new(1.0, if hovered { ACCENT_BLUE } else { BORDER_GRAY }),
                                egui::StrokeKind::Inside,
                            );

                            if let Some(tex) = thumbs.get(&CatalogThumbKey { kind: *kind, mode: *mode }) {
                                let img_rect = egui::Rect::from_center_size(
                                    tile_rect.center() - egui::vec2(0.0, 9.0),
                                    egui::vec2(48.0, 48.0),
                                );
                                p.image(
                                    tex.id(),
                                    img_rect,
                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            if is_fav {
                                p.text(
                                    tile_rect.right_top() + egui::vec2(-5.0, 4.0),
                                    egui::Align2::RIGHT_TOP,
                                    "★",
                                    egui::FontId::proportional(10.0),
                                    Color32::from_rgb(241, 196, 15),
                                );
                            }
                            p.text(
                                tile_rect.center_bottom() - egui::vec2(0.0, 8.0),
                                egui::Align2::CENTER_CENTER,
                                label,
                                egui::FontId::proportional(10.5),
                                TEXT_DARK,
                            );

                            let payload = if let Some(ch) = label.strip_prefix("Char ") {
                                DragSpawnPayload::Custom(CustomShapeAsset {
                                    id: uuid::Uuid::new_v4(),
                                    name: ch.to_string(),
                                    node: {
                                        let mut n = crate::model::scene::SceneNode::new_primitive(
                                            PrimitiveType::Text,
                                            ShapeMode::Solid,
                                            glam::Vec3::ZERO,
                                        );
                                        if let crate::model::scene::SceneNode::Primitive(ref mut pr) = n {
                                            pr.params.text = ch.to_string();
                                        }
                                        n
                                    },
                                })
                            } else {
                                DragSpawnPayload::Primitive(*kind, *mode)
                            };

                            if resp.clicked() {
                                act.click_spawn = Some(payload.clone());
                            }
                            if resp.drag_started() {
                                act.drag_started = Some(payload);
                            }
                            if resp.secondary_clicked() {
                                act.toggle_favorite = Some((*kind, *mode));
                            }
                            resp.on_hover_text("Click or drag onto Workplane • Right-click to favorite");
                        }
                    });
                    ui.add_space(6.0);
                }
            });
        });

    act
}
