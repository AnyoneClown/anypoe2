//! Everything specific to Windows: hotkeys, copying an item, the game window and the panel over it.
//!
//! GGG's rule: one key press by the player is one action in the game. So nothing here walks
//! through the inventory, repeats a press or acts in the game on a timer. The timers only look
//! after the panel itself.
//!
//! The screen is looked at in one place only, `experience`, and only once for a press of the player.
//!
//! No function here may be called while `Shared` is locked: a window call can wait for another
//! thread, and that thread may be waiting for the lock.

mod clipboard;
mod clock;
mod desktop;
mod experience;
mod game;
mod input;
mod layered;
mod letters;
mod log;
mod ocr;
mod panel;
mod prices;
mod tip;

pub use desktop::Windows;
pub use input::run_input;
pub use log::{game_log, wall_clock_ahead};
pub use panel::{attach_panel, PANEL_WIDTH};

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Returns whether the browser could be started.
fn open_url(url: &str) -> bool {
    let started = unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL) };
    started as isize > 32
}

/// The program has no console, so this is the only way to tell why it did not start.
pub fn error_box(text: &str) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Waystone Pricer").as_ptr(), MB_ICONERROR | MB_SETFOREGROUND) };
}

/// Two copies would take the hotkeys from each other and exceed the trade limit together. If the
/// program is already running, its window is brought up instead.
pub fn already_running(title: &str) -> bool {
    unsafe {
        // The handle is deliberately kept until the program exits.
        let name = wide("WaystonePricerInstance");
        let mutex = CreateMutexW(null(), 0, name.as_ptr());
        let error = GetLastError(); // nothing may happen between these two, not even the end of a temporary value
        let running = if mutex.is_null() { error == ERROR_ACCESS_DENIED } else { error == ERROR_ALREADY_EXISTS };
        if running {
            // The class name every winit window has.
            let window = FindWindowW(wide("Window Class").as_ptr(), wide(title).as_ptr());
            if !window.is_null() {
                ShowWindow(window, SW_SHOWNOACTIVATE);
                SetForegroundWindow(window);
            }
        }
        running
    }
}
