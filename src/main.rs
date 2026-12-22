#![windows_subsystem = "windows"]

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::thread;
use waystone_pricer::{app, settings::Settings, ui::App, win};

fn main() -> eframe::Result {
    let shared = app::Shared::new(Settings::load());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Waystone Pricer")
            .with_inner_size([win::PANEL_WIDTH, 820.0])
            .with_min_inner_size([win::PANEL_WIDTH, 520.0])
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "Waystone Pricer",
        options,
        Box::new(move |cc| {
            if let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|h| h.as_raw()) {
                win::attach_panel(handle.hwnd.get());
            }
            let app = App::new(shared.clone(), &cc.egui_ctx);
            let input = shared.clone();
            thread::spawn(move || win::run_input(input));
            thread::spawn(move || app::run_worker(shared));
            Ok(Box::new(app))
        }),
    )
}
