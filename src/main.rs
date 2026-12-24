//! Starts everything: the window, the thread that reads the keys, and the one that prices the items.

#![windows_subsystem = "windows"]

mod icon;

use eframe::egui;
use icon::icon;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use settings::{file, Settings};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use ui::App;

const TITLE: &str = "Waystone Pricer";
/// What was in the list when the program was closed.
const LIST: &str = "list.json";

fn main() -> ExitCode {
    if win::already_running(TITLE) {
        return ExitCode::SUCCESS;
    }
    // The first item or the first frame would wait for it otherwise.
    thread::spawn(item::table::preload);
    let saved_pictures = thread::spawn(pictures::read_saved);
    let settings = Settings::load();
    let scale = settings.scale as f32 / 100.0;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_icon(Arc::new(icon()))
            .with_inner_size([win::PANEL_WIDTH * scale, 820.0])
            .with_decorations(false)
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
            let shared = app::Shared::new(settings);
            shared.save_with(Settings::save);
            keep_list(&shared);
            let app = App::new(shared.clone(), &cc.egui_ctx, win::Windows);
            let _ = saved_pictures.join(); // the first frame is drawn with them
            let input = shared.clone();
            let keeper = shared.clone();
            let updates = shared.clone();
            thread::spawn(move || win::run_input(input));
            thread::spawn(move || app::run_keeper(keeper));
            thread::spawn(move || app::run_updates(updates));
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

/// Brings back the list of the last time, and writes down this one from now on.
fn keep_list(shared: &app::Shared) {
    let Ok(path) = file::beside_program(LIST) else { return };
    if let Some(text) = file::read(&path) {
        if !shared.lock().restore(&text) {
            file::keep_damaged(&path);
        }
    }
    shared.save_list_with(move |text| file::write(&path, text));
}
