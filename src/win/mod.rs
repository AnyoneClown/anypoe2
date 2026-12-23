//! Everything specific to Windows: hotkeys, copying an item, the game window and the panel over it.
//!
//! GGG's rule: one key press by the player is one action in the game. So nothing here walks
//! through the inventory, repeats a press or acts in the game on a timer. The timers only look
//! after the panel itself.
//!
//! No function here may be called while `Shared` is locked: a window call can wait for another
//! thread, and that thread may be waiting for the lock.

mod clipboard;
mod input;
mod layered;
mod marks;
mod panel;
mod tip;

pub use clipboard::{read as read_clipboard, write as write_clipboard};
pub use input::{run_input, settings_changed};
pub use panel::{apply_settings, attach_panel, begin_drag, drag, end_drag, minimize_panel, set_editing, PANEL_WIDTH};

use crate::marks::Area;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering::SeqCst};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const GAME_TITLE: &str = "Path of Exile 2";
/// The class tells the game from, say, an Explorer window with a folder of the same name.
const GAME_CLASS: &str = "POEWindowClass";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// `WAYSTONE_GAME_TITLE` is only for examples/hotkey_test.rs, so that it never touches the real game.
fn find_game() -> Option<HWND> {
    static NAMES: OnceLock<(Vec<u16>, Vec<u16>)> = OnceLock::new();
    /// What was found the last time.
    static FOUND: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    // A search takes a thousand times longer than this, and while the game is played, it is needed many
    // times a second.
    let front = unsafe { GetForegroundWindow() };
    if !front.is_null() && front == FOUND.load(SeqCst) {
        return Some(front);
    }
    let (class, title) =
        NAMES.get_or_init(|| (wide(GAME_CLASS), wide(&std::env::var("WAYSTONE_GAME_TITLE").unwrap_or_else(|_| GAME_TITLE.into()))));
    let hwnd = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
    FOUND.store(hwnd, SeqCst);
    (!hwnd.is_null()).then_some(hwnd)
}

fn game_is_active() -> bool {
    find_game() == Some(unsafe { GetForegroundWindow() })
}

/// The game picture in screen pixels, without the window frame.
fn client_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut origin = POINT { x: 0, y: 0 };
    unsafe {
        if GetClientRect(hwnd, &mut rect) == 0 || ClientToScreen(hwnd, &mut origin) == 0 || rect.bottom == 0 {
            return None;
        }
    }
    Some(RECT { left: origin.x, top: origin.y, right: origin.x + rect.right, bottom: origin.y + rect.bottom })
}

fn game_area() -> Option<Area> {
    find_game().and_then(client_rect).as_ref().map(area)
}

/// The same as a place and a size.
fn area(rect: &RECT) -> Area {
    Area { left: rect.left, top: rect.top, width: rect.right - rect.left, height: rect.bottom - rect.top }
}

fn cursor() -> POINT {
    let mut point = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut point) };
    point
}

/// Returns whether the browser could be started.
pub fn open_url(url: &str) -> bool {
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
        let mutex = CreateMutexW(null(), 0, wide("WaystonePricerInstance").as_ptr());
        let error = GetLastError();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Only looks at the running game: `cargo test --lib -- --ignored --nocapture real_game`.
    #[test]
    #[ignore = "needs the game to be running"]
    fn real_game_is_found() {
        let game = find_game().expect("the game was not found");
        let r = client_rect(game).expect("the game window is minimized");
        println!("active: {}, window {},{} – {},{}", game_is_active(), r.left, r.top, r.right, r.bottom);
    }
}
