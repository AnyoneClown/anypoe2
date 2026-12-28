//! Copying the item under the cursor: from the press of the hotkey to the answer the player gets. Which
//! answer of the game belongs to which press is decided by `Copying` of `marks`.

use super::keys::press_copy;
use super::{Input, TIMER_COPY};
use crate::game::{cursor, find_game, game_area, game_is_active};
use crate::{clipboard, panel};
use app::Before;
use item::Class;
use marks::{reply, Answer, Item, Known, Outcome, Placed, Point, Reply, Sweep, Tip};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, HWND};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, KillTimer, SetTimer};

impl Input {
    /// The press of the hotkey is one Ctrl+C, and more of them follow only if it stays down. The answer arrives later
    /// as a change of the clipboard, so the next press does not have to wait for it.
    pub(super) fn copy_item(&mut self) {
        let is_first = !self.copying.is_waiting() && self.sweep.is_none();
        if is_first {
            self.kept.keep(self.window, self.options.restore_clipboard);
        }
        let (point, now) = (cursor(), Instant::now());
        // The game may still take the last item for the one under the cursor, but the player does not point at any.
        if is_over_panel(point) {
            if is_first {
                self.begin_sweep(Sweep::beside(point, now));
            }
            if is_first && self.sweep.is_none() {
                self.kept.forget();
            }
            return;
        }
        if let Some((point, at)) = self.sweep.as_ref().and_then(Sweep::unanswered) {
            self.copying.press(point, at); // its answer may come now, and must not be taken for that to this press
        }
        self.tip.hide(); // it was about the previous press
        self.stop_looking();
        self.adds_up = false;
        self.dismissed = false;
        self.was_hidden = self.prices.marks.is_hidden();
        self.prices.marks.on_press();
        self.copying.press(point, now);
        self.begin_sweep(Sweep::begin(point, now));
        unsafe { press_copy() };
        self.wait_for_answers();
    }

    pub(super) fn on_clipboard(&mut self) {
        // What other programs copy is none of our business.
        let (number, at, cursor) = (clipboard::sequence(), Instant::now(), cursor());
        let is_pressed = self.copying.is_waiting();
        if !is_pressed && !self.sweep.as_ref().is_some_and(Sweep::is_waiting) || self.kept.is_back() {
            return;
        }
        if !is_pressed && self.is_copied_by_hand() {
            return self.leave_clipboard();
        }
        let item = self.read_item(is_pressed);
        self.kept.lose();
        if is_pressed {
            if let Some(sweep) = &mut self.sweep {
                // If the game copies it once more, it is nothing for a held key: see `read_item`.
                let is_gear = matches!(item, Item::Known(known) if known.class == Class::Gear);
                sweep.skip(if is_gear { Item::Other } else { item });
            }
            self.copying.answer(Answer { number, item, at });
            self.shared.changed();
            return self.wait_for_answers();
        }
        self.shared.changed();
        let cells = self.prices.cells();
        let place = self.sweep.as_mut().zip(cells).and_then(|(sweep, cells)| sweep.answer(item, cursor, at, &cells));
        if let Some(point) = place {
            self.put_swept(point, item);
        }
        self.go_over_items();
    }

    /// Puts the item on the clipboard into the list, if it can be priced. `is_aimed`: the player has pressed the key on it,
    /// and not only come over it.
    fn read_item(&mut self, is_aimed: bool) -> Item {
        match clipboard::read(self.window, Duration::from_millis(300)) {
            None => Item::Unread,
            // The player would have to choose something for each of them, and nobody has asked for that.
            Some(text) if !is_aimed && item::parse(&text).is_some_and(|item| item.gear().is_some()) => Item::Other,
            Some(text) => {
                let mut state = self.shared.lock();
                state.game_problem = None; // the game does accept the keys
                self.added = state.take(&text);
                match self.added.and_then(|added| state.find(added.id)) {
                    Some(entry) => Item::Known(Known::of(entry)),
                    None => Item::Other,
                }
            }
        }
    }

    /// The game may still answer, or everything is known already.
    fn wait_for_answers(&mut self) {
        match self.copying.patience().as_millis() as u32 {
            0 => self.finish_copying(),
            ms => drop(unsafe { SetTimer(self.window, TIMER_COPY, ms, None) }),
        }
    }

    pub(super) fn finish_copying(&mut self) {
        unsafe { KillTimer(self.window, TIMER_COPY) };
        let Some(copied) = self.copying.finish() else { return };
        for (point, item) in copied.earlier {
            self.put(point, item);
        }
        let (point, outcome) = copied.last;
        let (was_shown, placed) = match outcome {
            Outcome::Item(item) => self.put(point, item),
            Outcome::Unclear | Outcome::Nothing => (false, Placed::Nowhere),
        };
        if self.dismissed {
            self.prices.marks.set_hidden(true); // they are over their items when they are shown again
        }
        let active = game_is_active();
        self.update_prices(active);
        // Nobody waits for an answer in another program, or after having hidden everything.
        if active && !self.dismissed {
            self.answer(point, outcome, was_shown && !self.was_hidden, placed);
            if self.adds_up {
                self.add_up_inventory();
            }
        }
        self.adds_up = false;
        if self.sweep.is_none() {
            self.give_back_clipboard();
        }
    }

    pub(super) fn give_back_clipboard(&mut self) {
        // An item that was on the clipboard before is not worth restoring.
        self.kept.give_back(|text| item::parse(text).is_none());
        if self.sweep.is_none() {
            self.kept.forget();
        }
    }

    /// Returns whether its price was over it already, and where it is now.
    pub(super) fn put(&mut self, point: Point, item: Item) -> (bool, Placed) {
        if self.options.price_marks {
            self.prices.put(&self.shared, point, item)
        } else {
            (false, Placed::Nowhere)
        }
    }

    /// Tells the player what has come of the last press, unless the price over the item does. The player may
    /// have seen its price over it before, and it is where `placed` says now.
    fn answer(&mut self, point: Point, outcome: Outcome, was_shown: bool, placed: Placed) {
        let known = match outcome {
            Outcome::Item(Item::Known(known)) => known,
            Outcome::Nothing if find_game().is_some_and(runs_as_administrator) => {
                self.shared.lock().game_problem = Some(
                    "The game runs as administrator. So it accepts no key presses from Waystone Pricer: start the game \
                     without administrator rights, or run Waystone Pricer as administrator too."
                        .into(),
                );
                self.shared.changed();
                self.say("The game runs as administrator", point);
                return self.show_panel();
            }
            Outcome::Nothing => return self.say("Nothing copied", point),
            Outcome::Unclear => return self.say("Too fast, press again", point),
            Outcome::Item(Item::Other) => return self.say("Nothing that can be priced", point),
            Outcome::Item(Item::Unread) => return self.say("The clipboard is busy, press again", point),
        };
        if known.class == Class::Gear {
            // Its popup asks what a similar one must have, and tells what such ones cost.
            let is_hidden = !panel::is_visible();
            self.shared.lock().open_popup(known.id, is_hidden);
            self.shared.changed();
            self.show_panel();
            if panel::is_editing() {
                self.say("Save or cancel in the panel to choose", point);
            }
            return;
        }
        // The player has gone on to something else.
        self.close_popup();
        self.warn_about_tab(placed);
        // Over a stack there is room only for the price of all of it, and the card tells what one is worth.
        let is_marked = placed == Placed::Over;
        if !is_marked || known.class == Class::Good {
            // In the stash it is the same card that comes when the cursor rests on the stack.
            let stack = game_area().and_then(|game| self.prices.marks.stack_at(game, point));
            let at = stack.map_or(point, |(middle, _)| middle);
            let cell = game_area().and_then(|game| self.prices.marks.cell_at(game, point));
            self.show_tip(Tip::price(at, known.id, is_marked, Instant::now()).within(cell));
        }
        let before = self.added.filter(|added| added.id == known.id).map_or(Before::New, |added| added.before);
        let is_stuck = self.shared.lock().is_stuck();
        match reply(before, was_shown, placed, is_stuck) {
            Reply::Price => {}
            Reply::Details => {
                self.shared.show_details(true);
                self.shared.changed();
                self.show_panel();
                // Beside the cursor the price itself says more.
                if panel::is_editing() && placed == Placed::Over {
                    self.say("Save or cancel in the panel to see more", point);
                }
            }
            Reply::Panel => self.show_panel(),
        }
    }

    pub(super) fn warn_about_tab(&mut self, placed: Placed) {
        if placed == Placed::WrongTab && !self.warned_about_tab {
            // Nobody can read it while the panel is hidden.
            self.warned_about_tab = panel::is_visible();
            self.shared.lock().notify(
                "No price on the item: see Settings, Panel. If this is your stash, choose the right kind of its tab there. \
                 In the shop, begin with an item that has a price.",
            );
            self.shared.changed();
        }
    }
}

/// Nothing that lies under the panel can be pointed at.
pub(super) fn is_over_panel(point: Point) -> bool {
    panel::is_visible() && panel::is_at(point)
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
