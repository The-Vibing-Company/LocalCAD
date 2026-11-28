use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};

use crate::gizmos::tools::ActiveTool;
use crate::model::palette::{ACCENT_BLUE, BORDER_GRAY, HEADER_BG, TEXT_DARK, TEXT_MUTED, TOOLBAR_BG};
use crate::ui::theme::draw_tinkercad_logo;

#[derive(Default)]
pub struct TopBarActions {
    pub open_dashboard: bool,
    pub open_import: bool,
    pub open_export: bool,
    pub open_shortcuts: bool,
    pub open_extrude_sketch: bool,
    pub open_revolve_sketch: bool,
    pub open_scribble: bool,
    pub copy: bool,
    pub paste: bool,
    pub duplicate: bool,
    pub delete: bool,
    pub undo: bool,
    pub redo: bool,
    pub show_all: bool,
    pub group: bool,
    pub ungroup: bool,
    pub toggle_tool: Option<ActiveTool>,
    pub toggle_notes_visibility: bool,
    pub exit_group_edit: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn show_top_bars(
    ui: &mut egui::Ui,
    project_name: &mut String,
    renaming_project: &mut bool,
    has_selection: bool,
    can_group: bool,
    can_ungroup: bool,
    has_clipboard: bool,
    has_hidden: bool,
    can_undo: bool,
    can_redo: bool,
    active_tool: ActiveTool,
    notes_visible: bool,
    editing_group_name: Option<&str>,
) -> TopBarActions {
    let mut act = TopBarActions::default();

    // Row 1: Main Project & File Bar (44px, #FFFFFF)
    egui::Panel::top("top_header")
        .exact_size(44.0)
        .frame(
            Frame::NONE
                .fill(HEADER_BG)
                .inner_margin(Margin::symmetric(12, 6))
                .stroke(Stroke::new(1.0, BORDER_GRAY)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if draw_tinkercad_logo(ui).clicked() {
                    act.open_dashboard = true;
                }
                ui.add_space(8.0);
                ui.label(RichText::new("LocalCAD").strong().size(15.0).color(TEXT_DARK));
                ui.separator();

                if *renaming_project {
                    let resp = ui.add(
                        egui::TextEdit::singleline(project_name)
                            .desired_width(210.0)
                            .font(egui::FontId::proportional(14.0)),
                    );
                    if resp.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        *renaming_project = false;
                        if project_name.trim().is_empty() {
                            *project_name = "Untitled Design".to_string();
                        }
                    }
                    resp.request_focus();
                } else if ui
                    .add(
                        egui::Button::new(RichText::new(project_name.as_str()).size(14.0).color(TEXT_DARK))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                    )
                    .on_hover_text("Click to rename design")
                    .clicked()
                {
                    *renaming_project = true;
                }

                if let Some(gname) = editing_group_name {
                    ui.add_space(12.0);
                    let badge = Frame::NONE
                        .fill(Color32::from_rgb(230, 242, 255))
                        .stroke(Stroke::new(1.0, ACCENT_BLUE))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(8, 3));
                    badge.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("Editing Group: {gname}")).size(12.0).color(ACCENT_BLUE).strong());
                            if ui.small_button("Done (Esc)").clicked() {
                                act.exit_group_edit = true;
                            }
                        });
                    });
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Projects").on_hover_text("Local Projects Dashboard").clicked() {
                        act.open_dashboard = true;
                    }
                    if ui.button("?").on_hover_text("Keyboard Shortcuts & Controls").clicked() {
                        act.open_shortcuts = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Export").strong().color(Color32::WHITE))
                                .fill(ACCENT_BLUE)
                                .corner_radius(CornerRadius::same(4)),
                        )
                        .on_hover_text("Export STL, OBJ, GLB, 3MF, SVG")
                        .clicked()
                    {
                        act.open_export = true;
                    }
                    if ui.button("Import").on_hover_text("Import STL, OBJ, SVG, or .lcad").clicked() {
                        act.open_import = true;
                    }
                });
            });
        });

    // Row 2: Secondary Action Toolbar (40px, #F7F8FA)
    egui::Panel::top("action_toolbar")
        .exact_size(40.0)
        .frame(
            Frame::NONE
                .fill(TOOLBAR_BG)
                .inner_margin(Margin::symmetric(12, 4))
                .stroke(Stroke::new(1.0, BORDER_GRAY)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if tool_btn(ui, "⧉", "Copy (Ctrl+C)", has_selection, false).clicked() {
                    act.copy = true;
                }
                if tool_btn(ui, "📋", "Paste (Ctrl+V)", has_clipboard, false).clicked() {
                    act.paste = true;
                }
                if tool_btn(ui, "⧉+", "Duplicate & Repeat (Ctrl+D)", has_selection, false).clicked() {
                    act.duplicate = true;
                }
                if tool_btn(ui, "🗑", "Delete (Del)", has_selection, false).clicked() {
                    act.delete = true;
                }

                ui.separator();

                if tool_btn(ui, "↶", "Undo (Ctrl+Z)", can_undo, false).clicked() {
                    act.undo = true;
                }
                if tool_btn(ui, "↷", "Redo (Ctrl+Y)", can_redo, false).clicked() {
                    act.redo = true;
                }

                ui.separator();

                if tool_btn(ui, "⬆ Extrude", "Extrude Sketch (Shift+E)", true, false).clicked() {
                    act.open_extrude_sketch = true;
                }
                if tool_btn(ui, "🔄 Revolve", "Revolve Sketch (Shift+R)", true, false).clicked() {
                    act.open_revolve_sketch = true;
                }
                if tool_btn(ui, "〰 Scribble", "Scribble Tool (Shift+S)", true, false).clicked() {
                    act.open_scribble = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let note_vis_label = if notes_visible { "👁 Notes" } else { "🚫 Notes" };
                    if tool_btn(ui, note_vis_label, "Toggle Notes Visibility", true, notes_visible).clicked() {
                        act.toggle_notes_visibility = true;
                    }
                    if tool_btn(ui, "💬 Note", "Place Note (N)", true, active_tool == ActiveTool::Note).clicked() {
                        act.toggle_tool = Some(ActiveTool::Note);
                    }
                    if tool_btn(ui, "📏 Ruler", "Ruler Tool (R)", true, active_tool == ActiveTool::Ruler).clicked() {
                        act.toggle_tool = Some(ActiveTool::Ruler);
                    }
                    if tool_btn(ui, "📐 Workplane", "Workplane Tool (W)", true, active_tool == ActiveTool::Workplane).clicked() {
                        act.toggle_tool = Some(ActiveTool::Workplane);
                    }

                    ui.separator();

                    if tool_btn(ui, "🧲 Cruise", "Cruise on Surfaces (C)", has_selection, active_tool == ActiveTool::Cruise).clicked() {
                        act.toggle_tool = Some(ActiveTool::Cruise);
                    }
                    if tool_btn(ui, "◫ Mirror", "Mirror (M)", has_selection, active_tool == ActiveTool::Mirror).clicked() {
                        act.toggle_tool = Some(ActiveTool::Mirror);
                    }
                    if tool_btn(ui, "▥ Align", "Align (L)", can_group, active_tool == ActiveTool::Align).clicked() {
                        act.toggle_tool = Some(ActiveTool::Align);
                    }
                    if tool_btn(ui, "⊟ Ungroup", "Ungroup (Ctrl+Shift+G)", can_ungroup, false).clicked() {
                        act.ungroup = true;
                    }
                    if tool_btn(ui, "⊞ Group", "Group (Ctrl+G)", can_group, false).clicked() {
                        act.group = true;
                    }
                    if tool_btn(ui, "💡 Show All", "Show All Hidden (Ctrl+Shift+H)", has_hidden, false).clicked() {
                        act.show_all = true;
                    }
                });
            });
        });

    act
}

fn tool_btn(ui: &mut egui::Ui, label: &str, tip: &str, enabled: bool, active: bool) -> egui::Response {
    let text_col = if !enabled {
        TEXT_MUTED
    } else if active {
        Color32::WHITE
    } else {
        TEXT_DARK
    };
    let fill = if active {
        ACCENT_BLUE
    } else {
        Color32::TRANSPARENT
    };
    let btn = egui::Button::new(RichText::new(label).size(12.5).color(text_col))
        .fill(fill)
        .stroke(if active { Stroke::new(1.0, ACCENT_BLUE) } else { Stroke::NONE })
        .corner_radius(CornerRadius::same(4));
    ui.add_enabled(enabled, btn).on_hover_text(tip)
}
