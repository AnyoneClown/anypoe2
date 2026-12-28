//! The window of the game: finding it, and where its picture and the cursor are on the screen.

use super::wide;
use marks::Area;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering::SeqCst};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetAncestor, GetClientRect, GetCursorPos, GetForegroundWindow, WindowFromPoint, GA_ROOT,
};

const GAME_TITLE: &str = "Path of Exile 2";
/// The class tells the game from, say, an Explorer window with a folder of the same name.
const GAME_CLASS: &str = "POEWindowClass";

/// `WAYSTONE_GAME_TITLE` is only for the example `hotkey_test`, so that it never touches the real game.
pub(super) fn find_game() -> Option<HWND> {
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

pub(super) fn game_is_active() -> bool {
    find_game() == Some(unsafe { GetForegroundWindow() })
}

/// The game picture in screen pixels, without the window frame.
pub(super) fn client_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut origin = POINT { x: 0, y: 0 };
    unsafe {
        if GetClientRect(hwnd, &mut rect) == 0 || ClientToScreen(hwnd, &mut origin) == 0 || rect.bottom == 0 {
            return None;
        }
    }
    Some(RECT { left: origin.x, top: origin.y, right: origin.x + rect.right, bottom: origin.y + rect.bottom })
}

pub(super) fn game_area() -> Option<Area> {
    find_game().and_then(client_rect).as_ref().map(area)
}

/// The same as a place and a size.
pub(super) fn area(rect: &RECT) -> Area {
    Area { left: rect.left, top: rect.top, width: rect.right - rect.left, height: rect.bottom - rect.top }
}

/// Where the mouse is on the screen.
pub(super) fn cursor() -> (i32, i32) {
    let mut point = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

/// The game gets a click at this point, and not a window that stands over it, such as a message of Windows.
pub(super) fn is_game_at((x, y): (i32, i32)) -> bool {
    find_game() == Some(unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only looks at the running game: `cargo test -p win -- --ignored --nocapture real_game`.
    #[test]
    #[ignore = "needs the game to be running"]
    fn real_game_is_found() {
        let game = find_game().expect("the game was not found");
        let r = client_rect(game).expect("the game window is minimized");
        println!("active: {}, window {},{} – {},{}", game_is_active(), r.left, r.top, r.right, r.bottom);
    }
}
