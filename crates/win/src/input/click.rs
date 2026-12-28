//! Clicking for as long as a key is held, while the player moves the cursor. When the button goes down and comes up is
//! decided by `Clicks` of `marks`.

use super::copy::is_over_panel;
use super::keys::PressedButton;
use super::{Input, SWEEP_MS, TIMER_CLICK};
use crate::game::{cursor, game_is_active, is_game_at};
use crate::prices::{is_held, left_button};
use marks::{Click, Clicks, Point};
use settings::Command;
use std::time::Instant;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

/// The key is held. However this goes away, the button comes up with it.
#[derive(Default)]
pub(super) struct Clicking {
    clicks: Clicks,
    button: Option<PressedButton>,
}

impl Input {
    /// The hotkey has been pressed. With Shift it may come a second time while it is held, and that changes nothing.
    pub(super) fn begin_clicks(&mut self) {
        if self.clicking.is_none() {
            self.clicking = Some(Clicking::default());
            unsafe { SetTimer(self.window, TIMER_CLICK, SWEEP_MS, None) };
            self.go_on_clicking();
        }
    }

    /// Does what is to be done now: many times a second.
    pub(super) fn go_on_clicking(&mut self) {
        let is_active = game_is_active();
        if is_active && self.following {
            // Whatever the player has pressed until now is noticed before the state of the keys is asked for here.
            self.prices.follow(cursor(), None);
        }
        // Without the inventory the next click would be a step in the world.
        let key = self.click_key().filter(|key| is_active && is_held(*key) && !self.prices.is_closing(*key));
        let point = cursor();
        let may_press = key.is_some() && self.may_click(point);
        let Some(clicking) = &mut self.clicking else { return };
        let may_press = clicking.clicks.may_click(is_held(VK_SHIFT)) && may_press;
        match clicking.clicks.step(key.is_some(), may_press, Instant::now()) {
            Click::Wait => {}
            Click::Press => {
                clicking.button = Some(PressedButton::press());
                if self.following {
                    self.prices.follow(point, Some(left_button())); // the price there was that of the item before the click
                    self.prices.on_held_click(point);
                }
            }
            Click::Release => clicking.button = None,
            Click::End => self.end_clicks(),
        }
    }

    pub(super) fn end_clicks(&mut self) {
        if self.clicking.take().is_some() {
            unsafe { KillTimer(self.window, TIMER_CLICK) };
        }
    }

    /// An item may lie here, the game would get the click, and the player is not using the mouse themself.
    fn may_click(&self, point: Point) -> bool {
        self.prices.cells().is_some_and(|cells| cells.may_click(point))
            && !is_over_panel(point)
            && is_game_at(point)
            && ![VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(is_held)
    }

    /// Shift may be released before the key itself, so only this one counts.
    fn click_key(&self) -> Option<u16> {
        self.options.hotkeys[Command::Click as usize].map(|hotkey| hotkey.key as u16)
    }
}
