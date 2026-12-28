//! The icon beside the clock. Outside the game it is the way to the program, which has no button on the taskbar.
//!
//! What is done with it arrives at the window of the panel. That is a window of the kind Windows tells about a new taskbar,
//! to which the icon has to be added once more.

use super::{panel, wide};
use app::{Shared, Update};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const NAME: &str = "Waystone Pricer";
/// Something was done with the icon.
const MSG_ICON: u32 = WM_APP + 1;
/// There is something new for its hint.
const MSG_HINT: u32 = WM_APP + 2;
/// The icon was chosen with the keyboard. The bindings do not have it.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// The program has only this one.
const ID: u32 = 1;
/// The lines of the menu.
const SHOW_OR_HIDE: usize = 1;
const CLOSE: usize = 2;
const NEWS: usize = 3;

static ICON: Mutex<Option<Icon>> = Mutex::new(None);

struct Icon {
    /// Draws it in this size.
    draw: fn(u32) -> Vec<u8>,
    /// The picture Windows has now, a `HICON`.
    picture: isize,
    /// The last click that has shown or hidden the panel.
    clicked: Option<Instant>,
    /// What the player should know about a newer version. The panel offers it, but usually nobody sees that.
    news: Option<String>,
}

fn icon() -> MutexGuard<'static, Option<Icon>> {
    ICON.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn add_icon(hwnd: HWND, draw: fn(u32) -> Vec<u8>) {
    *icon() = Some(Icon { draw, picture: 0, clicked: None, news: None });
    unsafe {
        // Otherwise a program that runs as administrator would not hear of a new taskbar.
        ChangeWindowMessageFilterEx(hwnd, new_taskbar(), MSGFLT_ALLOW, null_mut());
        add(hwnd);
    }
}

/// Called again and again. The taskbar may be slow, so only the thread of the panel waits for it.
pub(super) fn follow_update(shared: &Shared) {
    let news = news(&shared.lock().update);
    let is_new = icon().as_mut().is_some_and(|icon| std::mem::replace(&mut icon.news, news.clone()) != news);
    if is_new {
        unsafe { PostMessageW(panel::panel(), MSG_HINT, 0, 0) };
    }
}

/// In the words of the panel.
fn news(update: &Update) -> Option<String> {
    match update {
        Update::Ready(release) | Update::Failed(release, _) => Some(format!("Version {} is out", release.version)),
        // The panel has just been used for it.
        Update::None | Update::Loading(_) | Update::Loaded(..) => None,
    }
}

/// Looks at every message of the panel window. Returns whether it was one of the icon, and nobody else has to see it.
pub(super) unsafe fn follow(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    match message {
        MSG_HINT => {
            Shell_NotifyIconW(NIM_MODIFY, &NOTIFYICONDATAW { uFlags: NIF_TIP | NIF_SHOWTIP, szTip: hint(), ..about(hwnd) });
            return true;
        }
        MSG_ICON => {
            // The place is two signed numbers of 16 bits: to the left of the main monitor and above it they are negative.
            let place = (wparam as i16 as i32, (wparam >> 16) as i16 as i32);
            match lparam as u32 & 0xffff {
                NIN_SELECT | NIN_KEYSELECT => on_click(),
                WM_CONTEXTMENU => open_menu(hwnd, place),
                _ => {}
            }
            return true;
        }
        WM_DESTROY => remove(hwnd),
        _ if message == new_taskbar() => add(hwnd),
        _ => {}
    }
    false
}

/// The message to all windows that there is a new taskbar, because Explorer has started again or the main monitor has got
/// another scale.
fn new_taskbar() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) })
}

/// Without a taskbar this fails, and the icon is added when there is one.
unsafe fn add(hwnd: HWND) {
    let Some(draw) = icon().as_ref().map(|icon| icon.draw) else { return };
    let taskbar = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
    let dpi = if taskbar.is_null() { GetDpiForSystem() } else { GetDpiForWindow(taskbar) };
    let picture = picture(draw, GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16) as u32);
    let mut data = NOTIFYICONDATAW {
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: MSG_ICON,
        hIcon: picture,
        szTip: hint(),
        ..about(hwnd)
    };
    // A taskbar that has only got another scale may still have it.
    if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    Shell_NotifyIconW(NIM_SETVERSION, &data);
    let old = icon().as_mut().map(|icon| std::mem::replace(&mut icon.picture, picture as isize));
    DestroyIcon(old.unwrap_or(picture as isize) as HICON);
}

/// Otherwise it would stay there until the mouse comes over it.
unsafe fn remove(hwnd: HWND) {
    Shell_NotifyIconW(NIM_DELETE, &about(hwnd));
    if let Some(icon) = icon().take() {
        DestroyIcon(icon.picture as HICON);
    }
}

unsafe fn about(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: ID, ..zeroed() }
}

/// What the icon says when the mouse rests on it.
fn hint() -> [u16; 128] {
    let news = icon().as_ref().and_then(|icon| icon.news.clone());
    let text = news.map_or(NAME.into(), |news| format!("{NAME}\n{news}"));
    let mut letters = [0; 128];
    // The last one has to stay 0.
    for (place, letter) in letters[..127].iter_mut().zip(text.encode_utf16()) {
        *place = letter;
    }
    letters
}

unsafe fn picture(draw: fn(u32) -> Vec<u8>, size: u32) -> HICON {
    let mut points = draw(size);
    // Windows wants blue first.
    points.as_chunks_mut::<4>().0.iter_mut().for_each(|point| point.swap(0, 2));
    // The mask cuts nothing out, because every point has its opacity. A line of it ends at a whole number of 16 bits.
    let mask = vec![0u8; (size.div_ceil(16) * 2 * size) as usize];
    CreateIcon(null_mut(), size as i32, size as i32, 1, 32, mask.as_ptr(), points.as_ptr())
}

fn on_click() {
    let now = Instant::now();
    let double_click = Duration::from_millis(unsafe { GetDoubleClickTime() }.into());
    let is_new = icon().as_mut().is_some_and(|icon| {
        let is_new = is_new_click(icon.clicked, now, double_click);
        if is_new {
            icon.clicked = Some(now);
        }
        is_new
    });
    if is_new {
        show_or_hide(!panel::is_in_sight());
    }
}

/// Many click such icons twice, and Windows tells of the Enter key twice. The second time would undo the first.
fn is_new_click(last: Option<Instant>, now: Instant, double_click: Duration) -> bool {
    last.is_none_or(|last| now.duration_since(last) > double_click)
}

fn show_or_hide(show: bool) {
    let Some(shared) = panel::shared() else { return };
    if show {
        panel::bring_up(shared);
    } else {
        panel::put_away(shared);
    }
}

/// The panel offers the newer version below the list. This leads there from every other page, as a press in the game does.
fn show_news() {
    let Some(shared) = panel::shared() else { return };
    {
        let mut state = shared.lock();
        state.close_popup();
        state.details_asked += 1;
    }
    shared.changed();
    panel::bring_up(shared);
}

unsafe fn open_menu(hwnd: HWND, (x, y): (i32, i32)) {
    let is_in_sight = panel::is_in_sight();
    let news = icon().as_ref().and_then(|icon| icon.news.clone());
    let menu = CreatePopupMenu();
    if let Some(news) = news {
        AppendMenuW(menu, MF_STRING, NEWS, wide(&news).as_ptr());
    }
    let show_or_hide_it = if is_in_sight { "Hide the panel" } else { "Show the panel" };
    AppendMenuW(menu, MF_STRING, SHOW_OR_HIDE, wide(show_or_hide_it).as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, CLOSE, wide(&format!("Close {NAME}")).as_ptr());
    let front = GetForegroundWindow();
    // The menu needs an active window, which comes to the front. A covered panel stays behind the other program until the
    // player has chosen to see it, so another window that nobody sees does it then.
    let helper = if panel::is_visible() && !is_in_sight { hidden_window() } else { null_mut() };
    let owner = if helper.is_null() { hwnd } else { helper };
    // Without these two a click elsewhere does not close the menu, as the documentation of `TrackPopupMenu` says.
    SetForegroundWindow(owner);
    let side = if GetSystemMetrics(SM_MENUDROPALIGNMENT) == 0 { TPM_LEFTALIGN } else { TPM_RIGHTALIGN };
    let chosen = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | side, x, y, owner, null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    match chosen as usize {
        NEWS => show_news(),
        SHOW_OR_HIDE => show_or_hide(!is_in_sight),
        // The panel asks first if something would be lost, as it does after a click on its cross. Nobody could read that if
        // the panel were still covered, and only the active window stays in front.
        CLOSE => {
            SetForegroundWindow(hwnd);
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        // A window that nobody sees must not keep the focus.
        _ if !is_in_sight && GetForegroundWindow() == owner => drop(SetForegroundWindow(front)),
        _ => {}
    }
    if !helper.is_null() {
        DestroyWindow(helper);
    }
}

unsafe fn hidden_window() -> HWND {
    let class = wide("STATIC");
    CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), null_mut(), null())
}

#[cfg(test)]
mod tests {
    use super::*;
    use settings::Settings;
    use update::Release;

    #[test]
    fn a_double_click_is_one_click() {
        let (first, double_click) = (Instant::now(), Duration::from_millis(500));
        let after = |ms: u64| is_new_click(Some(first), first + Duration::from_millis(ms), double_click);
        assert!(is_new_click(None, first, double_click));
        assert_eq!([0, 200, 500, 501, 3000].map(after), [false, false, false, true, true]);
    }

    #[test]
    fn the_icon_tells_of_a_newer_version_until_it_is_being_loaded() {
        let release = || Release { version: "0.16.0".into(), page: "https://page".into(), setup: None };
        assert_eq!(news(&Update::Ready(release())).as_deref(), Some("Version 0.16.0 is out"));
        assert_eq!(news(&Update::Failed(release(), "no connection".into())).as_deref(), Some("Version 0.16.0 is out"));
        for update in [Update::None, Update::Loading(release()), Update::Loaded(release(), "setup.exe".into())] {
            assert_eq!(news(&update), None);
        }

        let shared = Shared::new(Settings::default());
        *icon() = Some(Icon { draw: |_| Vec::new(), picture: 0, clicked: None, news: None });
        let told = || String::from_utf16_lossy(&hint()).trim_end_matches('\0').to_string();
        follow_update(&shared);
        assert_eq!(told(), "Waystone Pricer");
        shared.lock().update = Update::Ready(release());
        follow_update(&shared);
        assert_eq!(told(), "Waystone Pricer\nVersion 0.16.0 is out");
        // However long it is, Windows finds its end.
        shared.lock().update = Update::Ready(Release { version: "1".repeat(200), ..release() });
        follow_update(&shared);
        assert_eq!((hint()[126], hint()[127]), (b'1' as u16, 0));
        *icon() = None;
    }

    #[test]
    fn windows_accepts_the_picture_in_every_size() {
        for size in [16, 20, 24, 32, 40] {
            let icon = unsafe { picture(|size| vec![200; (size * size * 4) as usize], size) };
            assert!(!icon.is_null(), "{size}");
            unsafe { DestroyIcon(icon) };
        }
    }
}
