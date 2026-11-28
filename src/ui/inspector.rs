use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Stroke};

use crate::model::palette::{ACCENT_BLUE, BORDER_GRAY, PANEL_BG, TEXT_DARK, TEXT_MUTED, TINKERCAD_SWATCHES};
use crate::model::scene::{FontStyle, PrimitiveType, SceneDocument, SceneNode, ShapeMode};
use uuid::Uuid;

#[derive(Default)]
pub struct InspectorActions {
    pub begin_tx: bool,
    pub commit_tx: bool,
    pub open_scribble: Option<Uuid>,
    pub open_sketch: Option<Uuid>,
}

pub fn show_shape_inspector(
    ctx: &egui::Context,
    vp_rect: Rect,
    doc: &mut SceneDocument,
    selected: &[Uuid],
    collapsed: &mut bool,
    color_picker_open: &mut bool,
    custom_color_tab: &mut bool,
    hex_input: &mut String,
) -> InspectorActions {
    let mut actions = InspectorActions::default();
    if selected.is_empty() {
        *color_picker_open = false;
        return actions;
    }

    let pos = Pos2::new(vp_rect.right() - 252.0, vp_rect.top() + 12.0);
    let mut card_rect = Rect::NOTHING;

    egui::Area::new(egui::Id::new("shape_inspector"))
        .fixed_pos(pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let frame = Frame::NONE
                .fill(PANEL_BG)
                .stroke(Stroke::new(1.0, BORDER_GRAY))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10));
            let resp = frame.show(ui, |ui| {
                ui.set_width(220.0);

                // Header row
                let title = if selected.len() > 1 {
                    format!("Shapes ({})", selected.len())
                } else if let Some(SceneNode::Group(_)) = doc.nodes.get(&selected[0]) {
                    "Group".to_string()
                } else {
                    "Shape".to_string()
                };

                let all_locked = selected.iter().all(|id| doc.nodes.get(id).map(|n| n.locked()).unwrap_or(false));
                ui.horizontal(|ui| {
                    let chev = if *collapsed { "▸" } else { "▾" };
                    if ui.add(egui::Button::new(RichText::new(format!("{chev} {title}")).strong().color(TEXT_DARK)).frame(false)).clicked() {
                        *collapsed = !*collapsed;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("👁").on_hover_text("Hide Selected (Ctrl+H)").clicked() {
                            actions.begin_tx = true;
                            for &id in selected {
                                if let Some(n) = doc.nodes.get_mut(&id) {
                                    n.set_hidden(true);
                                }
                            }
                            actions.commit_tx = true;
                        }
                        let lock_txt = if all_locked { "🔒" } else { "🔓" };
                        if ui.small_button(lock_txt).on_hover_text("Lock / Unlock (Ctrl+L)").clicked() {
                            actions.begin_tx = true;
                            let next = !all_locked;
                            for &id in selected {
                                if let Some(n) = doc.nodes.get_mut(&id) {
                                    n.set_locked(next);
                                }
                            }
                            actions.commit_tx = true;
                        }
                    });
                });

                if *collapsed {
                    return;
                }
                ui.separator();

                // Solid / Hole circular buttons
                let first_node = doc.nodes.get(&selected[0]).cloned();
                let current_mode = first_node.as_ref().map(|n| n.mode()).unwrap_or(ShapeMode::Solid);
                let current_col = first_node.as_ref().map(|n| n.color()).unwrap_or([232, 76, 61]);
                let current_transp = first_node.as_ref().map(|n| n.transparent()).unwrap_or(false);

                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    // Solid circle button
                    ui.vertical(|ui| {
                        let solid_c = Color32::from_rgb(current_col[0], current_col[1], current_col[2]);
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        let p = ui.painter_at(r);
                        p.circle_filled(r.center(), 14.0, solid_c);
                        if current_mode == ShapeMode::Solid {
                            p.circle_stroke(r.center(), 16.0, Stroke::new(2.2, ACCENT_BLUE));
                        }
                        if resp.on_hover_text("Solid (S) — Click to pick color").clicked() {
                            if current_mode != ShapeMode::Solid {
                                actions.begin_tx = true;
                                for &id in selected {
                                    if let Some(n) = doc.nodes.get_mut(&id) {
                                        n.set_mode(ShapeMode::Solid);
                                    }
                                }
                                actions.commit_tx = true;
                            } else {
                                *color_picker_open = !*color_picker_open;
                                *hex_input = format!("#{:02X}{:02X}{:02X}", current_col[0], current_col[1], current_col[2]);
                            }
                        }
                        ui.label(RichText::new("Solid").size(11.0).color(TEXT_DARK));
                    });

                    ui.add_space(28.0);

                    // Hole circle button
                    ui.vertical(|ui| {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        let p = ui.painter_at(r);
                        p.circle_filled(r.center(), 14.0, Color32::from_rgb(175, 185, 195));
                        // Diagonal hatch lines inside hole icon
                        for o in [-6.0, 0.0, 6.0] {
                            p.line_segment(
                                [r.center() + egui::vec2(o - 6.0, 6.0), r.center() + egui::vec2(o + 6.0, -6.0)],
                                Stroke::new(1.5, Color32::from_gray(235)),
                            );
                        }
                        if current_mode == ShapeMode::Hole {
                            p.circle_stroke(r.center(), 16.0, Stroke::new(2.2, ACCENT_BLUE));
                        }
                        if resp.on_hover_text("Hole (H)").clicked() {
                            actions.begin_tx = true;
                            for &id in selected {
                                if let Some(n) = doc.nodes.get_mut(&id) {
                                    n.set_mode(ShapeMode::Hole);
                                }
                            }
                            actions.commit_tx = true;
                            *color_picker_open = false;
                        }
                        ui.label(RichText::new("Hole").size(11.0).color(TEXT_DARK));
                    });
                });

                // Single node specific parameters
                if selected.len() == 1 {
                    let sid = selected[0];
                    if let Some(node) = doc.nodes.get_mut(&sid) {
                        match node {
                            SceneNode::Group(g) => {
                                ui.add_space(6.0);
                                let mut multi = g.multicolor;
                                if ui.checkbox(&mut multi, "Multicolor").changed() {
                                    actions.begin_tx = true;
                                    g.multicolor = multi;
                                    actions.commit_tx = true;
                                }
                            }
                            SceneNode::Primitive(p) => {
                                ui.add_space(6.0);
                                let kind = p.primitive_type;
                                match kind {
                                    PrimitiveType::Box => {
                                        slider_f32(ui, "Radius", &mut p.params.radius, 0.0..=10.0, &mut actions);
                                        slider_u32(ui, "Steps", &mut p.params.steps, 1..=16, &mut actions);
                                        slider_f32(ui, "Length", &mut p.params.length, 1.0..=200.0, &mut actions);
                                        slider_f32(ui, "Width", &mut p.params.width, 1.0..=200.0, &mut actions);
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=200.0, &mut actions);
                                    }
                                    PrimitiveType::Cylinder => {
                                        slider_u32(ui, "Sides", &mut p.params.sides, 3..=64, &mut actions);
                                        slider_f32(ui, "Bevel", &mut p.params.bevel, 0.0..=4.0, &mut actions);
                                        slider_u32(ui, "Segments", &mut p.params.bevel_segments, 1..=8, &mut actions);
                                    }
                                    PrimitiveType::Sphere | PrimitiveType::HalfSphere | PrimitiveType::Paraboloid => {
                                        slider_u32(ui, "Steps", &mut p.params.steps, 4..=48, &mut actions);
                                        if kind == PrimitiveType::Paraboloid {
                                            slider_f32(ui, "Height", &mut p.params.height, 2.0..=60.0, &mut actions);
                                        }
                                    }
                                    PrimitiveType::Cone => {
                                        slider_f32(ui, "Top Radius", &mut p.params.top_radius, 0.0..=40.0, &mut actions);
                                        slider_f32(ui, "Base Radius", &mut p.params.base_radius, 0.0..=40.0, &mut actions);
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=100.0, &mut actions);
                                        slider_u32(ui, "Sides", &mut p.params.sides, 3..=64, &mut actions);
                                    }
                                    PrimitiveType::Polygon => {
                                        slider_u32(ui, "Sides", &mut p.params.sides, 3..=12, &mut actions);
                                        slider_f32(ui, "Bevel", &mut p.params.bevel, 0.0..=4.0, &mut actions);
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=100.0, &mut actions);
                                    }
                                    PrimitiveType::Pyramid => {
                                        slider_u32(ui, "Sides", &mut p.params.sides, 3..=12, &mut actions);
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=100.0, &mut actions);
                                    }
                                    PrimitiveType::Torus => {
                                        slider_f32(ui, "Radius", &mut p.params.radius, 2.0..=40.0, &mut actions);
                                        slider_f32(ui, "Tube", &mut p.params.tube, 0.5..=15.0, &mut actions);
                                        slider_u32(ui, "Sides", &mut p.params.sides, 3..=32, &mut actions);
                                        slider_u32(ui, "Steps", &mut p.params.steps, 6..=48, &mut actions);
                                    }
                                    PrimitiveType::Tube => {
                                        slider_f32(ui, "Radius", &mut p.params.radius, 2.0..=50.0, &mut actions);
                                        slider_f32(ui, "Wall", &mut p.params.wall_thickness, 0.5..=20.0, &mut actions);
                                        slider_u32(ui, "Sides", &mut p.params.sides, 3..=64, &mut actions);
                                        slider_f32(ui, "Bevel", &mut p.params.bevel, 0.0..=4.0, &mut actions);
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=100.0, &mut actions);
                                    }
                                    PrimitiveType::Ring => {
                                        slider_f32(ui, "Radius", &mut p.params.radius, 3.0..=40.0, &mut actions);
                                        slider_f32(ui, "Band", &mut p.params.tube, 0.5..=15.0, &mut actions);
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=40.0, &mut actions);
                                    }
                                    PrimitiveType::Star => {
                                        slider_u32(ui, "Points", &mut p.params.points, 3..=24, &mut actions);
                                        slider_f32(ui, "Radius", &mut p.params.radius, 2.0..=40.0, &mut actions);
                                        slider_f32(ui, "Inner", &mut p.params.inner_radius, 0.15..=0.9, &mut actions);
                                    }
                                    PrimitiveType::Text => {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Text").size(12.0).color(TEXT_MUTED));
                                            let r = ui.text_edit_singleline(&mut p.params.text);
                                            if r.gained_focus() { actions.begin_tx = true; }
                                            if r.lost_focus() { actions.commit_tx = true; }
                                        });
                                        egui::ComboBox::from_label("Font")
                                            .selected_text(p.params.font_style.label())
                                            .show_ui(ui, |ui| {
                                                for fs in [FontStyle::Sans, FontStyle::Mono, FontStyle::Serif, FontStyle::Rounded] {
                                                    if ui.selectable_value(&mut p.params.font_style, fs, fs.label()).clicked() {
                                                        actions.begin_tx = true;
                                                        actions.commit_tx = true;
                                                    }
                                                }
                                            });
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=50.0, &mut actions);
                                        slider_f32(ui, "Bevel", &mut p.params.bevel, 0.0..=1.5, &mut actions);
                                        slider_u32(ui, "Segments", &mut p.params.bevel_segments, 1..=5, &mut actions);
                                    }
                                    PrimitiveType::Scribble => {
                                        if ui.button("Edit Scribble...").clicked() {
                                            actions.open_scribble = Some(sid);
                                        }
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=60.0, &mut actions);
                                    }
                                    PrimitiveType::ExtrudeSketch => {
                                        if ui.button("Edit Extrude Sketch...").clicked() {
                                            actions.open_sketch = Some(sid);
                                        }
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=80.0, &mut actions);
                                        slider_f32(ui, "Taper", &mut p.params.scale_top, 0.2..=2.0, &mut actions);
                                        slider_f32(ui, "Twist°", &mut p.params.twist_degrees, -180.0..=180.0, &mut actions);
                                    }
                                    PrimitiveType::RevolveSketch => {
                                        if ui.button("Edit Revolve Sketch...").clicked() {
                                            actions.open_sketch = Some(sid);
                                        }
                                        slider_f32(ui, "Angle°", &mut p.params.revolve_degrees, 15.0..=360.0, &mut actions);
                                        slider_u32(ui, "Sides", &mut p.params.sides, 8..=64, &mut actions);
                                        slider_f32(ui, "Offset", &mut p.params.revolve_offset, 0.0..=20.0, &mut actions);
                                    }
                                    PrimitiveType::Diamond => {
                                        slider_u32(ui, "Sides", &mut p.params.sides, 5..=16, &mut actions);
                                        slider_f32(ui, "Height", &mut p.params.height, 4.0..=50.0, &mut actions);
                                    }
                                    PrimitiveType::Roof | PrimitiveType::RoundRoof | PrimitiveType::Wedge | PrimitiveType::Heart | PrimitiveType::SvgExtrusion => {
                                        slider_f32(ui, "Height", &mut p.params.height, 1.0..=80.0, &mut actions);
                                    }
                                    PrimitiveType::Icosahedron | PrimitiveType::Dice | PrimitiveType::Connector | PrimitiveType::ImportedMesh => {
                                        ui.label(RichText::new("Drag handles to resize").size(11.5).color(TEXT_MUTED));
                                    }
                                }
                            }
                        }
                    }
                }

                // Transparent toggle shortcut
                let mut transp = current_transp;
                if ui.checkbox(&mut transp, "Transparent").changed() {
                    actions.begin_tx = true;
                    for &id in selected {
                        if let Some(n) = doc.nodes.get_mut(&id) {
                            n.set_transparent(transp);
                        }
                    }
                    actions.commit_tx = true;
                }
            });
            card_rect = resp.response.rect;
        });

    // Tinkercad 72-Color Picker Popup
    if *color_picker_open {
        let picker_pos = Pos2::new((card_rect.left() - 246.0).max(vp_rect.left() + 8.0), card_rect.top() + 36.0);
        egui::Area::new(egui::Id::new("tinkercad_color_picker"))
            .fixed_pos(picker_pos)
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(PANEL_BG)
                    .stroke(Stroke::new(1.0, BORDER_GRAY))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(232.0);
                        ui.horizontal(|ui| {
                            if ui.selectable_label(!*custom_color_tab, "Preset").clicked() {
                                *custom_color_tab = false;
                            }
                            if ui.selectable_label(*custom_color_tab, "Custom").clicked() {
                                *custom_color_tab = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("✕").clicked() {
                                    *color_picker_open = false;
                                }
                            });
                        });
                        ui.separator();

                        if !*custom_color_tab {
                            let cur = doc.nodes.get(&selected[0]).map(|n| n.color()).unwrap_or([232, 76, 61]);
                            for row in 0..6 {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.5;
                                    for col in 0..12 {
                                        let rgb = TINKERCAD_SWATCHES[row * 12 + col];
                                        let c32 = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                        let (r, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
                                        let p = ui.painter_at(r);
                                        p.circle_filled(r.center(), 7.5, c32);
                                        if rgb == cur {
                                            p.circle_stroke(r.center(), 8.0, Stroke::new(1.8, ACCENT_BLUE));
                                        }
                                        if resp.clicked() {
                                            actions.begin_tx = true;
                                            for &id in selected {
                                                if let Some(n) = doc.nodes.get_mut(&id) {
                                                    n.set_color(rgb);
                                                    n.set_mode(ShapeMode::Solid);
                                                }
                                            }
                                            actions.commit_tx = true;
                                            *hex_input = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                                        }
                                    }
                                });
                                ui.add_space(2.5);
                            }
                        } else {
                            let mut cur = doc.nodes.get(&selected[0]).map(|n| n.color()).unwrap_or([232, 76, 61]);
                            let mut c32 = Color32::from_rgb(cur[0], cur[1], cur[2]);
                            if ui.color_edit_button_srgba(&mut c32).changed() {
                                cur = [c32.r(), c32.g(), c32.b()];
                                actions.begin_tx = true;
                                for &id in selected {
                                    if let Some(n) = doc.nodes.get_mut(&id) {
                                        n.set_color(cur);
                                        n.set_mode(ShapeMode::Solid);
                                    }
                                }
                                actions.commit_tx = true;
                                *hex_input = format!("#{:02X}{:02X}{:02X}", cur[0], cur[1], cur[2]);
                            }
                            ui.horizontal(|ui| {
                                ui.label("Hex:");
                                if ui.add(egui::TextEdit::singleline(hex_input).desired_width(90.0)).changed() {
                                    if let Some(rgb) = parse_hex_color(hex_input) {
                                        actions.begin_tx = true;
                                        for &id in selected {
                                            if let Some(n) = doc.nodes.get_mut(&id) {
                                                n.set_color(rgb);
                                                n.set_mode(ShapeMode::Solid);
                                            }
                                        }
                                        actions.commit_tx = true;
                                    }
                                }
                            });
                        }
                    });
            });
    }

    actions
}

fn slider_f32(
    ui: &mut egui::Ui,
    label: &str,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    actions: &mut InspectorActions,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.add(egui::Slider::new(val, range).max_decimals(1));
            if r.drag_started() || r.gained_focus() {
                actions.begin_tx = true;
            }
            if r.drag_stopped() || r.lost_focus() {
                actions.commit_tx = true;
            }
        });
    });
}

fn slider_u32(
    ui: &mut egui::Ui,
    label: &str,
    val: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    actions: &mut InspectorActions,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.add(egui::Slider::new(val, range));
            if r.drag_started() || r.gained_focus() {
                actions.begin_tx = true;
            }
            if r.drag_stopped() || r.lost_focus() {
                actions.commit_tx = true;
            }
        });
    });
}

fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}
