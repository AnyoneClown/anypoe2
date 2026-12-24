//! Starts everything: the window, the threads that read the keys and the log of the game, and the one that prices the items.

#![windows_subsystem = "windows"]

mod crash;
mod icon;

use eframe::egui;
use icon::icon;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use settings::{file, Settings};
use std::panic::catch_unwind;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use ui::App;

const TITLE: &str = "Waystone Pricer";
/// What was in the list when the program was closed.
const LIST: &str = "list.json";
/// The setup starts the program with this word when it could not bring the new version.
const UPDATE_FAILED: &str = "--update-failed";

fn main() -> ExitCode {
    if let Ok(path) = file::beside_program(crash::FILE) {
        crash::leave_traces(path);
    }
    // The panel is gone after a mistake in its thread, and somebody has to say why.
    catch_unwind(run).unwrap_or_else(|_| {
        win::error_box(&format!(
            "Waystone Pricer has made a mistake and has to close.\n\n{} next to the program tells where in the code it was. Please send it with your report.",
            crash::FILE
        ));
        ExitCode::FAILURE
    })
}

fn run() -> ExitCode {
    if win::already_running(TITLE) {
        return ExitCode::SUCCESS;
    }
    // The first item or the first frame would wait for it otherwise.
    thread::spawn(item::table::preload);
    let saved_pictures = thread::spawn(pictures::read_saved);
    let saved = Settings::load().and_then(|settings| Ok((settings, file::read(&file::beside_program(LIST)?)?)));
    let ((settings, is_damaged), list) = match saved {
        Ok(saved) => saved,
        // Without them the program would begin with nothing, and soon write that over what is there.
        Err(error) => return fail(&format!("{error}\n\nClose the program that uses this file, and start again.")),
    };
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
            let damaged = [is_damaged.then_some("settings.json"), keep_list(&shared, list).then_some(LIST)];
            let damaged: Vec<&str> = damaged.into_iter().flatten().collect();
            if std::env::args().any(|word| word == UPDATE_FAILED) {
                shared.lock().notify("The update could not be installed");
            }
            if !damaged.is_empty() {
                shared.lock().notify(format!("Damaged and kept as .damaged.json: {}", damaged.join(" and ")));
            }
            let app = App::new(shared.clone(), &cc.egui_ctx, win::Windows);
            let _ = saved_pictures.join(); // the first frame is drawn with them
            let input = shared.clone();
            let keeper = shared.clone();
            let updates = shared.clone();
            let maps = shared.clone();
            start("hotkeys", move || win::run_input(input));
            start("list", move || app::run_keeper(keeper));
            start("updates", move || app::run_updates(updates));
            start("maps", move || app::run_maps(maps, win::game_log, win::wall_clock_ahead));
            start("prices", move || app::run_worker(shared));
            Ok(Box::new(app))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("{error}\n\nUpdating the graphics driver usually helps.")),
    }
}

fn fail(why: &str) -> ExitCode {
    win::error_box(&format!("Waystone Pricer could not start: {why}"));
    ExitCode::FAILURE
}

/// Runs a part of the program for as long as it is open. The name tells in `error.log` which of them has made a mistake.
fn start(name: &str, part: impl FnOnce() + Send + 'static) {
    thread::Builder::new().name(name.into()).spawn(part).expect("Windows gives no more threads");
}

/// Brings back the list of the last time, and writes down this one from now on. Returns whether that one was damaged.
fn keep_list(shared: &app::Shared, list: Option<String>) -> bool {
    let Ok(path) = file::beside_program(LIST) else { return false };
    let is_damaged = list.is_some_and(|text| !shared.lock().restore(&text));
    if is_damaged {
        file::keep_damaged(&path);
    }
    shared.save_list_with(move |text| file::write(&path, text));
    is_damaged
}
