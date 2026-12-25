//! Going over the items with the hotkey held. When the next one is copied is decided by `Sweep` of `marks`.

use super::keys::press_copy;
use super::{Input, SWEEP_MS, TIMER_SWEEP};
use crate::game::{cursor, game_is_active};
use crate::panel;
use crate::prices::is_held;
use marks::{Item, Outcome, Placed, Point, Step, Sweep, Tip};
use settings::hotkey::{Hotkey, ALT, CTRL, SHIFT};
use settings::Command;
use std::time::Instant;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

impl Input {
    /// The hotkey has been pressed on an item. The others follow if it stays down.
    pub(super) fn begin_sweep(&mut self, point: Point, now: Instant) {
        // Shift and Alt are released before anything is copied, and without them the key itself would reach the game
        // for as long as it is held.
        if self.main_hotkey().is_some_and(|hotkey| hotkey.modifiers & (SHIFT | ALT) == 0) {
            self.sweep = Some(Sweep::begin(point, now));
            unsafe { SetTimer(self.window, TIMER_SWEEP, SWEEP_MS, None) };
        }
    }

    /// Does what is to be done now: many times a second, and after every answer of the game.
    pub(super) fn go_over_items(&mut self) {
        let (cursor, is_down) = (cursor(), self.is_main_hotkey_down());
        let cells = self.prices.cells().filter(|_| game_is_active());
        let (Some(cells), Some(sweep)) = (cells, &mut self.sweep) else { return self.end_sweep() };
        if !is_down {
            sweep.release();
        }
        let may_press = cells.may_hold(cursor) && !(panel::is_visible() && panel::is_at(cursor));
        match sweep.step(cursor, may_press, Instant::now(), &cells) {
            Step::Wait => {}
            Step::Press => {
                self.leave_first_press();
                self.follow_prices(); // a click made until now still counts
                unsafe { press_copy() };
                self.prices.forget_keys();
            }
            Step::End => self.end_sweep(),
        }
    }

    /// The clipboard is given back only now: while the game copies one item after another, it would be in its way.
    pub(super) fn end_sweep(&mut self) {
        unsafe { KillTimer(self.window, TIMER_SWEEP) };
        if self.sweep.take().is_some() && !self.copying.is_waiting() {
            self.give_back_clipboard();
        }
    }

    /// The cursor has gone on, so nobody wants to be told any more that nothing lay under the first press.
    fn leave_first_press(&mut self) {
        let Some(copied) = self.copying.finish() else { return };
        for (point, item) in copied.earlier {
            self.put(point, item);
        }
        if let (point, Outcome::Item(item)) = copied.last {
            self.put(point, item);
        }
    }

    /// Only the price is told: a panel that opens or a card beside the cursor would be in the way of the next item.
    pub(super) fn put_swept(&mut self, point: Point, item: Item) {
        let placed = if self.options.price_marks { self.prices.sweep(&self.shared, point, item) } else { Placed::Nowhere };
        self.update_prices(true);
        self.warn_about_tab(placed);
        match item {
            Item::Known(known) if placed != Placed::Over => self.show_tip(Tip::price(point, known.id, false, Instant::now())),
            _ => self.tip.hide(),
        }
    }

    fn main_hotkey(&self) -> Option<Hotkey> {
        self.options.hotkeys[Command::Add as usize]
    }

    fn is_main_hotkey_down(&self) -> bool {
        self.main_hotkey().is_some_and(|hotkey| is_held(hotkey.key as u16) && (hotkey.modifiers & CTRL == 0 || is_held(VK_CONTROL)))
    }
}
