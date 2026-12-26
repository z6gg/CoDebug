#![windows_subsystem = "windows"]

use duobug::{desktop, frame, remote, store, ui::App};
use eframe::egui::ViewportBuilder;

/// We draw little, so the small graphics chip will do, and memory is taken in small pieces.
fn graphics() -> eframe::WgpuConfiguration {
    use eframe::wgpu::{DeviceDescriptor, MemoryHints, PowerPreference};
    let mut c = eframe::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(s) = &mut c.wgpu_setup {
        s.power_preference = PowerPreference::from_env().unwrap_or(PowerPreference::LowPower);
        let base = s.device_descriptor.clone();
        s.device_descriptor =
            std::sync::Arc::new(move |a| DeviceDescriptor { memory_hints: MemoryHints::MemoryUsage, ..base(a) });
        // of the ways to draw on Windows only DirectX lets you see through the window, which the way out needs
        #[cfg(windows)]
        {
            use eframe::wgpu::{Backends, wgt::Dx12SwapchainKind};
            let d = &mut s.instance_descriptor;
            d.backends = Backends::from_env().unwrap_or(Backends::DX12 | Backends::GL);
            d.backend_options.dx12.presentation_system = Dx12SwapchainKind::DxgiFromVisual;
        }
    }
    c
}

/// Whether what we leave empty shows what is behind the window. On X11 it can end up black.
fn clear(cc: &eframe::CreationContext) -> bool {
    let dx = |r: &eframe::egui_wgpu::RenderState| r.adapter.get_info().backend == eframe::wgpu::Backend::Dx12;
    if cfg!(windows) { cc.wgpu_render_state.as_ref().is_some_and(dx) } else { wayland() }
}

fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

fn main() -> eframe::Result {
    if std::env::args().nth(1).is_some_and(|a| a == "--tools") {
        remote::pipe();
        return Ok(());
    }
    let cfg = store::load();
    // not before the setup, so nobody is asked for this before they know what it is
    if cfg!(windows) && cfg.ready && cfg.admin && !desktop::admin() && desktop::raise() {
        return Ok(());
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let view = ViewportBuilder::default()
        .with_title("Duobug")
        // how a Linux desktop finds the icon that belongs to the window
        .with_app_id("duobug")
        .with_decorations(false)
        .with_transparent(cfg!(windows) || wayland())
        .with_inner_size([1220.0, 800.0])
        .with_min_inner_size([900.0, 600.0])
        .with_icon(icon);
    let opts = eframe::NativeOptions { viewport: view, centered: true, wgpu_options: graphics(), ..Default::default() };
    eframe::run_native(
        "Duobug",
        opts,
        Box::new(|cc| {
            frame::polish(cc);
            let mut app = App::new(&cc.egui_ctx, cfg, true);
            app.clear = clear(cc);
            Ok(Box::new(app))
        }),
    )
}
