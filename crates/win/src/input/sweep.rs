//! Going over the items with the hotkey held. When the next one is copied is decided by `Sweep` of `marks`.

use super::copy::is_over_panel;
use super::keys::press_copy;
use super::{Input, SWEEP_MS, TIMER_SWEEP};
use crate::game::{cursor, game_is_active};
use crate::prices::is_held;
use marks::{Item, Outcome, Placed, Point, Step, Sweep, Tip};
use settings::hotkey::{Hotkey, ALT, CTRL, SHIFT};
use settings::Command;
use std::time::Instant;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

impl Input {
    /// The hotkey has been pressed on an item. The others follow if it stays down.
    pub(super) fn begin_sweep(&mut self, sweep: Sweep) {
        // Shift and Alt are released before anything is copied, and without them the key itself would reach the game
        // for as long as it is held.
        if self.main_hotkey().is_some_and(|hotkey| hotkey.modifiers & (SHIFT | ALT) == 0) {
            self.sweep = Some(sweep);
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
        let may_press = cells.may_hold(cursor) && !is_over_panel(cursor);
        let step = sweep.step(cursor, may_press, Instant::now(), &cells);
        if self.is_copied_by_hand() {
            return self.leave_clipboard();
        }
        match step {
            Step::Wait => {}
            Step::Listen => self.give_back_clipboard(),
            Step::Press => {
                self.leave_first_press();
                self.follow_prices(); // a click made until now still counts
                self.prices.marks.on_press();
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

    /// After the release the player may press Ctrl+C in the game. What comes then is no answer to the last press.
    pub(super) fn is_copied_by_hand(&self) -> bool {
        self.sweep.as_ref().is_some_and(Sweep::is_released) && is_held(VK_CONTROL) && is_held(b'C' as u16)
    }

    /// What is on the clipboard, or is about to be, belongs to the player.
    pub(super) fn leave_clipboard(&mut self) {
        self.kept.forget();
        self.end_sweep();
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

    /// Only the price is told: a panel that opens or a card beside the cursor would be in the way of the next item. The card
    /// of a stack comes when the cursor rests on it, see `rest_on_stack`.
    pub(super) fn put_swept(&mut self, point: Point, item: Item) {
        let placed = if self.options.price_marks { self.prices.sweep(&self.shared, point, item) } else { Placed::Nowhere };
        self.update_prices(true);
        self.warn_about_tab(placed);
        match item {
            Item::Known(known) if placed != Placed::Over => self.show_tip(Tip::price(point, known.id, false, Instant::now())),
            // Where the cells are not known, the same stack is copied once more when the cursor moves a little.
            Item::Known(known) if self.tip.tip().and_then(Tip::marked) == Some(known.id) => {}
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
