//! Hotkeys and copying the item under the cursor. All of it runs in one thread of its own.
//!
//! The thread itself is here: its messages, its timers and what it takes from the settings. What the hotkeys
//! do is in `hotkeys`, what becomes of a press on an item in `copy`, and of a hotkey that stays down in `sweep`
//! and `click`.

mod click;
mod copy;
mod hotkeys;
mod keys;
mod maps;
mod sweep;

use super::clipboard::KeptText;
use super::clock::ClockWindow;
use super::game::{client_rect, cursor, find_game, game_area, game_is_active};
use super::prices::{is_held, mouse_news, MouseNews, Prices};
use super::tip::TipWindow;
use super::{panel, tray, wide};
use app::{Added, Shared};
use click::Clicking;
use copy::is_over_panel;
use hotkeys::{read_hotkeys, tell_hotkey_problem};
use maps::Looking;
use marks::{Copying, Hover, Point, Sweep, Tabs, Tip};
use settings::hotkey::Hotkey;
use settings::Command;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::System::DataExchange::AddClipboardFormatListener;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MSG_SETTINGS: u32 = WM_APP + 1;
const MSG_FOREGROUND: u32 = WM_APP + 2;
const MSG_CHANGED: u32 = WM_APP + 3;
const MSG_LOOKED: u32 = WM_APP + 4;
const TIMER_TICK: usize = 1;
const TIMER_COPY: usize = 2;
const TIMER_PRICES: usize = 3;
const TIMER_TIP: usize = 4;
const TIMER_CLOCK: usize = 5;
const TIMER_SWEEP: usize = 6;
const TIMER_CLICK: usize = 7;
const TIMER_ESCAPE: usize = 8;
/// Escape, while the popup of a rare item is open. The numbers before it are those of the commands.
const HOTKEY_ESCAPE: usize = Command::ALL.len();
/// The key that clicks, while Shift is held.
const HOTKEY_SHIFT_CLICK: usize = HOTKEY_ESCAPE + 1;
/// The change of the active window arrives as an event, and this is only a safety net. It also notices
/// that the game has got another size.
const TICK_MS: u32 = 1000;
/// How often the prices over the items follow the keys, while it matters what is open.
const PRICES_MS: u32 = 30;
/// How often the answer beside the cursor looks whether it is time to go.
const TIP_MS: u32 = 100;
/// How often the clock looks whether there is a new second. It must not miss one.
const CLOCK_MS: u32 = 200;
/// How often the cursor is looked at while a hotkey is held. Windows has no timer that is quicker.
const SWEEP_MS: u32 = 10;
/// Nobody holds Escape for longer to close a popup. If Windows still says so, it may have missed the release, and the game
/// must not wait for it.
const LONGEST_ESCAPE: Duration = Duration::from_secs(2);

static INPUT_THREAD: AtomicU32 = AtomicU32::new(0);
/// The input thread has been told about a change, and has not looked at it yet.
static CHANGED: AtomicBool = AtomicBool::new(false);

/// Tells the input thread to read the settings again.
pub fn settings_changed() {
    unsafe { PostThreadMessageW(INPUT_THREAD.load(SeqCst), MSG_SETTINGS, 0, 0) };
}

/// Tells the input thread that there may be something new to show. However many changes there are, one
/// message is enough until it is read.
fn state_changed() {
    if !CHANGED.swap(true, SeqCst) {
        let sent = unsafe { PostThreadMessageW(INPUT_THREAD.load(SeqCst), MSG_CHANGED, 0, 0) };
        CHANGED.fetch_and(sent != 0, SeqCst);
    }
}

struct Input {
    shared: Arc<Shared>,
    /// A window no one sees: it receives the timers and the news about the clipboard.
    window: HWND,
    options: Options,
    /// The numbers of the hotkeys that Windows reports right now.
    registered: Vec<usize>,
    was_active: bool,
    front: isize,
    /// How many more times to put the panel in front of the active window. Once is not enough:
    /// Windows reports the change before it has finished arranging the windows.
    raises_left: u8,
    /// The presses of the hotkey, and what the game has answered so far.
    copying: Copying,
    /// The hotkey is held, and the items the cursor comes to are copied too.
    sweep: Option<Sweep>,
    /// The key that clicks is held.
    clicking: Option<Clicking>,
    /// The last item it has answered with.
    added: Option<Added>,
    /// The total of the inventory was asked for before the game had answered, and is told after that.
    adds_up: bool,
    /// What was on the clipboard before the first of them.
    kept: KeptText,
    /// Everything has been hidden since the last press, so nothing that it brings may show itself.
    dismissed: bool,
    /// The prices were hidden at the last press, so the player could not see that of the item.
    was_hidden: bool,
    /// The prices over the items, and whether their timer is running.
    prices: Prices,
    following: bool,
    /// The answer to the last press, where no price over the item can be one.
    tip: TipWindow,
    /// The stack in the stash the cursor is on.
    hover: Hover,
    /// The experience, while it is still being read.
    looking: Option<Looking>,
    /// The clock of the map, and whether its timer is running.
    clock: ClockWindow,
    has_clock: bool,
    /// The popup of a rare item is open, and Escape belongs to it.
    takes_escape: bool,
    /// When it was closed, or the game has got the keyboard back, while the same press of Escape is still held.
    popup_closed: Option<Instant>,
    /// When the player was last seen typing into the panel, until the game has the keyboard again.
    typed: Option<Instant>,
    /// The player knows already that the chosen kind of the stash tab is wrong,
    warned_about_tab: bool,
    /// and that another program has taken the main hotkey.
    warned_about_hotkey: bool,
}

/// What the input thread needs from the settings.
#[derive(Default)]
struct Options {
    hotkeys: [Option<Hotkey>; Command::ALL.len()],
    restore_clipboard: bool,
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
            registered: Vec::new(),
            was_active: false,
            front: 0,
            raises_left: 0,
            copying: Copying::default(),
            sweep: None,
            clicking: None,
            added: None,
            adds_up: false,
            kept: KeptText::default(),
            dismissed: false,
            was_hidden: false,
            prices: Prices::new(),
            following: false,
            tip: TipWindow::new(),
            hover: Hover::default(),
            looking: None,
            clock: ClockWindow::new(),
            has_clock: false,
            takes_escape: false,
            popup_closed: None,
            typed: None,
            warned_about_tab: false,
            warned_about_hotkey: false,
        };
        input.read_settings();
        input.on_foreground();
        input.shared.watch(state_changed);

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            // Without this thread there are no hotkeys and no prices over the game, so it goes on after a mistake.
            let handled = catch_unwind(AssertUnwindSafe(|| match (message.message, message.wParam) {
                (WM_HOTKEY, id) if id < Command::ALL.len() => input.on_hotkey(Command::ALL[id]),
                (WM_CLIPBOARDUPDATE, _) => input.on_clipboard(),
                (WM_TIMER, TIMER_COPY) => input.finish_copying(),
                (WM_TIMER, TIMER_SWEEP) => input.go_over_items(),
                (WM_TIMER, TIMER_CLICK) => input.go_on_clicking(),
                (WM_TIMER, TIMER_TICK) => input.on_foreground(),
                (WM_TIMER, TIMER_PRICES) => input.follow_prices(),
                (WM_TIMER, TIMER_TIP) => input.update_tip(),
                (WM_TIMER, TIMER_CLOCK) => input.update_clock(game_is_active()),
                (WM_TIMER, TIMER_ESCAPE) => input.follow_popup(),
                (WM_HOTKEY, HOTKEY_ESCAPE) => input.on_escape(),
                (WM_HOTKEY, HOTKEY_SHIFT_CLICK) => input.on_hotkey(Command::Click),
                (WM_INPUT, _) => {
                    input.on_mouse(message.lParam, (message.pt.x, message.pt.y));
                    DefWindowProcW(message.hwnd, message.message, message.wParam, message.lParam);
                }
                (MSG_FOREGROUND, _) => input.on_foreground(),
                (MSG_SETTINGS, _) => input.read_settings(),
                (MSG_CHANGED, _) => input.on_change(),
                (MSG_LOOKED, result) => input.on_looked(result),
                _ => drop(DispatchMessageW(&message)),
            }));
            if handled.is_err() {
                input.start_over();
            }
        }
    }
}

/// Only passes the event on, because this is called in the middle of someone else's code.
unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    PostThreadMessageW(INPUT_THREAD.load(SeqCst), MSG_FOREGROUND, 0, 0);
}

impl Input {
    /// Nobody knows what is still right after a mistake, so the last press and all the prices are forgotten.
    fn start_over(&mut self) {
        self.end_clicks(); // before anything that may wait, because the button may be down
        self.release_escape(); // the next look takes it again if the popup is still open
        self.copying = Copying::default();
        self.sweep = None;
        self.adds_up = false;
        self.looking = None;
        self.prices.marks.clear();
        self.tip.hide();
        self.shared.lock().notify("Something went wrong. Press the hotkey on the item again");
        self.shared.changed();
        sleep(Duration::from_secs(1)); // the same may happen again at once
    }

    fn read_settings(&mut self) {
        self.release_hotkeys();
        self.end_clicks(); // another key may do it now
        let state = self.shared.lock();
        let s = &state.settings;
        let options = Options { hotkeys: read_hotkeys(s), restore_clipboard: s.restore_clipboard, price_marks: s.price_marks };
        let has_new_hotkeys = options.hotkeys != self.options.hotkeys;
        self.warned_about_hotkey &= !has_new_hotkeys;
        self.options = options;
        let tabs = Tabs::of(s);
        drop(state);
        if has_new_hotkeys {
            tell_hotkey_problem(&self.shared, None); // it was about the old ones
        }
        self.prices.set_options(tabs);
        self.warned_about_tab = false;
        if !self.options.price_marks {
            self.prices.marks.clear();
        }
        self.update_prices(game_is_active());
        self.update_clock(game_is_active());
        self.update_hotkeys(game_is_active());
    }

    fn on_foreground(&mut self) {
        // Everything is looked at here. If the message about a change has got lost, the next one is sent again.
        CHANGED.store(false, SeqCst);
        let active = game_is_active();
        let front = unsafe { GetForegroundWindow() };
        if !active {
            self.end_clicks();
        }
        self.update_hotkeys(active);
        if std::mem::replace(&mut self.front, front as isize) != front as isize {
            self.raises_left = 2;
        }
        if self.raises_left > 0 {
            self.raises_left -= 1;
            panel::update_z_order();
        }

        if active {
            self.prices.follow_bindings();
        }
        if active && !self.was_active {
            self.prices.on_return();
        }
        self.was_active = active;

        let game = find_game();
        let found = game.is_some();
        if !found {
            tell_hotkey_problem(&self.shared, None);
            self.prices.marks.clear();
        } else if let Some(game) = game.and_then(client_rect).filter(|_| active) {
            panel::stand(&game);
        }
        self.follow_panel();
        self.follow_popup();
        tray::follow_update(&self.shared);
        self.update_prices(active);
        self.update_tip();
        self.update_clock(active);
        let mut state = self.shared.lock();
        if state.game_found != found {
            state.game_found = found;
            state.game_problem = None; // it was that of the game that is not running any more
            drop(state);
            self.shared.changed();
        }
    }

    /// Shows what is new at once. The timers would do it too, but later.
    fn on_change(&mut self) {
        CHANGED.store(false, SeqCst);
        if self.following {
            self.prices.update(&self.shared);
        }
        self.update_tip();
        self.update_clock(game_is_active());
        self.follow_popup();
    }

    /// While the popup of a rare item can be seen, Escape closes only that. The game does not get the key, or it would close
    /// the stash too, and the player wants to look at the next item in it.
    fn follow_popup(&mut self) {
        let is_active = game_is_active();
        let is_open = is_active && panel::is_visible() && !panel::is_editing() && self.shared.lock().popup.is_some();
        let is_back = is_back_with_escape(&mut self.typed, is_active, panel::is_editing(), is_held(VK_ESCAPE), Instant::now());
        if (is_open || is_back) && !self.takes_escape {
            self.takes_escape = unsafe { RegisterHotKey(null_mut(), HOTKEY_ESCAPE as i32, MOD_NOREPEAT, VK_ESCAPE as u32) != 0 };
        }
        if is_open {
            if self.popup_closed.take().is_some() {
                unsafe { KillTimer(self.window, TIMER_ESCAPE) };
            }
        } else if self.takes_escape {
            let closed = *self.popup_closed.get_or_insert_with(Instant::now);
            // Without a timer nobody would look again soon.
            let is_kept = keeps_escape(is_active, is_held(VK_ESCAPE), closed.elapsed())
                && unsafe { SetTimer(self.window, TIMER_ESCAPE, SWEEP_MS, None) } != 0;
            if !is_kept {
                self.release_escape();
            }
        }
    }

    /// The game gets the key again.
    fn release_escape(&mut self) {
        unsafe {
            KillTimer(self.window, TIMER_ESCAPE);
            UnregisterHotKey(null_mut(), HOTKEY_ESCAPE as i32);
        }
        (self.takes_escape, self.popup_closed) = (false, None);
    }

    fn on_escape(&mut self) {
        // The press may have been waiting while something else has closed the popup.
        if game_is_active() {
            self.close_popup();
        }
        self.follow_popup();
        self.prices.forget_keys(); // the inventory is still open
    }

    // ---------- answers beside the cursor ----------

    fn say(&mut self, words: &str, point: Point) {
        self.show_tip(Tip::words(point, words, Instant::now()));
    }

    fn show_tip(&mut self, tip: Tip) {
        self.tip.set(tip);
        unsafe { SetTimer(self.window, TIMER_TIP, TIP_MS, None) };
        self.update_tip();
    }

    fn update_tip(&mut self) {
        if !game_is_active() {
            self.tip.hide();
        } else if self.tip.update(&self.shared, |point, id| self.prices.shows(point, id)) {
            return;
        }
        unsafe { KillTimer(self.window, TIMER_TIP) };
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

    /// `point` is where the mouse was then. The timer sees a click too, but later, when the next item may be there.
    fn on_mouse(&mut self, data: LPARAM, point: Point) {
        let Some(news) = mouse_news(data).filter(|_| self.following && game_is_active()) else { return };
        match news {
            MouseNews::Wheel => self.prices.on_wheel(point),
            MouseNews::Press(button) => self.prices.follow(point, Some(button)),
        }
        self.update_prices(true);
    }

    fn follow_prices(&mut self) {
        let active = game_is_active();
        if active && self.following {
            self.prices.follow(cursor(), None);
        }
        self.update_prices(active);
        if self.following {
            self.rest_on_stack();
        }
    }

    /// The card of a stack in the stash comes without a press when the cursor rests on it.
    fn rest_on_stack(&mut self) {
        let (Some(game), point) = (game_area(), cursor()) else { return };
        let is_free = !self.copying.is_waiting() && !is_over_panel(point);
        let stack = if is_free { self.prices.marks.stack_at(game, point) } else { None };
        if let Some(tip) = self.hover.look(game, stack, self.tip.tip(), Instant::now()) {
            self.show_tip(tip.within(self.prices.marks.cell_at(game, point)));
        }
    }
}

/// Whether the game does not get Escape yet, this long after the popup was closed. The keyboard repeats a key that is held, and
/// the same press would close the stash too.
fn keeps_escape(is_active: bool, is_held: bool, closed_for: Duration) -> bool {
    is_active && is_held && closed_for < LONGEST_ESCAPE
}

/// Whether the game has just got the keyboard back from the panel while Escape is held. The panel hears of the press at once:
/// it leaves the field and closes the popup, and the rest of the same press would go to the game. `typed` is when the player
/// was last seen typing into the panel.
fn is_back_with_escape(typed: &mut Option<Instant>, is_active: bool, is_typing: bool, is_held: bool, now: Instant) -> bool {
    if is_active {
        return typed.take().is_some_and(|typed| keeps_escape(is_active, is_held, now.duration_since(typed)));
    }
    if is_typing {
        *typed = Some(now);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_press_that_closes_the_popup_does_not_close_the_stash_too() {
        let ms = Duration::from_millis;
        // The first repeat comes after a quarter of a second or later.
        assert!([0, 250, 500, 1500].into_iter().all(|after| keeps_escape(true, true, ms(after))));
        assert!(!keeps_escape(true, false, ms(90)), "the next press is for the game");
        assert!(!keeps_escape(false, true, ms(90)), "another program is active");
        assert!(!keeps_escape(true, true, LONGEST_ESCAPE), "the game gets the key back whatever Windows says");
    }

    #[test]
    fn the_press_that_leaves_a_field_of_the_panel_does_not_close_the_stash_either() {
        let begun = Instant::now();
        let at = |ms: u64| begun + Duration::from_millis(ms);
        // The input thread looks when another window gets active, and once a second.
        let typing = |seen: &[u64]| {
            let mut typed = None;
            assert!(!seen.iter().any(|ms| is_back_with_escape(&mut typed, false, true, true, at(*ms))), "the panel needs the key");
            typed
        };
        let is_back = |typed: &mut Option<Instant>, held, ms| is_back_with_escape(typed, true, false, held, at(ms));

        let mut typed = typing(&[0, 1000, 2000]);
        assert!(!is_back_with_escape(&mut typed, false, false, true, at(2990)), "the panel gives the keyboard back just now");
        assert!(is_back(&mut typed, true, 3000));
        assert!(!is_back(&mut typed, true, 3010), "from here on `keeps_escape` tells when it is over");

        let mut typed = typing(&[0]);
        assert!(!is_back(&mut typed, false, 500), "the player has clicked into the game");
        assert!(!is_back(&mut typed, true, 600), "so the next press is for the game");
        assert!(!is_back(&mut typing(&[0]), true, 60_000), "that was long ago, and another program was active since then");
        assert!(!is_back(&mut None, true, 0), "nobody was typing");
    }
}
