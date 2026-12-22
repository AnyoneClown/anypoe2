//! The window of the program: where it stands, how it looks and when it is visible.

use super::{client_rect, cursor, find_game, game_is_active};
use crate::settings::{Settings, Side};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Panel width in logical pixels, the same as in Exiled Exchange 2.
pub const PANEL_WIDTH: f32 = 460.0;
/// A shorter mouse movement is a click, not a move.
const DRAG_THRESHOLD: i32 = 8;
/// Moves nothing, resizes nothing and takes no focus.
const IN_PLACE: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;

static PANEL: AtomicIsize = AtomicIsize::new(0);
/// The window procedure of the window library, which ours passes everything on to.
static NEXT_PROC: AtomicIsize = AtomicIsize::new(0);
/// While the settings are open, the panel takes keyboard input and stays where it is.
static EDITING: AtomicBool = AtomicBool::new(false);
/// The program that was active before the settings were opened.
static PREVIOUS: AtomicIsize = AtomicIsize::new(0);
/// Where the cursor was when the panel was last shown: this decides on which side it stands.
/// Later the cursor is on the panel itself and says nothing about the side.
static ANCHOR_X: AtomicI32 = AtomicI32::new(i32::MAX);
/// The active window the panel was put behind; one more pass follows, see `update_z_order`.
static BEHIND: AtomicIsize = AtomicIsize::new(0);
static LOOK: Mutex<Look> = Mutex::new(Look { scale: 100, opacity: 100, side: Side::Auto, height: 100, free_position: None });

/// The part of the settings the window itself depends on.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    scale: i32,
    opacity: i32,
    side: Side,
    height: i32,
    free_position: Option<[i32; 2]>,
}

fn look() -> MutexGuard<'static, Look> {
    LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn panel() -> HWND {
    PANEL.load(SeqCst) as HWND
}

pub(super) fn is_editing() -> bool {
    EDITING.load(SeqCst)
}

/// Remembers the panel window and makes sure that clicks on it do not take the focus from the game.
/// Must be called on the thread the window belongs to.
pub fn attach_panel(hwnd: isize, settings: &Settings) {
    PANEL.store(hwnd, SeqCst);
    unsafe {
        NEXT_PROC.store(SetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC, panel_proc as *const () as isize), SeqCst);
        refresh_style();
    }
    apply_settings(settings);
}

/// The window library rewrites the extended style whenever the panel is shown or minimized, so the
/// flags are put in place while the style is being changed.
unsafe extern "system" fn panel_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE if !is_editing() => return MA_NOACTIVATE as LRESULT,
        WM_STYLECHANGING if wparam as i32 == GWL_EXSTYLE => {
            let style = &mut *(lparam as *mut STYLESTRUCT);
            style.styleNew = extended_style(style.styleNew, is_editing(), look().opacity < 100);
        }
        _ => {}
    }
    let next = std::mem::transmute::<isize, WNDPROC>(NEXT_PROC.load(SeqCst));
    CallWindowProcW(next, hwnd, message, wparam, lparam)
}

fn extended_style(style: u32, editing: bool, translucent: bool) -> u32 {
    let set = |style: u32, flag: u32, on: bool| if on { style | flag } else { style & !flag };
    let style = set(style | WS_EX_APPWINDOW, WS_EX_NOACTIVATE, !editing);
    set(style, WS_EX_LAYERED, translucent)
}

unsafe fn refresh_style() {
    let hwnd = panel();
    let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let wanted = extended_style(style, is_editing(), look().opacity < 100);
    if style != wanted {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as isize);
    }
}

/// To type text into the panel, it needs the focus; at any other time it does not take it.
pub fn set_editing(editing: bool) {
    EDITING.store(editing, SeqCst);
    let hwnd = panel();
    if hwnd.is_null() {
        return;
    }
    unsafe {
        refresh_style();
        let front = GetForegroundWindow();
        if editing {
            PREVIOUS.store(if front == hwnd { 0 } else { front as isize }, SeqCst);
            SetForegroundWindow(hwnd);
        } else if front == hwnd {
            let previous = PREVIOUS.swap(0, SeqCst) as HWND;
            let back = if IsWindow(previous) != 0 { Some(previous) } else { find_game() };
            if let Some(back) = back {
                SetForegroundWindow(back);
            }
        }
    }
}

/// Takes over the size, place and opacity from the settings.
pub fn apply_settings(settings: &Settings) {
    let new = Look {
        scale: settings.scale,
        opacity: settings.opacity,
        side: settings.side,
        height: settings.height,
        free_position: settings.free_position,
    };
    let old = std::mem::replace(&mut *look(), new);
    let hwnd = panel();
    if hwnd.is_null() {
        return;
    }
    unsafe {
        refresh_style();
        if new.opacity < 100 {
            SetLayeredWindowAttributes(hwnd, 0, (new.opacity * 255 / 100) as u8, LWA_ALPHA);
        }
    }
    if (Look { opacity: new.opacity, ..old }) != new && is_visible() {
        resize(new);
    }
}

/// Without a game to stand next to, the panel only follows the scale.
fn resize(look: Look) {
    if let Some(game) = find_game().and_then(client_rect) {
        return place(&game, look, SWP_NOACTIVATE | SWP_NOZORDER);
    }
    let hwnd = panel();
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
        let height = rect.bottom - rect.top;
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, panel_width(look), height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn minimize_panel() {
    let hwnd = panel();
    unsafe {
        // With the focus on the panel, Windows has to pass it on, or the hotkeys would stay off.
        let how = if GetForegroundWindow() == hwnd { SW_MINIMIZE } else { SW_SHOWMINNOACTIVE };
        ShowWindow(hwnd, how);
    }
}

pub(super) fn is_visible() -> bool {
    unsafe { IsWindowVisible(panel()) != 0 && IsIconic(panel()) == 0 }
}

pub(super) fn is_minimized() -> bool {
    unsafe { IsIconic(panel()) != 0 }
}

pub(super) fn is_under_cursor() -> bool {
    let (point, mut rect) = (cursor(), RECT { left: 0, top: 0, right: 0, bottom: 0 });
    unsafe { GetWindowRect(panel(), &mut rect) };
    (rect.left..rect.right).contains(&point.x) && (rect.top..rect.bottom).contains(&point.y)
}

/// Shows the panel in its place without taking the focus from the game.
pub(super) fn show() {
    let hwnd = panel();
    if hwnd.is_null() {
        return;
    }
    unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    if is_editing() {
        return; // the panel must not jump away from under the mouse
    }
    ANCHOR_X.store(cursor().x, SeqCst);
    if let Some(game) = find_game().and_then(client_rect) {
        let look = *look();
        place(&game, look, SWP_NOACTIVATE);
    }
}

fn panel_width(look: Look) -> i32 {
    let dpi = unsafe { GetDpiForWindow(panel()) };
    (PANEL_WIDTH * look.scale as f32 / 100.0 * dpi as f32 / 96.0).round() as i32
}

fn place(game: &RECT, look: Look, flags: u32) {
    // On a monitor with another scale the first call changes the DPI of the panel, and the second
    // one sets the size that is right for it.
    for _ in 0..2 {
        let (x, y, w, h) = panel_rect(game, ANCHOR_X.load(SeqCst), panel_width(look), look);
        unsafe { SetWindowPos(panel(), HWND_TOPMOST, x, y, w, h, flags) };
    }
}

/// The side panels of the game are 370 pixels wide at a height of 600 and grow with the height.
/// The panel never gets so low that the listings no longer fit.
fn panel_rect(game: &RECT, cursor_x: i32, width: i32, look: Look) -> (i32, i32, i32, i32) {
    let full = game.bottom - game.top;
    let sidebar = (full as f32 * 370.0 / 600.0).round() as i32;
    let height = (full * look.height / 100).max(width * 7 / 5).min(full);
    let (x, y) = match (look.side, look.free_position) {
        (Side::Free, Some([x, y])) => (x, y),
        (Side::Left, _) => (game.left + sidebar, game.top),
        (Side::Right, _) => (game.right - sidebar - width, game.top),
        _ if cursor_x >= (game.left + game.right) / 2 => (game.right - sidebar - width, game.top),
        _ => (game.left + sidebar, game.top),
    };
    let inside = |value: i32, from: i32, to: i32| value.clamp(from, to.max(from));
    (inside(x, game.left, game.right - width), inside(y, game.top, game.bottom - height), width, height)
}

/// The panel lies over the game but not over other programs. Called twice for every active window:
/// Windows may report it before it has been raised, and then the first pass puts the panel too low.
pub(super) fn update_z_order() {
    unsafe {
        let (hwnd, front) = (panel(), GetForegroundWindow());
        if hwnd.is_null() || front.is_null() || front == hwnd {
            return;
        }
        let is_topmost = |w: HWND| GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
        if game_is_active() {
            BEHIND.store(0, SeqCst);
            // From here the settings return to the game, wherever they were opened.
            PREVIOUS.store(0, SeqCst);
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, IN_PLACE);
            return;
        }
        let first = is_topmost(hwnd);
        if first || BEHIND.load(SeqCst) == front as isize {
            // Placed after a topmost window, the panel would stay topmost itself.
            let after = if is_topmost(front) { HWND_NOTOPMOST } else { front };
            SetWindowPos(hwnd, after, 0, 0, 0, 0, IN_PLACE);
            BEHIND.store(if first { front as isize } else { 0 }, SeqCst);
        }
    }
}

// ---------- moving with the mouse ----------

// The usual way, asking the system to move the window, only works for a window with the focus.

struct Drag {
    /// Where the window and the cursor were at the beginning.
    window: [i32; 2],
    cursor: POINT,
    /// The cursor has gone far enough at least once.
    moved: bool,
}

static DRAG: Mutex<Option<Drag>> = Mutex::new(None);

pub fn begin_drag() {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetWindowRect(panel(), &mut rect) };
    *DRAG.lock().unwrap_or_else(|e| e.into_inner()) = Some(Drag { window: [rect.left, rect.top], cursor: cursor(), moved: false });
}

/// Moves the panel with the cursor.
pub fn drag() {
    if let Some([x, y]) = dragged_to() {
        unsafe { SetWindowPos(panel(), std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }
}

/// Returns the new position, if the panel was really moved.
pub fn end_drag() -> Option<[i32; 2]> {
    let position = dragged_to();
    *DRAG.lock().unwrap_or_else(|e| e.into_inner()) = None;
    position
}

fn dragged_to() -> Option<[i32; 2]> {
    let mut guard = DRAG.lock().unwrap_or_else(|e| e.into_inner());
    let start = guard.as_mut()?;
    let now = cursor();
    let (dx, dy) = (now.x - start.cursor.x, now.y - start.cursor.y);
    start.moved |= dx.abs().max(dy.abs()) >= DRAG_THRESHOLD;
    start.moved.then_some([start.window[0] + dx, start.window[1] + dy])
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look { scale: 100, opacity: 100, side: Side::Auto, height: 100, free_position: None };

    #[test]
    fn panel_stands_next_to_the_inventory_or_stash() {
        let game = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert_eq!(panel_rect(&game, 1500, 460, LOOK), (794, 0, 460, 1080));
        assert_eq!(panel_rect(&game, 300, 460, LOOK), (666, 0, 460, 1080));
        assert_eq!(panel_rect(&game, 300, 460, Look { side: Side::Right, ..LOOK }), (794, 0, 460, 1080));
        assert_eq!(panel_rect(&game, 1500, 460, Look { side: Side::Left, height: 70, ..LOOK }), (666, 0, 460, 756));
        // Never too low for the listings.
        assert_eq!(panel_rect(&game, 1500, 460, Look { height: 50, ..LOOK }), (794, 0, 460, 644));
        // A second monitor and a narrow window: the panel stays within the game.
        let small = RECT { left: -800, top: 100, right: 0, bottom: 700 };
        assert_eq!(panel_rect(&small, -100, 460, LOOK), (-800, 100, 460, 600));
    }

    #[test]
    fn a_panel_moved_by_hand_stays_there_but_within_the_game() {
        let game = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let at = |x, y, height| panel_rect(&game, 0, 460, Look { side: Side::Free, free_position: Some([x, y]), height, ..LOOK });
        assert_eq!(at(100, 50, 60), (100, 50, 460, 648));
        assert_eq!(at(5000, 900, 60), (1460, 432, 460, 648));
        assert_eq!(at(100, 50, 100), (100, 0, 460, 1080));
        // Not moved yet: the usual place.
        assert_eq!(panel_rect(&game, 1500, 460, Look { side: Side::Free, ..LOOK }).0, 794);
    }

    #[test]
    fn clicks_take_the_focus_only_while_editing() {
        let style = extended_style(WS_EX_TOPMOST, false, true);
        assert_eq!(style, WS_EX_TOPMOST | WS_EX_APPWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED);
        assert_eq!(extended_style(style, true, false), WS_EX_TOPMOST | WS_EX_APPWINDOW);
    }
}
