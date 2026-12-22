//! Перевіряє запущену програму без гри: відкриває вікно з назвою гри, яке на Ctrl+C
//! кладе в буфер текст waystone, натискає хоткеї та дивиться на панель.
//! `cargo run --example hotkey_test -- камінь.txt знімок.png`
//! Програму треба запустити зі змінною `WAYSTONE_GAME_TITLE="Waystone Pricer Test"`.
//!
//! З `--no-keys` лише перевіряє, чи помітила програма вікно: без клавіш і буфера обміну.
//! Клавіші надсилаються лише тоді, коли активне саме тестове вікно.

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use waystone_pricer::win::read_clipboard;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CF_UNICODETEXT: u32 = 13;
/// Відрізняється від справжньої назви, щоб тест ніколи не чіпав гру.
const TITLE: &str = "Waystone Pricer Test";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe fn set_clipboard(owner: HWND, text: &str) {
    let data = wide(text);
    if OpenClipboard(owner) == 0 {
        return;
    }
    EmptyClipboard();
    let memory = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
    std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(memory) as *mut u16, data.len());
    GlobalUnlock(memory);
    SetClipboardData(CF_UNICODETEXT, memory);
    CloseClipboard();
}

struct Game {
    hwnd: HWND,
    stone: String,
    copies: u32,
}

impl Game {
    /// Обробляє повідомлення вікна протягом вказаного часу.
    unsafe fn run(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_KEYDOWN && msg.wParam == b'C' as usize && GetKeyState(VK_CONTROL as i32) < 0 {
                    let clean = GetKeyState(VK_SHIFT as i32) >= 0 && GetKeyState(VK_MENU as i32) >= 0;
                    assert!(clean, "разом із Ctrl+C натиснуто зайвий модифікатор");
                    self.copies += 1;
                    set_clipboard(self.hwnd, &self.stone);
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    unsafe fn is_active(&self) -> bool {
        GetForegroundWindow() == self.hwnd
    }

    unsafe fn press(&mut self, keys: &[u16]) {
        assert!(self.is_active(), "тестове вікно втратило фокус, клавіші не надсилаю");
        for (keys, flags) in [(keys.to_vec(), 0), (keys.iter().rev().copied().collect(), KEYEVENTF_KEYUP)] {
            for vk in keys {
                let mut input: INPUT = zeroed();
                input.r#type = INPUT_KEYBOARD;
                input.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
                SendInput(1, &input, size_of::<INPUT>() as i32);
            }
            self.run(120);
        }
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
    info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    GetDIBits(dc, bitmap, 0, h as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
    DeleteObject(bitmap);
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
        p[3] = 255;
    }
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
}

fn check(name: &str, ok: bool, failed: &mut bool) {
    println!("{} {name}", if ok { "OK  " } else { "FAIL" });
    *failed |= !ok;
}

fn main() {
    let mut args = std::env::args().skip(1);
    let stone = std::fs::read_to_string(args.next().expect("файл каменя")).unwrap();
    let image = args.next().expect("файл знімка");
    let no_keys = args.next().as_deref() == Some("--no-keys");
    let mut failed = false;
    unsafe {
        let title = wide(TITLE);
        let panel = FindWindowW(null(), wide("Waystone Pricer").as_ptr());
        assert!(!panel.is_null(), "спершу запусти waystone-pricer");
        // Буфер користувача треба повернути; зображення чи файли зберегти не вміємо.
        let text_or_empty = no_keys || CountClipboardFormats() == 0 || IsClipboardFormatAvailable(CF_UNICODETEXT) != 0;
        assert!(text_or_empty, "у буфері не текст, тест не запускаю");
        let saved = if no_keys { None } else { read_clipboard() };

        let class_name = wide("POEWindowClass");
        let mut class: WNDCLASSW = zeroed();
        class.lpfnWndProc = Some(DefWindowProcW);
        class.lpszClassName = class_name.as_ptr();
        RegisterClassW(&class);
        let (x, y, w, h) = (100, 40, 1200, 800);
        let hwnd = CreateWindowExW(0, class_name.as_ptr(), title.as_ptr(), WS_POPUP | WS_VISIBLE, x, y, w, h, null_mut(), null_mut(), null_mut(), null());
        assert!(!hwnd.is_null(), "не вдалося створити тестове вікно");
        let mut game = Game { hwnd, stone, copies: 0 };
        ShowWindow(hwnd, SW_MINIMIZE);
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
        game.run(700);

        let style = || GetWindowLongPtrW(panel, GWL_EXSTYLE) as u32;
        if no_keys {
            check("тестове вікно активне", game.is_active(), &mut failed);
            check("панель не бере фокус від кліків", style() & WS_EX_NOACTIVATE != 0, &mut failed);
            check("панель поверх гри", style() & WS_EX_TOPMOST != 0, &mut failed);
            let taken = |mods| RegisterHotKey(null_mut(), 2, mods, b'Q' as u32) == 0;
            check("хоткеї ввімкнено", taken(MOD_CONTROL) && taken(MOD_CONTROL | MOD_SHIFT), &mut failed);
        } else if game.is_active() {
            game.press(&[VK_CONTROL, b'Q' as u16]);
            game.run(600);
            check("одне натискання — рівно одне Ctrl+C", game.copies == 1, &mut failed);
            check("фокус лишився у гри", game.is_active(), &mut failed);
            check("панель не бере фокус від кліків", style() & WS_EX_NOACTIVATE != 0, &mut failed);
            check("панель поверх гри", style() & WS_EX_TOPMOST != 0, &mut failed);
            let mut rect: RECT = zeroed();
            GetWindowRect(panel, &mut rect);
            println!("     панель {},{} – {},{} у вікні {x},{y} – {},{}", rect.left, rect.top, rect.right, rect.bottom, x + w, y + h);
            check("панель на всю висоту гри", rect.top == y && rect.bottom == y + h, &mut failed);
            game.run(4000);
            save_png(&rect, &image);

            game.press(&[VK_CONTROL, VK_SHIFT, b'Q' as u16]);
            game.run(400);
            check("Ctrl+Shift+Q згортає", IsIconic(panel) != 0, &mut failed);
            game.press(&[VK_CONTROL, VK_SHIFT, b'Q' as u16]);
            game.run(400);
            check("Ctrl+Shift+Q показує знову", IsIconic(panel) == 0 && game.is_active(), &mut failed);
            check("згортання нічого не копіює", game.copies == 1, &mut failed);
        } else {
            check("тестове вікно стало активним", false, &mut failed);
        }

        DestroyWindow(hwnd);
        game.run(700);
        let free = RegisterHotKey(null_mut(), 1, MOD_CONTROL | MOD_NOREPEAT, b'Q' as u32) != 0;
        check("поза грою хоткей звільнено", free, &mut failed);
        if game.copies > 0 {
            set_clipboard(null_mut(), saved.as_deref().unwrap_or(""));
        }
    }
    std::process::exit(failed as i32);
}
