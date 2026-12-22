#![windows_subsystem = "windows"]

use codebug::{remote, store, ui::App};
use eframe::egui::ViewportBuilder;

/// We draw our own title bar, so ask Windows 11 for the round corners and the shadow it gives other windows.
#[cfg(windows)]
fn polish(cc: &eframe::CreationContext) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::*;
    use windows_sys::Win32::UI::Controls::MARGINS;
    let Ok(h) = cc.window_handle() else { return };
    let RawWindowHandle::Win32(h) = h.as_raw() else { return };
    let round = DWMWCP_ROUND;
    let edge = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
    unsafe {
        DwmSetWindowAttribute(h.hwnd.get() as _, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), 4);
        DwmExtendFrameIntoClientArea(h.hwnd.get() as _, &edge);
    }
}

#[cfg(not(windows))]
fn polish(_: &eframe::CreationContext) {}

fn main() -> eframe::Result {
    if std::env::args().nth(1).is_some_and(|a| a == "--tools") {
        remote::pipe();
        return Ok(());
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let view = ViewportBuilder::default()
        .with_title("CoDebug")
        // how a Linux desktop finds the icon that belongs to the window
        .with_app_id("codebug")
        .with_decorations(false)
        .with_inner_size([1220.0, 800.0])
        .with_min_inner_size([900.0, 600.0])
        .with_icon(icon);
    let opts = eframe::NativeOptions { viewport: view, centered: true, ..Default::default() };
    eframe::run_native(
        "CoDebug",
        opts,
        Box::new(|cc| {
            polish(cc);
            Ok(Box::new(App::new(&cc.egui_ctx, store::load(), true)))
        }),
    )
}
