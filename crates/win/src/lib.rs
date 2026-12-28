//! Everything specific to Windows: hotkeys, copying an item, the game window and the panel over it.
//!
//! The screen is looked at in one place only, `experience`. The timers only look after the panel itself.
//!
//! No function here may be called while `Shared` is locked: a window call can wait for another
//! thread, and that thread may be waiting for the lock.

mod bindings;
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
mod tray;

pub use desktop::Windows;
pub use input::run_input;
pub use log::{game_log, wall_clock_ahead};
pub use panel::{attach_panel, start_hidden, PANEL_WIDTH};

use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS};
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
///
/// That program may still be starting and have no window to show, and since it starts in the background, the player would wait
/// for it in vain. So this waits for it. Or it is just closing, and then this one goes on.
pub fn already_running(title: &str) -> bool {
    let name = wide("WaystonePricerInstance");
    for _ in 0..50 {
        unsafe {
            let mutex = CreateMutexW(null(), 0, name.as_ptr());
            let error = GetLastError(); // nothing may happen between these two, not even the end of a temporary value
            let running = if mutex.is_null() { error == ERROR_ACCESS_DENIED } else { error == ERROR_ALREADY_EXISTS };
            if !running {
                return false; // the handle is deliberately kept until the program exits
            }
            if bring_up(title) {
                return true;
            }
            if !mutex.is_null() {
                CloseHandle(mutex); // or the other one would seem to run for ever
            }
        }
        sleep(Duration::from_millis(100));
    }
    error_box(
        "Waystone Pricer is already running, but its panel does not open.\n\nClose it with a right click on its icon beside the clock or in the Task Manager, and start it again.",
    );
    true
}

/// Asks the program that is running already for its panel, and returns whether that can be seen. Nobody else can show it:
/// Windows lets no other program change the windows of one that runs as administrator.
unsafe fn bring_up(title: &str) -> bool {
    // The class name every winit window has.
    let (class, title) = (wide("Window Class"), wide(title));
    let window = FindWindowW(class.as_ptr(), title.as_ptr());
    let mut program = 0;
    if GetWindowThreadProcessId(window, &mut program) == 0 {
        return false;
    }
    // The player has started this program, so only this one may take the focus, and it lets the other one do that.
    AllowSetForegroundWindow(program);
    PostMessageW(window, panel::show_message(), 0, 0) != 0 && IsWindowVisible(window) != 0
}
