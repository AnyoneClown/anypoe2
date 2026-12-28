//! The window of the program: where it stands, how it looks and when it is visible.
//!
//! `place` calculates where it belongs, and `drag` lets the player move it with the mouse.

pub(super) mod drag;
mod place;

use super::game::{area, client_rect, find_game, game_is_active};
use super::tray;
use app::Shared;
use drag::dragging;
use marks::Area;
use place::{dpi_at, panel_width, wanted, Place};
use settings::Settings;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Panel width in logical pixels, the same as in Exiled Exchange 2.
pub const PANEL_WIDTH: f32 = 460.0;
/// Moves nothing, resizes nothing and takes no focus.
const IN_PLACE: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;

static PANEL: AtomicIsize = AtomicIsize::new(0);
/// The window procedure of the window library, which ours passes everything on to.
static NEXT_PROC: AtomicIsize = AtomicIsize::new(0);
/// While the settings are open, the panel takes keyboard input and stays where it is.
static EDITING: AtomicBool = AtomicBool::new(false);
/// While this is true, nothing makes the panel visible; see `start_hidden`.
static KEPT_HIDDEN: AtomicBool = AtomicBool::new(false);
/// The program that was active before the settings were opened.
static PREVIOUS: AtomicIsize = AtomicIsize::new(0);
/// The active window the panel was put behind; one more pass follows, see `update_z_order`.
static BEHIND: AtomicIsize = AtomicIsize::new(0);
static LOOK: Mutex<Look> = Mutex::new(Look { scale: 100, opacity: 100, free_position: None });
/// Where the panel belonged when it was put there for the last time, the scale of the monitor there, and
/// where the panel has got to.
static PLACED: Mutex<Option<(Place, u32, Place)>> = Mutex::new(None);

/// What has to be saved when Windows shuts down.
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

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

/// Whatever is done with it may wait for the thread it belongs to.
#[track_caller]
pub(super) fn panel() -> HWND {
    app::must_be_unlocked();
    PANEL.load(SeqCst) as HWND
}

pub(super) fn is_editing() -> bool {
    EDITING.load(SeqCst)
}

/// Remembers the panel window, makes sure that clicks on it do not take the focus from the game, and puts the icon of the
/// program beside the clock. `icon` draws that in any size: its points row by row, each of them red, green, blue and opacity.
///
/// Must be called on the thread the window belongs to, and before it is shown: only then Windows looks whether a window gets
/// a button on the taskbar.
pub fn attach_panel(hwnd: isize, shared: &Arc<Shared>, icon: fn(u32) -> Vec<u8>) {
    PANEL.store(hwnd, SeqCst);
    let _ = SHARED.set(shared.clone());
    unsafe {
        NEXT_PROC.store(SetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC, panel_proc as *const () as isize), SeqCst);
        refresh_style();
    }
    let settings = shared.lock().settings.clone();
    apply_settings(&settings);
    tray::add_icon(hwnd as HWND, icon);
}

/// Leaves the panel hidden at the start. The window library shows it after the first picture, unless it has done that
/// before. So `show` lets it do that now, and nothing comes of it. Whoever shows the panel later finds nothing in the way.
///
/// Must be called on the thread the window belongs to, after `attach_panel`.
pub fn start_hidden(show: impl FnOnce()) {
    KEPT_HIDDEN.store(true, SeqCst);
    show();
    KEPT_HIDDEN.store(false, SeqCst);
    // Another start of the program shows the panel where it is, and until the game is active nobody else moves it.
    take_place();
}

/// The window library rewrites the extended style when it shows the panel, so the flags are put in place while the style is
/// being changed.
unsafe extern "system" fn panel_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE if !is_editing() => return MA_NOACTIVATE as LRESULT,
        WM_STYLECHANGING if wparam as i32 == GWL_EXSTYLE => {
            let style = &mut *(lparam as *mut STYLESTRUCT);
            style.styleNew = extended_style(style.styleNew, is_editing(), look().opacity < 100);
        }
        // The library shows the window, and after that it writes into its style that it is visible.
        WM_WINDOWPOSCHANGING if KEPT_HIDDEN.load(SeqCst) => (*(lparam as *mut WINDOWPOS)).flags &= !SWP_SHOWWINDOW,
        WM_STYLECHANGING if wparam as i32 == GWL_STYLE && KEPT_HIDDEN.load(SeqCst) => {
            let style = &mut *(lparam as *mut STYLESTRUCT);
            style.styleNew = style.styleNew & !WS_VISIBLE | style.styleOld & WS_VISIBLE;
        }
        // Windows shuts down. The panel does not hear of it, and the program ends as soon as this has been answered.
        WM_ENDSESSION if wparam != 0 => save(),
        _ if tray::follow(hwnd, message, wparam, lparam) => return 0,
        _ => {}
    }
    let next = std::mem::transmute::<isize, WNDPROC>(NEXT_PROC.load(SeqCst));
    CallWindowProcW(next, hwnd, message, wparam, lparam)
}

/// There is nobody left who could be told that it did not work.
fn save() {
    if let Some(shared) = SHARED.get() {
        let _ = shared.save_settings();
        let _ = shared.save_list();
    }
}

/// The program works in the background: its window has no button on the taskbar and is not among those of Alt+Tab.
fn extended_style(style: u32, editing: bool, translucent: bool) -> u32 {
    let set = |style: u32, flag: u32, on: bool| if on { style | flag } else { style & !flag };
    let style = set((style & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE, !editing);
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
            give_focus_back();
        }
    }
}

/// To the program that was active before the settings were opened.
unsafe fn give_focus_back() {
    let previous = PREVIOUS.swap(0, SeqCst) as HWND;
    let back = if IsWindow(previous) != 0 { Some(previous) } else { find_game() };
    if let Some(back) = back {
        SetForegroundWindow(back);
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

/// The panel is not minimized: without a button on the taskbar it would leave a small title in the corner of the screen.
pub fn hide() {
    // One that is hidden while it is being moved comes back to where it was before.
    *dragging() = None;
    let hwnd = panel();
    unsafe {
        // Whoever was typing into the panel goes on in the game, or the hotkeys would stay off. If the panel has the focus
        // for another reason, Windows passes it on to the window below.
        if is_editing() && GetForegroundWindow() == hwnd {
            give_focus_back();
        }
        ShowWindow(hwnd, SW_HIDE);
    }
}

pub(super) fn is_visible() -> bool {
    unsafe { IsWindowVisible(panel()) != 0 && IsIconic(panel()) == 0 }
}

pub(super) fn is_at((x, y): (i32, i32)) -> bool {
    let rect = window_rect();
    (rect.left..rect.right).contains(&x) && (rect.top..rect.bottom).contains(&y)
}

/// The part of the screen that is behind the panel.
pub(super) fn covered() -> Option<Area> {
    is_visible().then(|| area(&window_rect()))
}

/// Shows the panel in its place without taking the focus from the game.
pub(super) fn show() {
    let hwnd = panel();
    if hwnd.is_null() {
        return;
    }
    take_place(); // while nobody sees it jump there
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        // It comes back below the windows that have been shown since then, for example the prices.
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, IN_PLACE);
    }
    take_place(); // on a monitor with another scale it may have got that only now
}

fn take_place() {
    if let Some(game) = find_game().and_then(client_rect) {
        stand(&game);
    }
}

/// Shows the panel to somebody who has asked for it outside the game. Without the focus it would soon lie behind the
/// active program.
pub(super) fn bring_up() {
    show();
    unsafe { SetForegroundWindow(panel()) };
}

/// Puts the panel in its place over the game, unless it is there already. It must not jump away from under
/// the mouse, so this waits while the settings or a form are open and while the player is moving it.
pub(super) fn stand(game: &RECT) {
    if is_editing() || dragging().is_some() {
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
            // After Win+D the game is not there either, and then the panel does not stay alone.
            let is_beside_game = is_desktop(front) && find_game().is_some_and(|game| IsIconic(game) == 0);
            SetWindowPos(hwnd, place_after(front, is_topmost(front), is_beside_game), 0, 0, 0, 0, IN_PLACE);
            BEHIND.store(if first { front as isize } else { 0 }, SeqCst);
        }
    }
}

/// After which window the panel comes when it has to be behind this one. Placed after a topmost one, it would stay topmost
/// itself. And the desktop, which gets active with a click beside all windows, is below everything, the game too.
fn place_after(front: HWND, is_topmost: bool, is_desktop: bool) -> HWND {
    if is_topmost || is_desktop {
        HWND_NOTOPMOST
    } else {
        front
    }
}

fn is_desktop(window: HWND) -> bool {
    let mut name = [0; 16];
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    window == unsafe { GetShellWindow() } || is_desktop_class(&String::from_utf16_lossy(&name[..length.max(0) as usize]))
}

/// The icons of the desktop may lie in a window of their own.
fn is_desktop_class(name: &str) -> bool {
    ["Progman", "WorkerW"].contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_is_behind_the_active_program_but_not_behind_the_desktop() {
        let front = 7 as HWND;
        assert_eq!(place_after(front, false, false), front);
        assert_eq!([(true, false), (false, true), (true, true)].map(|(a, b)| place_after(front, a, b)), [HWND_NOTOPMOST; 3]);
        assert_eq!(["Progman", "WorkerW", "POEWindowClass", "CabinetWClass", ""].map(is_desktop_class), [true, true, false, false, false]);
    }

    #[test]
    fn clicks_take_the_focus_only_while_editing() {
        let style = extended_style(WS_EX_TOPMOST, false, true);
        assert_eq!(style, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED);
        assert_eq!(extended_style(style, true, false), WS_EX_TOPMOST | WS_EX_TOOLWINDOW);
    }

    #[test]
    fn there_is_no_button_on_the_taskbar_even_if_the_window_library_wants_one() {
        for editing in [false, true] {
            assert_eq!(extended_style(WS_EX_APPWINDOW, editing, false) & (WS_EX_APPWINDOW | WS_EX_TOOLWINDOW), WS_EX_TOOLWINDOW);
        }
    }
}
