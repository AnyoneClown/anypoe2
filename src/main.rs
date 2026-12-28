//! Starts everything: the window, the threads that read the keys and the log of the game, and the one that prices the items.

#![windows_subsystem = "windows"]

// Flags from elsewhere, such as RUSTFLAGS, replace those of .cargo/config.toml, and nobody who has Visual C++ would notice.
#[cfg(all(target_env = "msvc", not(target_feature = "crt-static"), not(debug_assertions)))]
compile_error!("This program would need VCRUNTIME140.dll, which a fresh Windows does not have: add -C target-feature=+crt-static");

mod crash;
mod icon;

use app::Trouble;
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
/// What was exchanged in the last days, so that it does not have to be loaded at every start.
const HISTORY: &str = "history.json";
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
    let ((settings, damaged), list) = match saved {
        Ok(saved) => saved,
        // Without them the program would begin with nothing, and soon write that over what is there.
        Err(error) => return fail(&format!("{error}\n\nClose the program that uses this file, and start again.")),
    };
    let scale = settings.scale as f32 / 100.0;
    let shared = app::Shared::new(settings);
    shared.save_with(Settings::save);
    if let Some(damaged) = damaged {
        shared.tell_damaged(Trouble::SettingsDamaged, "The settings were damaged. All of them are back to the defaults", &damaged);
    }
    keep_list(&shared, list);
    if std::env::args().any(|word| word == UPDATE_FAILED) {
        let text = concat!("The update could not be installed. This is still version ", env!("CARGO_PKG_VERSION"));
        shared.lock().troubles.insert(Trouble::UpdateFailed, text.into());
    }
    let opens_panel = shared.lock().opens_panel();
    let closed = shared.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_icon(Arc::new(icon()))
            .with_inner_size([win::PANEL_WIDTH * scale, 820.0])
            .with_decorations(false)
            // Even a panel that stays hidden would take the focus from the active program otherwise.
            .with_active(opens_panel)
            // Without these, a borderless window still snaps to the edges of the screen.
            .with_resizable(false)
            .with_maximize_button(false)
            // The window library asks for a button on the taskbar otherwise, whatever kind of window it is.
            .with_taskbar(false)
            // Nobody would find a minimized window without such a button, so Win+Down leaves it as it is.
            .with_minimize_button(false),
        ..Default::default()
    };
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            if let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|h| h.as_raw()) {
                win::attach_panel(handle.hwnd.get(), &shared, icon::rgba);
            }
            if let Some(window) = cc.winit_window().filter(|_| !opens_panel) {
                win::start_hidden(|| window.set_visible(true));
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
            start("prices", move || {
                keep_history(&shared);
                app::run_worker(shared)
            });
            Ok(Box::new(app))
        }),
    );
    // The panel is gone, and this is the last chance to tell it.
    if let Some(why) = closed.unsaved.get() {
        win::error_box(why);
    }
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

/// Brings back the list of the last time, and writes down this one from now on.
fn keep_list(shared: &app::Shared, list: Option<String>) {
    let Ok(path) = file::beside_program(LIST) else { return };
    if let Some(text) = list {
        shared.restore_list(&text, || file::keep_damaged(&path));
    }
    shared.save_list_with(move |text| file::write(&path, text));
}

/// The same for the history of the exchange. Nothing is lost with it, so nobody is told when it cannot be read.
fn keep_history(shared: &app::Shared) {
    let Ok(path) = file::beside_program(HISTORY) else { return };
    if let Ok(Some(text)) = file::read(&path) {
        shared.restore_history(&text);
    }
    shared.save_history_with(move |text| file::write(&path, text));
}
