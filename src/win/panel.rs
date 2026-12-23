//! The window of the program: where it stands, how it looks and when it is visible.

use super::{area, client_rect, cursor, find_game, game_is_active};
use crate::settings::Settings;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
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
/// The active window the panel was put behind; one more pass follows, see `update_z_order`.
static BEHIND: AtomicIsize = AtomicIsize::new(0);
static LOOK: Mutex<Look> = Mutex::new(Look { scale: 100, opacity: 100, free_position: None });
/// Where the panel belonged when it was put there for the last time, the scale of the monitor there, and
/// where the panel has got to.
static PLACED: Mutex<Option<(Place, u32, Place)>> = Mutex::new(None);

/// The left and the upper edge, the width and the height.
type Place = (i32, i32, i32, i32);

/// The part of the settings the window itself depends on.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    scale: i32,
    opacity: i32,
    free_position: Option<[i32; 2]>,
}

fn look() -> MutexGuard<'static, Look> {
    LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

fn placed() -> MutexGuard<'static, Option<(Place, u32, Place)>> {
    PLACED.lock().unwrap_or_else(|e| e.into_inner())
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
    let new = Look { scale: settings.scale, opacity: settings.opacity, free_position: settings.free_position };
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
    let rect = window_rect();
    let (width, height) = (panel_width(look), rect.bottom - rect.top);
    unsafe { SetWindowPos(panel(), std::ptr::null_mut(), 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

pub fn minimize_panel() {
    // One that is hidden while it is being moved comes back to where it was before.
    *dragging() = None;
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

pub(super) fn is_under_cursor() -> bool {
    let (point, rect) = (cursor(), window_rect());
    (rect.left..rect.right).contains(&point.x) && (rect.top..rect.bottom).contains(&point.y)
}

/// Shows the panel in its place without taking the focus from the game.
pub(super) fn show() {
    let hwnd = panel();
    if hwnd.is_null() {
        return;
    }
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        // It comes back below the windows that have been shown since then, for example the prices.
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, IN_PLACE);
    }
    if let Some(game) = find_game().and_then(client_rect) {
        stand(&game);
    }
}

/// Puts the panel in its place over the game, unless it is there already. It must not jump away from under
/// the mouse, so this waits while the settings are open or the player is moving it. A hidden one has no place.
pub(super) fn stand(game: &RECT) {
    if is_editing() || !is_visible() || dragging().is_some() {
        return;
    }
    let look = *look();
    let (wanted, now) = (wanted(game, look), window_place());
    // If it could not get there the last time, another try would only make it jump, unless the scale is
    // another one there now.
    if now != wanted && *placed() != Some((wanted, dpi_at(wanted), now)) {
        place(game, look, SWP_NOACTIVATE);
    }
}

fn window_rect() -> RECT {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetWindowRect(panel(), &mut rect) };
    rect
}

fn window_place() -> Place {
    let rect = window_rect();
    (rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top)
}

fn panel_width(look: Look) -> i32 {
    let dpi = unsafe { GetDpiForWindow(panel()) };
    (PANEL_WIDTH * look.scale as f32 / 100.0 * dpi as f32 / 96.0).round() as i32
}

/// The scale of the monitor that would have the larger part of the panel in this place.
fn dpi_at((x, y, width, height): Place) -> u32 {
    let rect = RECT { left: x, top: y, right: x + width, bottom: y + height };
    let (mut dpi, mut same) = (0, 0);
    unsafe { GetDpiForMonitor(MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
    dpi
}

/// Where the panel belongs. This depends on the scale of the monitor it is on now.
fn wanted(game: &RECT, look: Look) -> Place {
    panel_rect(game, panel_width(look), look.free_position)
}

fn place(game: &RECT, look: Look, flags: u32) {
    let put = |(x, y, width, height): Place| unsafe { SetWindowPos(panel(), HWND_TOPMOST, x, y, width, height, flags) };
    // On a monitor with another scale the first call changes the DPI of the panel, and the second
    // one sets the size that is right for it.
    put(wanted(game, look));
    put(wanted(game, look));
    // Over a game that lies on both monitors, a panel of that size may belong to the first one again. The
    // window library has moved it there then, and only the height is wrong.
    let ((x, y, width, height), (_, top, _, full)) = (window_place(), wanted(game, look));
    if (y, height) != (top, full) {
        put((x, top, width, full));
    }
    let wanted = wanted(game, look);
    *placed() = Some((wanted, dpi_at(wanted), window_place()));
}

/// The usual place is beside the inventory, which is 370 pixels wide at a height of 600 and grows with
/// the height of the game.
fn usual_x(game: &RECT, width: i32) -> i32 {
    let inventory = (game.bottom - game.top) as f32 * 370.0 / 600.0;
    game.right - (area(game).black_bar() + inventory).round() as i32 - width
}

/// The panel always reaches down to the lower edge of the game, so it gets lower when it is dragged down,
/// but never so low that the listings no longer fit.
fn panel_rect(game: &RECT, width: i32, free_position: Option<[i32; 2]>) -> Place {
    let [x, y] = free_position.unwrap_or([usual_x(game, width), game.top]);
    let inside = |value: i32, from: i32, to: i32| value.clamp(from, to.max(from));
    let y = inside(y, game.top, game.bottom - width * 7 / 5);
    (inside(x, game.left, game.right - width), y, width, game.bottom - y)
}

/// The place to remember for a panel that was dropped here. Next to the upper edge it goes up to it, and
/// next to its usual place back there.
fn settle(game: &RECT, width: i32, [x, y]: [i32; 2]) -> Option<[i32; 2]> {
    let snap = width / 20;
    let (x, y, _, _) = panel_rect(game, width, Some([x, if y < game.top + snap { game.top } else { y }]));
    let is_top = y == game.top;
    let is_usual = is_top && (x - usual_x(game, width).max(game.left)).abs() < snap;
    // It stays at the top when the game is at another height the next time.
    (!is_usual).then_some([x, if is_top { i32::MIN } else { y }])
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

fn dragging() -> MutexGuard<'static, Option<Drag>> {
    DRAG.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn begin_drag() {
    let rect = window_rect();
    *dragging() = Some(Drag { window: [rect.left, rect.top], cursor: cursor(), moved: false });
}

/// Moves the panel with the cursor. Returns `false` when it is not being moved any more, because it has
/// been hidden.
pub fn drag() -> bool {
    if let Some([x, y]) = dragged_to() {
        unsafe { SetWindowPos(panel(), std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }
    dragging().is_some()
}

/// Puts the panel in its new place, if it was really moved, and returns what to remember in the settings.
/// Without the game it just stays there, and later the game finds it at that place.
pub fn end_drag() -> Option<Option<[i32; 2]>> {
    let game = find_game().and_then(client_rect);
    let look = dragged_to().map(|dropped| {
        let mut look = look();
        look.free_position = match &game {
            Some(game) => settle(game, panel_width(*look), dropped),
            None => Some(dropped),
        };
        *look
    });
    *dragging() = None; // from now on it is held in the place that has just been written down
    let look = look?;
    if let Some(game) = game {
        place(&game, look, SWP_NOACTIVATE | SWP_NOZORDER);
    }
    Some(look.free_position)
}

fn dragged_to() -> Option<[i32; 2]> {
    let mut guard = dragging();
    let start = guard.as_mut()?;
    let now = cursor();
    let (dx, dy) = (now.x - start.cursor.x, now.y - start.cursor.y);
    start.moved |= dx.abs().max(dy.abs()) >= DRAG_THRESHOLD;
    start.moved.then_some([start.window[0] + dx, start.window[1] + dy])
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
    /// A narrow window on a second monitor.
    const SMALL: RECT = RECT { left: -800, top: 100, right: 0, bottom: 700 };

    #[test]
    fn the_panel_stands_beside_the_inventory() {
        assert_eq!(panel_rect(&GAME, 460, None), (794, 0, 460, 1080));
        assert_eq!(panel_rect(&RECT { left: 0, top: 0, right: 2560, bottom: 1440 }, 552, None), (1120, 0, 552, 1440));
        // The game ends 832 pixels before the edge of this screen.
        assert_eq!(panel_rect(&RECT { left: 0, top: 0, right: 5120, bottom: 1440 }, 552, None), (2848, 0, 552, 1440));
        // There is no room beside it here, but the panel stays within the game.
        assert_eq!(panel_rect(&SMALL, 460, None), (-800, 100, 460, 600));
    }

    #[test]
    fn a_panel_moved_by_hand_stays_there_but_within_the_game() {
        let at = |x, y| panel_rect(&GAME, 460, Some([x, y]));
        assert_eq!(at(100, 50), (100, 50, 460, 1030));
        // Never too low for the listings.
        assert_eq!(at(5000, 900), (1460, 436, 460, 644));
        assert_eq!(at(100, i32::MIN), (100, 0, 460, 1080), "at the top");
        assert_eq!(panel_rect(&SMALL, 460, Some([-500, 400])), (-500, 100, 460, 600));
    }

    #[test]
    fn a_panel_dropped_near_its_usual_place_goes_back_there() {
        let drop = |x, y| settle(&GAME, 460, [x, y]);
        for (x, y) in [(794, 0), (780, 20), (816, -300), (772, 22)] {
            assert_eq!(drop(x, y), None, "{x} {y}");
        }
        assert_eq!(drop(794, 60), Some([794, 60]));
        assert_eq!(drop(-50, 5000), Some([0, 436]));
        // At the top it stays at the top, also of a game on the monitor above.
        assert_eq!(drop(130, 22), Some([130, i32::MIN]));
        let above = RECT { left: 0, top: -1080, right: 1920, bottom: 0 };
        assert_eq!(panel_rect(&above, 460, drop(130, 22)), (130, -1080, 460, 1080));
        // What is remembered is where the panel really stands.
        for place in [drop(130, 22), drop(-50, 5000), drop(700, 300)] {
            let (x, y, _, _) = panel_rect(&GAME, 460, place);
            assert_eq!(settle(&GAME, 460, [x, y]), place);
        }
        // Without room for the usual place it is at the left edge.
        assert_eq!(settle(&SMALL, 460, [-790, 110]), None);
        assert_eq!(settle(&SMALL, 460, [-500, 110]), Some([-500, i32::MIN]));
    }

    #[test]
    fn clicks_take_the_focus_only_while_editing() {
        let style = extended_style(WS_EX_TOPMOST, false, true);
        assert_eq!(style, WS_EX_TOPMOST | WS_EX_APPWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED);
        assert_eq!(extended_style(style, true, false), WS_EX_TOPMOST | WS_EX_APPWINDOW);
    }
}
