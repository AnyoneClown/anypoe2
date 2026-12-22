//! Hotkeys and copying the item under the cursor. All of it runs in one thread of its own.

use super::marks::{is_wheel, Prices};
use super::{clipboard, cursor, find_game, game_is_active, open_url, panel, wide};
use crate::app::Shared;
use crate::hotkey::{key_code, Hotkey};
use crate::item;
use crate::marks::{matched, Answer, Item, Known, Tabs};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, HWND, LPARAM, POINT};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::System::DataExchange::AddClipboardFormatListener;
use windows_sys::Win32::System::Threading::{GetCurrentThreadId, OpenProcess, PROCESS_QUERY_INFORMATION};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MSG_SETTINGS: u32 = WM_APP + 1;
const MSG_FOREGROUND: u32 = WM_APP + 2;
const TIMER_TICK: usize = 1;
const TIMER_COPY: usize = 2;
const TIMER_PRICES: usize = 3;
/// The change of the active window arrives as an event; this is only a safety net, and also the
/// clock for hiding the panel.
const TICK_MS: u32 = 1000;
/// The game answers Ctrl+C within a frame or two. After this long it is not going to.
const COPY_MS: u32 = 500;
/// How often the prices over the items follow the keys, while it matters what is open.
const PRICES_MS: u32 = 30;

static INPUT_THREAD: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Add,
    Toggle,
    Trade,
    Clear,
}

const COMMANDS: [Command; 4] = [Command::Add, Command::Toggle, Command::Trade, Command::Clear];

/// Tells the input thread to read the settings again.
pub fn settings_changed() {
    unsafe { PostThreadMessageW(INPUT_THREAD.load(SeqCst), MSG_SETTINGS, 0, 0) };
}

struct Input {
    shared: Arc<Shared>,
    /// A window no one sees: it receives the timers and the news about the clipboard.
    window: HWND,
    options: Options,
    /// Which of `COMMANDS` have their hotkey right now.
    registered: [bool; COMMANDS.len()],
    was_active: bool,
    front: isize,
    /// How many more times to put the panel in front of the active window. Once is not enough:
    /// Windows reports the change before it has finished arranging the windows.
    raises_left: u8,
    /// Copies the game has not answered yet.
    copies_expected: u32,
    /// What was on the clipboard before the first of them.
    saved_text: Option<String>,
    /// The game has put an item over that text.
    overwritten: bool,
    /// The game has answered at least once since the last press.
    answered: bool,
    /// The clipboard change made by this program itself.
    own_change: u32,
    /// Where the cursor was at every press, and what the clipboard has brought since the first one.
    presses: Vec<(POINT, Instant)>,
    answers: Vec<Answer>,
    /// The prices over the items, and whether their timer is running.
    prices: Prices,
    following: bool,
    /// The player knows already that the chosen kind of the stash tab is wrong.
    warned_about_tab: bool,
    /// The panel was put in its place at least once since the game appeared.
    docked: bool,
    hidden_with_game: bool,
    last_used: Instant,
}

/// What the input thread needs from the settings.
#[derive(Default)]
struct Options {
    hotkeys: [Option<Hotkey>; COMMANDS.len()],
    open_on_add: bool,
    restore_clipboard: bool,
    hide_with_game: bool,
    auto_hide: Option<Duration>,
    start_minimized: bool,
    price_marks: bool,
}

/// The message loop: catches the hotkeys while the game is active.
pub fn run_input(shared: Arc<Shared>) {
    unsafe {
        INPUT_THREAD.store(GetCurrentThreadId(), SeqCst);
        // Opening the browser needs it.
        CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let (class, name) = (wide("STATIC"), wide("Waystone Pricer input"));
        let window = CreateWindowExW(0, class.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null());
        AddClipboardFormatListener(window);
        SetTimer(window, TIMER_TICK, TICK_MS, None);
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT);

        let mut input = Input {
            shared,
            window,
            options: Options::default(),
            registered: [false; COMMANDS.len()],
            was_active: false,
            front: 0,
            raises_left: 0,
            copies_expected: 0,
            saved_text: None,
            overwritten: false,
            answered: false,
            own_change: 0,
            presses: Vec::new(),
            answers: Vec::new(),
            prices: Prices::new(),
            following: false,
            warned_about_tab: false,
            docked: false,
            hidden_with_game: false,
            last_used: Instant::now(),
        };
        input.read_settings();
        input.docked = input.options.start_minimized;
        input.on_foreground();

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            match (message.message, message.wParam) {
                (WM_HOTKEY, id) if id < COMMANDS.len() => input.on_hotkey(COMMANDS[id]),
                (WM_CLIPBOARDUPDATE, _) => input.on_clipboard(),
                (WM_TIMER, TIMER_COPY) => input.on_copy_timeout(),
                (WM_TIMER, TIMER_TICK) => input.on_tick(),
                (WM_TIMER, TIMER_PRICES) => input.follow_prices(),
                (WM_INPUT, _) => {
                    input.on_mouse(message.lParam);
                    DefWindowProcW(message.hwnd, message.message, message.wParam, message.lParam);
                }
                (MSG_FOREGROUND, _) => input.on_foreground(),
                (MSG_SETTINGS, _) => input.read_settings(),
                _ => drop(DispatchMessageW(&message)),
            }
        }
    }
}

/// Only passes the event on, because this is called in the middle of someone else's code.
unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    PostThreadMessageW(INPUT_THREAD.load(SeqCst), MSG_FOREGROUND, 0, 0);
}

impl Input {
    fn read_settings(&mut self) {
        self.release_hotkeys();
        let state = self.shared.lock();
        let s = &state.settings;
        self.options = Options {
            hotkeys: [&s.hotkey_add, &s.hotkey_toggle, &s.hotkey_trade, &s.hotkey_clear].map(|text| Hotkey::parse(text).ok()),
            open_on_add: s.open_on_add,
            restore_clipboard: s.restore_clipboard,
            hide_with_game: s.hide_with_game,
            auto_hide: (s.auto_hide > 0).then(|| Duration::from_secs(s.auto_hide as u64)),
            start_minimized: s.start_minimized,
            price_marks: s.price_marks,
        };
        let inventory_key = key_code(&s.inventory_key).unwrap_or(b'I' as u32);
        let tabs = Tabs::of(s);
        drop(state);
        self.prices.set_options(inventory_key, tabs);
        self.warned_about_tab = false;
        if !self.options.price_marks {
            self.prices.marks.clear();
        }
        self.update_prices(game_is_active());
        self.last_used = Instant::now();
        self.update_hotkeys(game_is_active());
    }

    fn on_foreground(&mut self) {
        let active = game_is_active();
        let front = unsafe { GetForegroundWindow() };
        self.update_hotkeys(active);
        if std::mem::replace(&mut self.front, front as isize) != front as isize {
            self.raises_left = 2;
        }
        if self.raises_left > 0 {
            self.raises_left -= 1;
            panel::update_z_order();
        }

        if active && !self.was_active {
            self.prices.on_return();
            let hidden = std::mem::take(&mut self.hidden_with_game);
            if hidden || (!self.docked && !panel::is_minimized()) {
                self.show_panel();
            }
            self.docked = true;
        }
        let elsewhere = !active && !front.is_null() && front != panel::panel();
        if elsewhere && self.options.hide_with_game && find_game().is_some() && panel::is_visible() && !panel::is_editing() {
            panel::minimize_panel();
            self.hidden_with_game = true;
        }
        self.was_active = active;

        let found = find_game().is_some();
        if !found {
            self.docked = false;
            self.prices.marks.clear();
        }
        self.update_prices(active);
        let mut state = self.shared.lock();
        if state.game_found != found {
            state.game_found = found;
            drop(state);
            self.shared.changed();
        }
    }

    fn on_tick(&mut self) {
        self.on_foreground();
        let Some(limit) = self.options.auto_hide else { return };
        let busy = panel::is_editing() || panel::is_under_cursor() || self.shared.lock().entries.iter().any(|e| e.is_queued());
        if busy || !panel::is_visible() || !game_is_active() {
            self.last_used = Instant::now();
        } else if self.last_used.elapsed() >= limit {
            panel::minimize_panel();
        }
    }

    // ---------- hotkeys ----------

    /// Outside the game the hotkeys are released, so that other programs can use them.
    fn update_hotkeys(&mut self, active: bool) {
        if !active {
            return self.release_hotkeys();
        }
        let mut taken = Vec::new();
        for (id, hotkey) in self.options.hotkeys.iter().enumerate() {
            let Some(hotkey) = hotkey.filter(|_| !self.registered[id]) else { continue };
            let ok = unsafe { RegisterHotKey(null_mut(), id as i32, hotkey.modifiers | MOD_NOREPEAT, hotkey.key) != 0 };
            self.registered[id] = ok;
            if !ok {
                taken.push(hotkey.to_string());
            }
        }
        // A key that another program holds is tried again on every tick.
        let problem = (!taken.is_empty())
            .then(|| format!("Another program is using {}. Close it or choose another hotkey in the settings.", taken.join(" and ")));
        let mut state = self.shared.lock();
        if state.hotkey_problem != problem {
            state.hotkey_problem = problem;
            drop(state);
            self.shared.changed();
        }
    }

    fn release_hotkeys(&mut self) {
        for (id, registered) in self.registered.iter_mut().enumerate() {
            if std::mem::take(registered) {
                unsafe { UnregisterHotKey(null_mut(), id as i32) };
            }
        }
    }

    fn on_hotkey(&mut self, command: Command) {
        // The press may have been waiting in the queue while the player switched to another program.
        if !game_is_active() {
            return;
        }
        match command {
            Command::Add => self.copy_item(),
            Command::Toggle => {
                if panel::is_visible() {
                    panel::minimize_panel();
                    self.prices.marks.set_hidden(true);
                } else {
                    self.show_panel();
                }
                self.update_prices(true);
            }
            Command::Trade => {
                let url = self.shared.lock().selected().and_then(|e| Some(e.result.as_ref()?.url.clone()));
                match url {
                    Some(url) if open_url(&url) => {}
                    Some(_) => self.shared.lock().notify("Could not open the browser"),
                    None => self.shared.lock().notify("The selected item has no price yet"),
                }
            }
            Command::Clear => self.shared.lock().clear(),
        }
        self.prices.forget_keys(); // neither the hotkey nor Ctrl+C was meant for the inventory
        self.shared.changed();
    }

    /// The prices hidden together with the panel come back with it.
    fn show_panel(&mut self) {
        panel::show();
        self.prices.marks.set_hidden(false);
        self.last_used = Instant::now();
    }

    // ---------- prices over the items ----------

    /// Shows or hides the prices. The keys are followed only while it matters what is open.
    fn update_prices(&mut self, active: bool) {
        let follow = active && self.prices.marks.needs_keys();
        if follow != std::mem::replace(&mut self.following, follow) {
            if follow {
                self.prices.forget_keys();
                unsafe { SetTimer(self.window, TIMER_PRICES, PRICES_MS, None) };
            } else {
                unsafe { KillTimer(self.window, TIMER_PRICES) };
            }
        }
        if follow {
            self.prices.update(&self.shared);
        } else {
            self.prices.hide();
        }
        self.prices.listen_to_wheel(self.window, follow);
    }

    fn on_mouse(&mut self, data: LPARAM) {
        if self.following && is_wheel(data) && game_is_active() {
            self.prices.on_wheel();
            self.update_prices(true);
        }
    }

    fn follow_prices(&mut self) {
        let active = game_is_active();
        if active && self.following {
            self.prices.follow();
        }
        self.update_prices(active);
    }

    // ---------- copying ----------

    /// One press of the hotkey is exactly one Ctrl+C. The answer arrives later as a change of the
    /// clipboard, so the next press does not have to wait for it.
    fn copy_item(&mut self) {
        if self.copies_expected == 0 {
            self.saved_text = self.options.restore_clipboard.then(clipboard::read_unless_private).flatten();
            self.overwritten = false;
        }
        self.answered = false;
        self.copies_expected += 1;
        self.presses.push((cursor(), Instant::now()));
        unsafe {
            press_copy();
            SetTimer(self.window, TIMER_COPY, COPY_MS, None);
        }
    }

    fn on_clipboard(&mut self) {
        // What other programs copy is none of our business.
        let (sequence, at) = (clipboard::sequence(), Instant::now());
        if self.copies_expected == 0 || sequence == self.own_change {
            return;
        }
        let text = clipboard::read(Duration::from_millis(300));
        self.copies_expected -= 1;
        self.overwritten = true;
        self.answered = true;
        let (item, failure) = match text {
            None => (Item::Unread, Some("The clipboard is busy, press again")),
            Some(text) => {
                let mut state = self.shared.lock();
                let added = state.add(&text);
                match state.selected().filter(|_| added) {
                    Some(entry) => (Item::Known(Known::of(entry)), None),
                    None => (Item::Other, Some("This is neither a waystone nor a tablet")),
                }
            }
        };
        self.answers.push(Answer { number: sequence, item, at });
        self.show_answer(failure);
        if self.copies_expected == 0 {
            self.finish_copying();
        }
    }

    /// The game has not answered every press. If it has answered the last one, the earlier misses
    /// no longer matter to the player.
    fn on_copy_timeout(&mut self) {
        let missed = std::mem::take(&mut self.copies_expected) > 0 && !self.answered;
        if missed {
            let elevated = find_game().is_some_and(runs_as_administrator);
            self.show_answer(Some(if elevated {
                "The game runs as administrator and does not accept key presses from Waystone Pricer. \
                 Start it without administrator rights, or run Waystone Pricer as administrator too."
            } else {
                "Nothing was copied. Point at a waystone or a tablet and press again."
            }));
        }
        self.finish_copying();
    }

    fn finish_copying(&mut self) {
        unsafe { KillTimer(self.window, TIMER_COPY) };
        let (presses, answers) = (std::mem::take(&mut self.presses), std::mem::take(&mut self.answers));
        if self.options.price_marks {
            let fits = self.prices.put(&matched(&presses, &answers));
            self.update_prices(game_is_active());
            if !fits && !std::mem::replace(&mut self.warned_about_tab, true) {
                self.show_answer(Some(
                    "No price here: set your stash tab in Settings, Panel. In the shop, begin with an item that has a price.",
                ));
            }
        }
        // An item that was on the clipboard before is not worth restoring.
        let saved = self.saved_text.take().filter(|text| self.overwritten && item::parse(text).is_none());
        if let Some(saved) = saved {
            if clipboard::write(&saved) {
                self.own_change = clipboard::sequence();
            }
        }
    }

    fn show_answer(&mut self, failure: Option<&str>) {
        if let Some(text) = failure {
            self.shared.lock().notify(text);
        }
        if self.options.open_on_add || failure.is_some() {
            self.show_panel();
        }
        self.shared.changed();
    }
}

/// Windows does not say that key presses to such a window are thrown away, so this is checked only
/// after a copy has failed.
fn runs_as_administrator(window: HWND) -> bool {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_QUERY_INFORMATION, 0, id);
        if process.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        CloseHandle(process);
        false
    }
}

/// One Ctrl+C. The other modifiers of the hotkey are released, so that the game sees exactly this.
unsafe fn press_copy() {
    let held = |vk: VIRTUAL_KEY| GetAsyncKeyState(vk as i32) < 0;
    let ctrl_held = held(VK_CONTROL);
    let mut down: Vec<INPUT> =
        [VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU].into_iter().filter(|vk| held(*vk)).map(|vk| key(vk, true)).collect();
    if !ctrl_held {
        down.push(key(VK_CONTROL, false));
    }
    down.push(key(b'C' as u16, false));
    send(&down);

    // Without a pause the game sometimes misses the release.
    sleep(Duration::from_millis(15));
    let mut up = vec![key(b'C' as u16, true)];
    if !ctrl_held {
        up.push(key(VK_CONTROL, true));
    }
    send(&up);
}

unsafe fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    // The right Alt has the scan code of the left one with an extra flag.
    let extended = if vk == VK_RMENU { KEYEVENTF_EXTENDEDKEY } else { 0 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16,
                dwFlags: extended | if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

unsafe fn send(inputs: &[INPUT]) {
    SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
}
