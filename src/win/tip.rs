//! The window with the answer beside the cursor, see [`Tip`]. It belongs to the input thread.

use super::game_area;
use super::layered::Layered;
use crate::app::Shared;
use crate::marks::{Area, Label, Tip};
use crate::pictures::pictures_version;
use crate::settings::ThemeName;
use crate::ui::draw_tip;
use std::time::Instant;
use windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST;

pub(super) struct TipWindow {
    tip: Option<Tip>,
    window: Layered,
    /// What the window shows, so that it is drawn only when something changes.
    drawn: Option<Shown>,
}

/// Where the game is, where the hotkey was pressed, what is written there, and what its look depends on.
type Shown = (Area, (i32, i32), Label, ThemeName, usize);

impl TipWindow {
    pub fn new() -> Self {
        Self { tip: None, window: Layered::new("Waystone Pricer answer"), drawn: None }
    }

    pub fn set(&mut self, tip: Tip) {
        self.tip = Some(tip);
    }

    pub fn hide(&mut self) {
        self.tip = None;
        self.window.hide();
    }

    /// Draws the answer as it is now. The game must be the active window. Returns `false` when there is
    /// nothing to show any more.
    pub fn update(&mut self, shared: &Shared) -> bool {
        let is_shown = self.draw(shared).unwrap_or(false);
        if !is_shown {
            self.hide();
        }
        is_shown
    }

    fn draw(&mut self, shared: &Shared) -> Option<bool> {
        let (tip, game) = (self.tip.as_mut()?, game_area()?);
        let (label, theme) = {
            let state = shared.lock();
            (tip.label(&state, Instant::now())?, state.settings.theme)
        };
        let wanted = (game, tip.point, label, theme, pictures_version());
        if self.drawn.as_ref() != Some(&wanted) {
            let picture = draw_tip(&wanted.2, game.height / 36, theme);
            let area = beside(game, tip.point, (picture.width, picture.height));
            if !self.window.paint(area, |pixels| pixels.copy_from_slice(&picture.pixels)) {
                return None;
            }
            self.drawn = Some(wanted);
        }
        Some(self.window.show(HWND_TOPMOST))
    }
}

/// Below the cursor and to the right of it, like any hint. At the lower edge of the game it is above the
/// cursor, or it would cover the item.
fn beside(game: Area, (x, y): (i32, i32), (width, height): (i32, i32)) -> Area {
    let gap = game.height / 45;
    let (right, bottom) = (game.left + game.width, game.top + game.height);
    let left = (x + gap).min(right - width).max(game.left);
    let below = y + gap;
    let top = if below + height <= bottom { below } else { y - gap - height };
    Area { left, top: top.max(game.top), width, height }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_beside_the_cursor_but_within_the_game() {
        let game = Area { left: 100, top: 50, width: 1920, height: 1080 };
        let at = |x, y| {
            let area = beside(game, (x, y), (200, 30));
            (area.left, area.top)
        };
        assert_eq!(at(500, 400), (524, 424));
        assert_eq!(at(2000, 400), (1820, 424), "at the right edge");
        assert_eq!(at(500, 1120), (524, 1066), "above the cursor");
        assert_eq!(at(500, 1076), (524, 1100), "the last place below it");
        // A window that is smaller than the answer.
        assert_eq!(beside(Area { width: 90, height: 20, ..game }, (110, 60), (200, 30)).left, 100);
    }
}
