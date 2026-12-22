//! Усе, що стосується Windows: хоткеї, копіювання предмета, вікно гри та панель поверх неї.
//!
//! Правила GGG: одне ручне натискання — одна дія в грі й одне читання буфера.
//! Тому тут немає циклів по інвентарю, таймерів чи автоповтору.

use crate::app::Shared;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const GAME_TITLE: &str = "Path of Exile 2";
/// Клас відрізняє гру від, наприклад, однойменної теки у Провіднику.
const GAME_CLASS: &str = "POEWindowClass";
/// Ширина панелі в логічних пікселях, як у Exiled Exchange 2.
pub const PANEL_WIDTH: f32 = 460.0;

const HOTKEY_ADD: i32 = 1;
const HOTKEY_TOGGLE: i32 = 2;
const MSG_SETTINGS: u32 = WM_APP + 1;
/// Як часто звіряємо, чи активна гра.
const CHECK_MS: u32 = 250;
const CF_UNICODETEXT: u32 = 13;

static PANEL: AtomicIsize = AtomicIsize::new(0);
static INPUT_THREAD: AtomicU32 = AtomicU32::new(0);
/// Поки відкрито налаштування, панель приймає клавіатуру й не перестрибує.
static EDITING: AtomicBool = AtomicBool::new(false);

fn panel() -> HWND {
    PANEL.load(SeqCst) as HWND
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

// ---------- панель ----------

/// Запам'ятовує вікно панелі й робить так, щоб кліки по ній не забирали фокус у гри.
pub fn attach_panel(hwnd: isize) {
    PANEL.store(hwnd, SeqCst);
    set_editing(false);
}

/// Для введення тексту панелі потрібен фокус; в інший час вона його не бере.
pub fn set_editing(editing: bool) {
    EDITING.store(editing, SeqCst);
    let hwnd = panel();
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 | WS_EX_APPWINDOW;
        let style = if editing { style & !WS_EX_NOACTIVATE } else { style | WS_EX_NOACTIVATE };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style as isize);
        if editing {
            SetForegroundWindow(hwnd);
        } else if let Some(game) = find_game() {
            if GetForegroundWindow() == hwnd {
                SetForegroundWindow(game);
            }
        }
    }
}

/// Бібліотека вікон перезаписує стиль, коли панель показують чи згортають, тож відновлюємо його.
unsafe fn keep_panel_passive() {
    let hwnd = panel();
    let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if !hwnd.is_null() && !EDITING.load(SeqCst) && style & WS_EX_NOACTIVATE == 0 {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (style | WS_EX_NOACTIVATE | WS_EX_APPWINDOW) as isize);
    }
}

pub fn minimize_panel() {
    unsafe { ShowWindow(panel(), SW_SHOWMINNOACTIVE) };
}

fn panel_is_visible() -> bool {
    unsafe { IsWindowVisible(panel()) != 0 && IsIconic(panel()) == 0 }
}

/// Показує панель поруч з інвентарем (або сховищем, якщо курсор ліворуч), не забираючи фокус.
fn show_panel() {
    let hwnd = panel();
    if hwnd.is_null() {
        return;
    }
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let Some((game, rect)) = find_game().and_then(|g| Some((g, client_rect(g)?))) else { return };
        let mut cursor = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cursor);
        let width = (PANEL_WIDTH * GetDpiForWindow(game) as f32 / 96.0).round() as i32;
        let (x, y, w, h) = panel_rect(&rect, cursor.x, width);
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
    }
}

/// Бічна панель гри займає 370 пікселів при висоті 600 і масштабується з висотою.
fn panel_rect(game: &RECT, cursor_x: i32, width: i32) -> (i32, i32, i32, i32) {
    let height = game.bottom - game.top;
    let sidebar = (height as f32 * 370.0 / 600.0).round() as i32;
    let on_the_right = cursor_x >= (game.left + game.right) / 2;
    let x = if on_the_right { game.right - sidebar - width } else { game.left + sidebar };
    (x.clamp(game.left, (game.right - width).max(game.left)), game.top, width, height)
}

pub fn open_url(url: &str) {
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

// ---------- вікно гри ----------

/// `WAYSTONE_GAME_TITLE` потрібна лише для examples/hotkey_test.rs, щоб не чіпати справжню гру.
fn find_game() -> Option<HWND> {
    static TITLE: OnceLock<Vec<u16>> = OnceLock::new();
    let title = TITLE.get_or_init(|| wide(&std::env::var("WAYSTONE_GAME_TITLE").unwrap_or_else(|_| GAME_TITLE.into())));
    let hwnd = unsafe { FindWindowW(wide(GAME_CLASS).as_ptr(), title.as_ptr()) };
    (!hwnd.is_null()).then_some(hwnd)
}

fn game_is_active() -> bool {
    find_game() == Some(unsafe { GetForegroundWindow() })
}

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

// ---------- хоткеї ----------

/// `Ctrl+Shift+Q` → (модифікатори, віртуальний код клавіші).
pub fn parse_hotkey(text: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut key = None;
    for part in text.split('+').map(|p| p.trim().to_uppercase()) {
        match part.as_str() {
            "CTRL" => mods |= MOD_CONTROL,
            "SHIFT" => mods |= MOD_SHIFT,
            "ALT" => mods |= MOD_ALT,
            _ if key.is_some() => return None,
            p if p.len() == 1 && p.as_bytes()[0].is_ascii_alphanumeric() => key = Some(p.as_bytes()[0] as u32),
            p => {
                let n: u32 = p.strip_prefix('F')?.parse().ok()?;
                key = Some((1..=24).contains(&n).then(|| VK_F1 as u32 + n - 1)?);
            }
        }
    }
    let key = key?;
    // Літера чи цифра без модифікатора заблокувала б звичайну клавішу в грі.
    let is_function_key = key >= VK_F1 as u32 && key <= VK_F24 as u32;
    // Ctrl+C потрібна самій програмі, щоб копіювати предмет.
    let is_copy = mods == MOD_CONTROL && key == b'C' as u32;
    ((mods & !MOD_SHIFT != 0 || is_function_key) && !is_copy).then_some((mods, key))
}

pub fn settings_changed() {
    unsafe { PostThreadMessageW(INPUT_THREAD.load(SeqCst), MSG_SETTINGS, 0, 0) };
}

/// Цикл повідомлень: ловить хоткеї, поки активна гра. Працює в окремому потоці.
pub fn run_input(shared: Arc<Shared>) {
    unsafe {
        INPUT_THREAD.store(GetCurrentThreadId(), SeqCst);
        SetTimer(null_mut(), 0, CHECK_MS, None);

        let mut registered = false;
        let mut front = null_mut();
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                WM_HOTKEY if msg.wParam == HOTKEY_ADD as usize => add_item(&shared),
                WM_HOTKEY if msg.wParam == HOTKEY_TOGGLE as usize => {
                    if panel_is_visible() { minimize_panel() } else { show_panel() }
                    shared.changed();
                }
                WM_TIMER => {
                    update_hotkeys(&shared, &mut registered, false);
                    keep_panel_passive();
                    if front != GetForegroundWindow() {
                        front = GetForegroundWindow();
                        update_z_order();
                    }
                }
                MSG_SETTINGS => update_hotkeys(&shared, &mut registered, true),
                _ => {
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

/// Поза грою хоткеї знімаються, щоб не заважати іншим програмам.
unsafe fn update_hotkeys(shared: &Shared, registered: &mut bool, force: bool) {
    let wanted = game_is_active();
    if *registered && (force || !wanted) {
        UnregisterHotKey(null_mut(), HOTKEY_ADD);
        UnregisterHotKey(null_mut(), HOTKEY_TOGGLE);
        *registered = false;
    }
    if !wanted || *registered {
        return;
    }
    *registered = true;
    let (add, toggle) = {
        let state = shared.lock();
        (state.settings.hotkey_add.clone(), state.settings.hotkey_toggle.clone())
    };
    for (id, text) in [(HOTKEY_ADD, add), (HOTKEY_TOGGLE, toggle)] {
        let ok = parse_hotkey(&text).is_some_and(|(mods, key)| RegisterHotKey(null_mut(), id, mods | MOD_NOREPEAT, key) != 0);
        if !ok {
            shared.lock().notify(format!("Хоткей {text} зайнятий іншою програмою. Зміни його в налаштуваннях."));
            shared.changed();
        }
    }
}

/// Панель лежить поверх гри, але не поверх інших програм.
unsafe fn update_z_order() {
    let (hwnd, front) = (panel(), GetForegroundWindow());
    if hwnd.is_null() || front.is_null() || front == hwnd || EDITING.load(SeqCst) {
        return;
    }
    const FLAGS: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    if game_is_active() {
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, FLAGS);
    } else if find_game().is_some() {
        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, FLAGS);
        SetWindowPos(hwnd, front, 0, 0, 0, 0, FLAGS);
    }
}

// ---------- копіювання предмета ----------

fn add_item(shared: &Shared) {
    let before = unsafe { GetClipboardSequenceNumber() };
    unsafe { press_copy() };

    // Чекаємо лише на лічильник змін буфера; сам буфер читаємо один раз.
    let deadline = Instant::now() + Duration::from_millis(500);
    while unsafe { GetClipboardSequenceNumber() } == before && Instant::now() < deadline {
        sleep(Duration::from_millis(10));
    }
    let copied = unsafe { GetClipboardSequenceNumber() } != before;

    let added = copied && read_clipboard().is_some_and(|text| shared.lock().add(&text));
    if !added {
        shared.lock().notify(if copied { "Це не waystone" } else { "Наведи курсор на waystone і натисни ще раз" });
    }
    show_panel();
    shared.changed();
}

pub fn read_clipboard() -> Option<String> {
    unsafe {
        // Гра ще може тримати буфер відкритим.
        if !(0..10).any(|_| OpenClipboard(null_mut()) != 0 || { sleep(Duration::from_millis(10)); false }) {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let mut text = None;
        if !handle.is_null() {
            let data = GlobalLock(handle) as *const u16;
            if !data.is_null() {
                let units = std::slice::from_raw_parts(data, GlobalSize(handle) / 2);
                let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
                text = Some(String::from_utf16_lossy(&units[..end]));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        text
    }
}

/// Одне Ctrl+C. Зайві модифікатори хоткея відпускаємо, щоб гра побачила саме Ctrl+C.
unsafe fn press_copy() {
    let held = |vk: VIRTUAL_KEY| GetAsyncKeyState(vk as i32) < 0;
    let ctrl_held = held(VK_CONTROL);
    let mut down: Vec<INPUT> = [VK_SHIFT, VK_MENU].into_iter().filter(|vk| held(*vk)).map(|vk| key(vk, true)).collect();
    if !ctrl_held {
        down.push(key(VK_CONTROL, false));
    }
    down.push(key(b'C' as u16, false));
    send(&down);

    sleep(Duration::from_millis(15));
    let mut up = vec![key(b'C' as u16, true)];
    if !ctrl_held {
        up.push(key(VK_CONTROL, true));
    }
    send(&up);
}

unsafe fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

unsafe fn send(inputs: &[INPUT]) {
    SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys() {
        assert_eq!(parse_hotkey("Ctrl+Q"), Some((MOD_CONTROL, b'Q' as u32)));
        assert_eq!(parse_hotkey(" ctrl + shift + q "), Some((MOD_CONTROL | MOD_SHIFT, b'Q' as u32)));
        assert_eq!(parse_hotkey("F5"), Some((0, VK_F5 as u32)));
        for bad in ["", "Q", "Shift+Q", "Ctrl", "Ctrl+C", "Ctrl+Q+W", "Ctrl+F25", "Ctrl+Й"] {
            assert_eq!(parse_hotkey(bad), None, "{bad}");
        }
    }

    /// Лише дивиться на запущену гру: `cargo test --lib -- --ignored --nocapture real_game`.
    #[test]
    #[ignore = "потрібна запущена гра"]
    fn real_game_is_found() {
        let game = find_game().expect("гру не знайдено");
        let r = client_rect(game).expect("вікно гри згорнуте");
        println!("активна: {}, вікно {},{} – {},{}", game_is_active(), r.left, r.top, r.right, r.bottom);
        println!("панель праворуч: {:?}", panel_rect(&r, r.right - 1, 460));
    }

    #[test]
    fn panel_stands_next_to_the_inventory_or_stash() {
        let game = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert_eq!(panel_rect(&game, 1500, 460), (794, 0, 460, 1080));
        assert_eq!(panel_rect(&game, 300, 460), (666, 0, 460, 1080));
        // Другий монітор і вузьке вікно: панель не виходить за межі гри.
        let small = RECT { left: -800, top: 100, right: 0, bottom: 700 };
        assert_eq!(panel_rect(&small, -100, 460), (-800, 100, 460, 600));
    }
}
