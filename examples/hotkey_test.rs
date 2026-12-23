//! Checks the running program without the game. Opens a window titled like the game, which answers
//! Ctrl+C by putting the text of a waystone or a tablet on the clipboard, then presses the hotkeys and
//! looks at the panel and at the prices over the inventory and the stash:
//! `cargo run --example hotkey_test -- item.txt picture.png`
//!
//! The program must be started with `WAYSTONE_GAME_TITLE="Waystone Pricer Test"`, and anew for every run:
//! a press on an item it knows already opens the details. If its hotkeys are not the usual ones, name
//! them: `add=Alt+Shift+W toggle=Ctrl+D`.
//!
//! `--no-keys` only checks that the program has noticed the window, without touching the keyboard
//! or the clipboard. Keys are sent only while the test window itself is active.

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use waystone_pricer::hotkey::{Hotkey, ALT, CTRL, SHIFT};
use waystone_pricer::item;
use waystone_pricer::marks::{Area, Cell, Container, Layout, Tab};
use waystone_pricer::settings::StashTab;
use waystone_pricer::win::{read_clipboard, write_clipboard};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CF_UNICODETEXT: u32 = 13;
/// Differs from the real title, so that the test never touches the game.
const TITLE: &str = "Waystone Pricer Test";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Keys that are down now. Released even if a check panics, or the whole system would think that
/// Ctrl is still held.
#[derive(Default)]
struct Held(Vec<u16>);

impl Held {
    unsafe fn press(&mut self, vk: u16) {
        send_key(vk, 0);
        self.0.push(vk);
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        for vk in self.0.drain(..).rev() {
            unsafe { send_key(vk, KEYEVENTF_KEYUP) };
        }
    }
}

unsafe fn send_key(vk: u16, flags: u32) {
    let mut input: INPUT = zeroed();
    input.r#type = INPUT_KEYBOARD;
    input.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    SendInput(1, &input, size_of::<INPUT>() as i32);
}

/// Puts the cursor back where the user left it.
struct Cursor(POINT);

impl Drop for Cursor {
    fn drop(&mut self) {
        unsafe { SetCursorPos(self.0.x, self.0.y) };
    }
}

/// Puts the text the user had on the clipboard back, even if a check panics.
struct Clipboard(Option<String>);

impl Drop for Clipboard {
    fn drop(&mut self) {
        if let Some(text) = &self.0 {
            write_clipboard(text);
        }
    }
}

struct Game {
    hwnd: HWND,
    item: String,
    copies: u32,
    /// Ctrl+C that arrived together with other modifiers.
    dirty_copies: u32,
}

impl Game {
    /// Answers the messages of the window for this long.
    unsafe fn run(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && msg.wParam == b'C' as usize && GetKeyState(VK_CONTROL as i32) < 0 {
                    let clean = GetKeyState(VK_SHIFT as i32) >= 0 && GetKeyState(VK_MENU as i32) >= 0;
                    self.dirty_copies += !clean as u32;
                    self.copies += 1;
                    write_clipboard(&self.item);
                }
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    unsafe fn is_active(&self) -> bool {
        GetForegroundWindow() == self.hwnd
    }

    unsafe fn tap(&mut self, vk: u16) {
        self.press(Hotkey { modifiers: 0, key: vk as u32 });
    }

    /// Clicks only if the click is going to reach the test window.
    unsafe fn click(&mut self, at: POINT) -> bool {
        self.mouse(at, &[(MOUSEEVENTF_LEFTDOWN, 0), (MOUSEEVENTF_LEFTUP, 0)])
    }

    unsafe fn wheel(&mut self, at: POINT) -> bool {
        self.mouse(at, &[(MOUSEEVENTF_WHEEL, WHEEL_DELTA)])
    }

    unsafe fn mouse(&mut self, at: POINT, events: &[(MOUSE_EVENT_FLAGS, u32)]) -> bool {
        SetCursorPos(at.x, at.y);
        self.run(60);
        let mut cursor = at;
        GetCursorPos(&mut cursor);
        if !self.is_active() || WindowFromPoint(cursor) != self.hwnd {
            return false;
        }
        // From here to the end, or a button would stay pressed.
        for (flags, data) in events {
            let mut input: INPUT = zeroed();
            input.r#type = INPUT_MOUSE;
            (input.Anonymous.mi.dwFlags, input.Anonymous.mi.mouseData) = (*flags, *data);
            SendInput(1, &input, size_of::<INPUT>() as i32);
            self.run(60);
        }
        true
    }

    /// Presses the keys one after another and releases them in the opposite order, like a person.
    unsafe fn press(&mut self, hotkey: Hotkey) {
        let modifiers = [(CTRL, VK_CONTROL), (ALT, VK_LMENU), (SHIFT, VK_LSHIFT)];
        let mut keys: Vec<u16> = modifiers.iter().filter(|(flag, _)| hotkey.modifiers & flag != 0).map(|(_, vk)| *vk).collect();
        keys.push(hotkey.key as u16);
        let mut held = Held::default();
        for vk in keys {
            assert!(self.is_active(), "the test window lost the focus, so no more keys are sent");
            held.press(vk);
            self.run(30);
        }
        self.run(90);
        while let Some(vk) = held.0.pop() {
            send_key(vk, KEYEVENTF_KEYUP);
            self.run(30);
        }
        self.run(90);
    }
}

unsafe fn save_png(rect: &RECT, path: &str) {
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let bitmap = CreateCompatibleBitmap(screen, w, h);
    SelectObject(dc, bitmap);
    BitBlt(dc, 0, 0, w, h, screen, rect.left, rect.top, SRCCOPY);
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        ..zeroed()
    };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    GetDIBits(dc, bitmap, 0, h as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
    DeleteDC(dc);
    DeleteObject(bitmap);
    ReleaseDC(null_mut(), screen);
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
}

struct Checks {
    failed: bool,
}

impl Checks {
    fn check(&mut self, name: &str, ok: bool) {
        println!("{} {name}", if ok { "OK  " } else { "FAIL" });
        self.failed |= !ok;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let item = std::fs::read_to_string(args.first().expect("the file with the item is missing")).unwrap();
    let image = args.get(1).expect("the file for the picture is missing");
    let no_keys = args.iter().any(|a| a == "--no-keys");
    let hotkey = |name: &str, usual: &str| {
        let text = args.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('=')).unwrap_or(usual);
        Hotkey::parse(text).unwrap()
    };
    let (add, toggle) = (hotkey("add", "Ctrl+Q"), hotkey("toggle", "Ctrl+Shift+Q"));
    let mut checks = Checks { failed: false };
    unsafe {
        let title = wide(TITLE);
        let panel = FindWindowW(null(), wide("Waystone Pricer").as_ptr());
        assert!(!panel.is_null(), "start waystone-pricer first");
        // The text can be put back afterwards, but pictures and files cannot.
        let text_or_empty = no_keys || CountClipboardFormats() == 0 || IsClipboardFormatAvailable(CF_UNICODETEXT) != 0;
        assert!(text_or_empty, "there is something other than text on the clipboard, so the test does not start");
        let mut before = POINT { x: 0, y: 0 };
        GetCursorPos(&mut before);
        let _cursor = Cursor(before);
        let _saved = Clipboard(if no_keys { None } else { read_clipboard(Duration::from_secs(1)) });

        let class_name = wide("POEWindowClass");
        let mut class: WNDCLASSW = zeroed();
        class.lpfnWndProc = Some(DefWindowProcW);
        class.lpszClassName = class_name.as_ptr();
        // Without a background of its own, the picture would show whatever is behind the window.
        class.hbrBackground = GetStockObject(BLACK_BRUSH);
        RegisterClassW(&class);
        let (x, y, w, h) = (100, 40, 1200, 800);
        let style = WS_POPUP | WS_VISIBLE;
        let hwnd = CreateWindowExW(0, class_name.as_ptr(), title.as_ptr(), style, x, y, w, h, null_mut(), null_mut(), null_mut(), null());
        assert!(!hwnd.is_null(), "the test window could not be created");
        let mut game = Game { hwnd, item, copies: 0, dirty_copies: 0 };
        ShowWindow(hwnd, SW_MINIMIZE);
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
        game.run(700);

        let style = || GetWindowLongPtrW(panel, GWL_EXSTYLE) as u32;
        let is_taken = |hotkey: Hotkey| {
            let free = RegisterHotKey(null_mut(), 1, hotkey.modifiers | MOD_NOREPEAT, hotkey.key) != 0;
            if free {
                UnregisterHotKey(null_mut(), 1);
            }
            !free
        };
        let mut rect: RECT = zeroed();
        checks.check("the test window is active", game.is_active());
        checks.check("the hotkeys are on", is_taken(add) && is_taken(toggle));
        checks.check("clicks on the panel do not take the focus", style() & WS_EX_NOACTIVATE != 0);
        checks.check("the panel is above the game", style() & WS_EX_TOPMOST != 0);
        if !no_keys && game.is_active() {
            // Not over the inventory, where a price would appear.
            SetCursorPos(x + w - 20, y + 20);
            for press in 1..=3 {
                game.press(add);
                game.run(250);
                checks.check(&format!("press {press} is exactly one Ctrl+C"), game.copies == press);
                if press == 1 {
                    let answer = FindWindowW(null(), wide("Waystone Pricer answer").as_ptr());
                    GetWindowRect(answer, &mut rect);
                    let beside = rect.right <= x + w && rect.right > x + w - 40 && rect.top > y + 20 && rect.top < y + 60;
                    checks.check("the answer is beside the cursor", !answer.is_null() && IsWindowVisible(answer) != 0 && beside);
                }
            }
            checks.check("the other modifiers were released first", game.dirty_copies == 0);
            checks.check("the game kept the focus", game.is_active());
            checks.check("the panel is still above the game", style() & WS_EX_TOPMOST != 0 && style() & WS_EX_NOACTIVATE != 0);
            GetWindowRect(panel, &mut rect);
            println!("     panel {},{} – {},{} in the window {x},{y} – {},{}", rect.left, rect.top, rect.right, rect.bottom, x + w, y + h);
            checks.check("the panel is inside the game", rect.top >= y && rect.bottom <= y + h && rect.left >= x && rect.right <= x + w);
            let prices = |stash: bool| {
                let name = if stash { "Waystone Pricer stash prices" } else { "Waystone Pricer prices" };
                FindWindowW(null(), wide(name).as_ptr())
            };
            let is_shown = |stash| !prices(stash).is_null() && IsWindowVisible(prices(stash)) != 0;
            checks.check("an item outside the inventory gets no price over it", !is_shown(false) && !is_shown(true));

            // The same item lies in the third cell of the second line.
            let item = item::parse(&game.item).expect("the file has no item");
            let tab = match item.tablet() {
                _ if item.note.is_some() => Tab::SHOP,
                Some(_) => Tab::new(StashTab::Normal, false),
                None => Tab::new(StashTab::Waystones, false),
            };
            let layout = Layout::of(Area { left: x, top: y, width: w, height: h }, tab);
            let find = |container, cell: Cell| {
                let grid = layout.grid(container).unwrap();
                let (whole, cell) = (grid.whole(), grid.place(cell));
                (whole, POINT { x: whole.left + cell.left + cell.width / 2, y: whole.top + cell.top + cell.height / 2 })
            };
            let (whole, middle) = find(Container::Inventory, (2, 1));
            SetCursorPos(middle.x, middle.y);
            game.press(add);
            game.run(300);
            let shown = || is_shown(false);
            let prices = prices(false);
            checks.check("in the inventory the price is over the item", shown());
            GetWindowRect(prices, &mut rect);
            let place = Area { left: rect.left, top: rect.top, width: rect.right - rect.left, height: rect.bottom - rect.top };
            checks.check("exactly over the inventory", place == whole);
            checks.check("above the game, under the panel", {
                let below = |mut window: HWND, other: HWND| {
                    while !window.is_null() && window != other {
                        window = GetWindow(window, GW_HWNDNEXT);
                    }
                    !window.is_null()
                };
                below(panel, prices) && below(prices, hwnd)
            });
            checks.check("clicks go through it", WindowFromPoint(middle) == hwnd);
            game.run(4000);
            save_png(&RECT { left: x, top: y, right: x + w, bottom: y + h }, image);
            for (key, name, visible) in
                [(b'I' as u16, "I hides it", false), (b'I' as u16, "and shows it again", true), (VK_ESCAPE, "Escape hides it", false)]
            {
                game.tap(key);
                game.run(150);
                checks.check(name, shown() == visible);
            }
            game.press(add);
            game.run(300);
            checks.check("the next press shows it", shown());
            game.press(toggle);
            game.run(300);
            checks.check("the second hotkey hides the panel and the price", IsIconic(panel) != 0 && !shown());
            game.press(add);
            game.run(300);
            checks.check("the next press shows only the price", IsIconic(panel) != 0 && shown());
            game.press(toggle);
            game.run(300);
            checks.check("the second hotkey shows the panel again", IsIconic(panel) == 0 && shown() && game.is_active());
            checks.check("a click reaches the game", game.click(middle));
            game.run(150);
            checks.check("the price of a clicked item stays for a while", shown() && game.is_active());
            game.tap(VK_ESCAPE);
            game.tap(b'I' as u16);
            game.run(150);
            checks.check("and is gone when the inventory is opened again", !shown());
            checks.check("without copying anything", game.copies == 6);

            // Now it lies in the usual tab of the stash.
            let (whole, middle) = find(Container::Stash, (3, 2));
            let add_it = |game: &mut Game| {
                SetCursorPos(middle.x, middle.y);
                game.press(add);
                game.run(300);
            };
            add_it(&mut game);
            checks.check("in the stash the price is over the item too", is_shown(true));
            let window = FindWindowW(null(), wide("Waystone Pricer stash prices").as_ptr());
            GetWindowRect(window, &mut rect);
            let place = Area { left: rect.left, top: rect.top, width: rect.right - rect.left, height: rect.bottom - rect.top };
            checks.check("exactly over the stash", place == whole);
            checks.check("clicks go through it", WindowFromPoint(middle) == hwnd);
            save_png(&RECT { left: x, top: y, right: x + w, bottom: y + h }, &image.replace(".png", "-stash.png"));
            let (tabs, margin) = (POINT { x: x + 150, y: y + 85 }, POINT { x: x + 100, y: whole.top + whole.height + 40 });
            checks.check("the wheel elsewhere does not hide it", game.wheel(margin) && is_shown(true));
            checks.check("over the tabs it does", game.wheel(tabs) && !is_shown(true));
            add_it(&mut game);
            checks.check("the next press shows it", is_shown(true));
            game.tap(VK_RIGHT);
            checks.check("an arrow hides it", !is_shown(true));
            add_it(&mut game);
            checks.check("a click on a tab hides it", is_shown(true) && game.click(tabs) && !is_shown(true));
            add_it(&mut game);
            let before = is_shown(true);
            game.tap(b'D' as u16);
            checks.check("a step hides it", before && !is_shown(true));
            add_it(&mut game);
            checks.check("a clicked item leaves no price", is_shown(true) && game.click(middle) && !is_shown(true));
            checks.check("all this without copying anything", game.copies == 11);
        }

        DestroyWindow(hwnd);
        game.run(700);
        checks.check("outside the game the hotkeys are free", !is_taken(add) && !is_taken(toggle));
    }
    std::process::exit(checks.failed as i32);
}
