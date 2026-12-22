#![windows_subsystem = "windows"]

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use waystone_pricer::{app, item, settings::Settings, ui::App, win};

const TITLE: &str = "Waystone Pricer";

fn main() -> ExitCode {
    if win::already_running(TITLE) {
        return ExitCode::SUCCESS;
    }
    // The first item or the first frame would wait for it otherwise.
    thread::spawn(item::table::preload);
    let settings = Settings::load();
    let scale = settings.scale as f32 / 100.0;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_icon(Arc::new(icon()))
            .with_inner_size([win::PANEL_WIDTH * scale, 820.0])
            .with_decorations(false)
            // The panel appears for a moment even if it starts minimized; it must not take the focus.
            .with_active(!settings.start_minimized)
            // Without these, a borderless window still snaps to the edges of the screen.
            .with_resizable(false)
            .with_maximize_button(false),
        ..Default::default()
    };
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            if let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|h| h.as_raw()) {
                win::attach_panel(handle.hwnd.get(), &settings);
            }
            if settings.start_minimized {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            let shared = app::Shared::new(settings);
            let app = App::new(shared.clone(), &cc.egui_ctx);
            let input = shared.clone();
            thread::spawn(move || win::run_input(input));
            thread::spawn(move || app::run_worker(shared));
            Ok(Box::new(app))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            win::error_box(&format!("Waystone Pricer could not start: {error}\n\nUpdating the graphics driver usually helps."));
            ExitCode::FAILURE
        }
    }
}

/// The icon for the taskbar: the waystone from the title bar, computed point by point.
fn icon() -> egui::IconData {
    const SIZE: i32 = 64;
    // How far a point is inside a hexagon or a diamond around the centre; negative means outside.
    let hexagon = |x: f32, y: f32| 26.0 - (x.abs() * 0.87 + y.abs() * 0.5).max(y.abs() * 0.9).max(x.abs() * 1.2);
    let diamond = |x: f32, y: f32| 12.0 - (x.abs() * 1.35 + y.abs() * 0.8);
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (x, y) = (x as f32 - 31.5, y as f32 - 31.5);
            let (outer, inner) = (hexagon(x, y), diamond(x, y));
            let gold = inner.clamp(0.0, 1.0).max((5.0 - outer).clamp(0.0, 1.0));
            let mix = |dark: f32, light: f32| (dark + (light - dark) * gold) as u8;
            rgba.extend([mix(43.0, 220.0), mix(33.0, 171.0), mix(22.0, 78.0), (outer.clamp(0.0, 1.0) * 255.0) as u8]);
        }
    }
    egui::IconData { rgba, width: SIZE as u32, height: SIZE as u32 }
}
