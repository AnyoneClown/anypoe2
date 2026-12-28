//! Checks the running program without the game. Opens a window titled like the game, which answers
//! Ctrl+C by putting the text of a waystone or a tablet on the clipboard, then presses the hotkeys and
//! looks at the panel and at the prices over the inventory and the stash:
//! `cargo run --example hotkey_test -- item.txt picture.png`
//!
//! The program must be started with `WAYSTONE_GAME_TITLE="Waystone Pricer Test"`, and anew for every run:
//! a press on an item it knows already opens the details. If its hotkeys are not the usual ones, name
//! them: `add=Alt+Shift+W toggle=Ctrl+D total=Ctrl+E`.
//!
//! `--no-keys` only checks that the program has noticed the window, without touching the keyboard
//! or the clipboard. Keys are sent only while the test window itself is active.

mod game;
mod picture;

use app::Desktop;
use game::Game;
use marks::{Area, Cell, Container, Layout, Tab};
use picture::save_png;
use settings::hotkey::{Hotkey, CTRL};
use settings::StashTab;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::time::Duration;
use win::Windows;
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
            Windows.copy(text);
        }
    }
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
    let (add, toggle, total) = (hotkey("add", "Ctrl+Q"), hotkey("toggle", "Ctrl+Shift+Q"), hotkey("total", "Ctrl+Shift+E"));
    let mut checks = Checks { failed: false };
    unsafe {
        let title = wide(TITLE);
        let panel = FindWindowW(null(), wide("Waystone Pricer").as_ptr());
        assert!(!panel.is_null(), "start waystone-pricer first");
        // It starts in the background, and the test looks at it too.
        ShowWindow(panel, SW_SHOWNOACTIVATE);
        // The text can be put back afterwards, but pictures and files cannot.
        let text_or_empty = no_keys || CountClipboardFormats() == 0 || IsClipboardFormatAvailable(CF_UNICODETEXT) != 0;
        assert!(text_or_empty, "there is something other than text on the clipboard, so the test does not start");
        let mut before = POINT { x: 0, y: 0 };
        GetCursorPos(&mut before);
        let _cursor = Cursor(before);
        let _saved = Clipboard(if no_keys { None } else { Windows.copied(Duration::from_secs(1)) });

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
        checks.check("the hotkeys are on", is_taken(add) && is_taken(toggle) && is_taken(total));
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
            let copies = game.copies;
            game.press(total);
            game.run(300);
            let answer = FindWindowW(null(), wide("Waystone Pricer answer").as_ptr());
            GetWindowRect(answer, &mut rect);
            let is_card = IsWindowVisible(answer) != 0 && rect.right - rect.left > 280 && rect.bottom - rect.top > 140;
            checks.check("the total of the inventory is beside the cursor", is_card);
            checks.check("and nothing was copied for it", game.copies == copies);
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
            checks.check("the second hotkey hides the panel and the price", IsWindowVisible(panel) == 0 && !shown());
            game.press(add);
            game.run(300);
            checks.check("the next press shows only the price", IsWindowVisible(panel) == 0 && shown());
            game.press(toggle);
            game.run(300);
            checks.check("the second hotkey shows the panel again", IsWindowVisible(panel) != 0 && shown() && game.is_active());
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
            // Two items lie side by side, and the first one is clicked in a hurry.
            let next = find(Container::Stash, (4, 2)).1;
            add_it(&mut game);
            SetCursorPos(next.x, next.y);
            game.press(add);
            game.run(300);
            let clicked = game.click_and_go(middle, next) && is_shown(true) && game.click(next);
            checks.check("a click counts where it was made", clicked && !is_shown(true));
            checks.check("all this without copying anything", game.copies == 13);

            // The hotkey is held, and the cursor goes along a row of the inventory.
            if add.modifiers == CTRL {
                let row: Vec<POINT> = (0..8).map(|column| find(Container::Inventory, (column, 3)).1).collect();
                game.hold(add, &row, 125);
                // The same item lies in every cell, so each of them is asked twice to be sure.
                let copies = game.copies - 13;
                println!("     8 cells took {copies} presses");
                checks.check("every item under the cursor is copied while the hotkey is held", (8..=16).contains(&copies));
                checks.check("their prices are over them", is_shown(false));
                save_png(&RECT { left: x, top: y, right: x + w, bottom: y + h }, &image.replace(".png", "-held.png"));
                SetCursorPos(row[0].x, row[0].y - 60);
                game.run(300);
                checks.check("and nothing is after it has been released", game.copies == copies + 13);
            }
        }

        DestroyWindow(hwnd);
        game.run(700);
        checks.check("outside the game the hotkeys are free", !is_taken(add) && !is_taken(toggle) && !is_taken(total));
    }
    std::process::exit(checks.failed as i32);
}
