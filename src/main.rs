#![windows_subsystem = "windows"]

use code_debug::{store, ui::App};
use eframe::egui::ViewportBuilder;

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let view = ViewportBuilder::default()
        .with_title("Code Debug")
        .with_inner_size([1180.0, 780.0])
        .with_min_inner_size([940.0, 600.0])
        .with_icon(icon);
    let opts = eframe::NativeOptions { viewport: view, centered: true, ..Default::default() };
    eframe::run_native("Code Debug", opts, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx, store::load(), true)))))
}
