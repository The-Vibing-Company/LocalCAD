#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gizmos;
mod io;
mod kernel;
mod model;
mod renderer;
mod ui;

use app::LocalCadApp;
use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LocalCAD — Offline 3D Design")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "LocalCAD",
        options,
        Box::new(|cc| Ok(Box::new(LocalCadApp::new(cc)))),
    )
}
