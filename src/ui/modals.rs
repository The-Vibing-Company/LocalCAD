use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Stroke};
use uuid::Uuid;

use crate::io::project::ProjectSummary;
use crate::model::palette::{ACCENT_BLUE, BG_VIEWPORT_U8, BORDER_GRAY, TEXT_DARK, TEXT_MUTED};
use crate::model::scene::{GridSettings, GridUnit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Stl,
    Obj,
    Glb,
    ThreeMf,
    Svg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportScope {
    Everything,
    Selected,
}

pub enum ModalKind {
    None,
    EditGrid,
    Import { svg_height: f32, scale: f32, status: Option<String> },
    Export { scope: ExportScope, status: Option<String> },
    Dashboard { search: String },
    Shortcuts,
}

#[derive(Default)]
pub struct ModalActions {
    pub trigger_import_file: Option<(f32, f32)>,
    pub trigger_export: Option<(ExportFormat, ExportScope)>,
    pub new_project: bool,
    pub open_project: Option<Uuid>,
    pub duplicate_project: Option<Uuid>,
    pub delete_project: Option<Uuid>,
    pub export_lcad: bool,
    pub import_lcad: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn show_active_modal(
    ctx: &egui::Context,
    modal: &mut ModalKind,
    grid: &mut GridSettings,
    has_selection: bool,
    projects: &[ProjectSummary],
    current_project_id: Uuid,
) -> ModalActions {
    let mut act = ModalActions::default();

    match modal {
        ModalKind::None => {}
        ModalKind::EditGrid => {
            let mut open = true;
            egui::Window::new("Grid Properties")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(340.0);
                    ui.horizontal(|ui| {
                        ui.label("Units:");
                        ui.selectable_value(&mut grid.unit, GridUnit::Millimeters, "Millimeters");
                        ui.selectable_value(&mut grid.unit, GridUnit::Inches, "Inches");
                        ui.selectable_value(&mut grid.unit, GridUnit::Bricks, "Bricks");
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Presets:");
                        if ui.small_button("Default").clicked() { grid.width = 200.0; grid.length = 200.0; }
                        if ui.small_button("Ender 3").clicked() { grid.width = 220.0; grid.length = 220.0; }
                        if ui.small_button("Prusa MK4").clicked() { grid.width = 250.0; grid.length = 210.0; }
                        if ui.small_button("Bambu").clicked() { grid.width = 256.0; grid.length = 256.0; }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Width (mm):");
                        ui.add(egui::DragValue::new(&mut grid.width).range(40.0..=800.0).speed(1.0));
                        ui.label("Length (mm):");
                        ui.add(egui::DragValue::new(&mut grid.length).range(40.0..=800.0).speed(1.0));
                    });
                    ui.add_space(6.0);
                    ui.checkbox(&mut grid.show_shadows, "Show ground shadows");
                    ui.horizontal(|ui| {
                        ui.label("Background:");
                        for (lbl, rgb) in [
                            ("Light", BG_VIEWPORT_U8),
                            ("White", [255, 255, 255]),
                            ("Slate", [218, 224, 232]),
                            ("Dark", [42, 47, 56]),
                        ] {
                            if ui.small_button(lbl).clicked() {
                                grid.bg_color = rgb;
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            *modal = ModalKind::None;
                        }
                    });
                });
            if !open {
                *modal = ModalKind::None;
            }
        }
        ModalKind::Import { svg_height, scale, status } => {
            let mut open = true;
            let mut close_now = false;
            egui::Window::new("Import 3D / 2D File")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label("Supported offline formats: STL, OBJ, SVG, or .lcad project.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("Scale %:");
                        let mut pct = *scale * 100.0;
                        if ui.add(egui::DragValue::new(&mut pct).range(1.0..=5000.0)).changed() {
                            *scale = (pct / 100.0).max(0.01);
                        }
                        ui.label("SVG Height (mm):");
                        ui.add(egui::DragValue::new(svg_height).range(0.5..=200.0));
                    });
                    ui.add_space(10.0);
                    if let Some(msg) = status {
                        ui.label(RichText::new(msg.as_str()).color(Color32::from_rgb(200, 60, 50)));
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("Choose a file...").strong().color(Color32::WHITE)).fill(ACCENT_BLUE))
                            .clicked()
                        {
                            act.trigger_import_file = Some((*scale, *svg_height));
                        }
                        if ui.button("Cancel").clicked() {
                            close_now = true;
                        }
                    });
                });
            if !open || close_now {
                *modal = ModalKind::None;
            }
        }
        ModalKind::Export { scope, status } => {
            let mut open = true;
            let mut close_now = false;
            egui::Window::new("Export")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(390.0);
                    ui.label(RichText::new("Include").strong().color(TEXT_DARK));
                    ui.horizontal(|ui| {
                        ui.radio_value(scope, ExportScope::Everything, "Everything in the design");
                        ui.add_enabled(
                            has_selection,
                            egui::RadioButton::new(*scope == ExportScope::Selected, "Selected shapes"),
                        )
                        .clicked()
                        .then(|| *scope = ExportScope::Selected);
                    });
                    ui.separator();
                    ui.label(RichText::new("For 3D Print & Mesh").strong().color(TEXT_DARK));
                    ui.horizontal(|ui| {
                        if export_tile_btn(ui, ".STL", "Watertight Binary STL").clicked() {
                            act.trigger_export = Some((ExportFormat::Stl, *scope));
                        }
                        if export_tile_btn(ui, ".OBJ", "Wavefront OBJ + MTL").clicked() {
                            act.trigger_export = Some((ExportFormat::Obj, *scope));
                        }
                        if export_tile_btn(ui, ".GLB", "Binary glTF 2.0").clicked() {
                            act.trigger_export = Some((ExportFormat::Glb, *scope));
                        }
                        if export_tile_btn(ui, ".3MF", "Multi-color 3MF").clicked() {
                            act.trigger_export = Some((ExportFormat::ThreeMf, *scope));
                        }
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new("For Laser Cutting (Z = 0 slice)").strong().color(TEXT_DARK));
                    if export_tile_btn(ui, ".SVG", "2D Vector Cut Slice").clicked() {
                        act.trigger_export = Some((ExportFormat::Svg, *scope));
                    }
                    if let Some(msg) = status {
                        ui.add_space(6.0);
                        ui.label(RichText::new(msg.as_str()).color(ACCENT_BLUE));
                    }
                    ui.add_space(8.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close_now = true;
                        }
                    });
                });
            if !open || close_now {
                *modal = ModalKind::None;
            }
        }
        ModalKind::Dashboard { search } => {
            let mut open = true;
            let mut close_now = false;
            egui::Window::new("LocalCAD Projects (100% Offline)")
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([720.0, 480.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("+ Create New Design").strong().color(Color32::WHITE)).fill(ACCENT_BLUE))
                            .clicked()
                        {
                            act.new_project = true;
                            close_now = true;
                        }
                        if ui.button("Save .lcad Backup").clicked() {
                            act.export_lcad = true;
                        }
                        if ui.button("Open .lcad File...").clicked() {
                            act.import_lcad = true;
                            close_now = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::TextEdit::singleline(search).hint_text("Search projects...").desired_width(180.0));
                        });
                    });
                    ui.separator();

                    let q = search.trim().to_lowercase();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let filtered: Vec<&ProjectSummary> = projects
                            .iter()
                            .filter(|p| q.is_empty() || p.meta.name.to_lowercase().contains(&q))
                            .collect();
                        if filtered.is_empty() {
                            ui.label(RichText::new("No saved projects yet — your current design auto-saves locally.").color(TEXT_MUTED));
                        }
                        for row in filtered.chunks(3) {
                            ui.horizontal(|ui| {
                                for proj in row {
                                    let is_cur = proj.meta.id == current_project_id;
                                    Frame::NONE
                                        .fill(Color32::from_rgb(248, 250, 252))
                                        .stroke(Stroke::new(if is_cur { 1.8 } else { 1.0 }, if is_cur { ACCENT_BLUE } else { BORDER_GRAY }))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.set_width(205.0);
                                            if let Some(ref tex) = proj.thumb {
                                                let r = Rect::from_min_size(ui.cursor().min, egui::vec2(190.0, 115.0));
                                                ui.allocate_exact_size(egui::vec2(190.0, 115.0), egui::Sense::hover());
                                                ui.painter().image(
                                                    tex.id(),
                                                    r,
                                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                    Color32::WHITE,
                                                );
                                            }
                                            ui.label(RichText::new(&proj.meta.name).strong().color(TEXT_DARK));
                                            ui.horizontal(|ui| {
                                                if ui.small_button("Open").clicked() {
                                                    act.open_project = Some(proj.meta.id);
                                                    close_now = true;
                                                }
                                                if ui.small_button("Dup").clicked() {
                                                    act.duplicate_project = Some(proj.meta.id);
                                                }
                                                if !is_cur && ui.small_button("Del").clicked() {
                                                    act.delete_project = Some(proj.meta.id);
                                                }
                                            });
                                        });
                                }
                            });
                            ui.add_space(8.0);
                        }
                    });
                });
            if !open || close_now {
                *modal = ModalKind::None;
            }
        }
        ModalKind::Shortcuts => {
            let mut open = true;
            let mut close_now = false;
            egui::Window::new("Keyboard Shortcuts & Controls")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(430.0);
                    let rows = [
                        ("Orbit Camera", "Right-Click Drag or Ctrl + Left Drag"),
                        ("Pan Camera", "Middle-Click Drag or Shift + Right Drag"),
                        ("Zoom", "Mouse Wheel or + / -"),
                        ("Fit View / Selection", "F"),
                        ("Select / Multi-Select", "Left-Click / Shift + Left-Click"),
                        ("Box Marquee Select", "Left-Drag on empty background"),
                        ("Clone While Dragging", "Hold Alt + Drag"),
                        ("Nudge X/Y (Z)", "Arrow Keys (Ctrl + Up/Down)"),
                        ("Drop to Workplane", "D"),
                        ("Group / Ungroup", "Ctrl+G / Ctrl+Shift+G"),
                        ("Duplicate & Repeat", "Ctrl+D"),
                        ("Edit Group In-Place", "Double-Click a Group (Esc to exit)"),
                        ("Solid / Hole", "S / H"),
                        ("Align / Mirror / Cruise", "L / M / C"),
                        ("Workplane / Ruler / Note", "W / R / N"),
                        ("Extrude / Revolve / Scribble", "Shift+E / Shift+R / Shift+S"),
                        ("Lock / Hide / Show All", "Ctrl+L / Ctrl+H / Ctrl+Shift+H"),
                        ("Undo / Redo", "Ctrl+Z / Ctrl+Y"),
                    ];
                    egui::Grid::new("shortcuts_grid").striped(true).show(ui, |ui| {
                        for (k, v) in rows {
                            ui.label(RichText::new(k).strong().color(TEXT_DARK));
                            ui.label(RichText::new(v).color(TEXT_MUTED));
                            ui.end_row();
                        }
                    });
                    ui.add_space(8.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close_now = true;
                        }
                    });
                });
            if !open || close_now {
                *modal = ModalKind::None;
            }
        }
    }

    act
}

fn export_tile_btn(ui: &mut egui::Ui, ext: &str, desc: &str) -> egui::Response {
    ui.add_sized(
        [86.0, 52.0],
        egui::Button::new(RichText::new(ext).strong().size(14.0).color(TEXT_DARK))
            .corner_radius(CornerRadius::same(6)),
    )
    .on_hover_text(desc)
}
