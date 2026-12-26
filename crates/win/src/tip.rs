//! The window with the answer beside the cursor, see [`Tip`]. It belongs to the input thread.

use super::game::{cursor, game_area};
use super::layered::Layered;
use app::Shared;
use marks::{Area, Hint, Tip};
use paint::{draw_card, draw_progress, draw_tip, draw_total};
use pictures::pictures_version;
use settings::ThemeName;
use std::time::Instant;
use windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST;

pub(super) struct TipWindow {
    tip: Option<Tip>,
    window: Layered,
    /// What the window shows, so that it is drawn only when something changes.
    drawn: Option<Shown>,
}

/// Where the game is, where the hotkey was pressed, what is written there, and what its look depends on.
type Shown = (Area, (i32, i32), Hint, ThemeName, usize);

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

    pub fn tip(&self) -> Option<&Tip> {
        self.tip.as_ref()
    }

    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    /// Draws the answer as it is now. The game must be the active window. `is_marked` tells whether the price of an item
    /// is over it now. Returns `false` when there is nothing to show any more.
    pub fn update(&mut self, shared: &Shared, is_marked: impl Fn((i32, i32), u64) -> bool) -> bool {
        let is_shown = self.draw(shared, is_marked).unwrap_or(false);
        if !is_shown {
            self.hide();
        }
        is_shown
    }

    fn draw(&mut self, shared: &Shared, is_marked: impl Fn((i32, i32), u64) -> bool) -> Option<bool> {
        let (tip, game) = (self.tip.as_mut()?, game_area()?);
        // The cursor has left the item, or the item is not there any more.
        if tip.is_left(game, cursor()) || tip.marked().is_some_and(|id| !is_marked(tip.point, id)) {
            return None;
        }
        let (hint, theme) = {
            let state = shared.lock();
            (tip.hint(&state, Instant::now())?, state.settings.theme)
        };
        let wanted = (game, tip.point, hint, theme, pictures_version());
        if self.drawn.as_ref() != Some(&wanted) {
            let picture = match &wanted.2 {
                Hint::Label(label) => draw_tip(label, game.height / 36, theme),
                Hint::Card(card) => draw_card(card, game.height, theme),
                Hint::Total(total) => draw_total(total, game.height, theme),
                Hint::Progress(progress) => draw_progress(progress, game.height, theme),
            };
            let area = beside(game, tip.point, (picture.width, picture.height), picture.margin);
            if !self.window.paint(area, |pixels| pixels.copy_from_slice(&picture.pixels)) {
                return None;
            }
            self.drawn = Some(wanted);
        }
        Some(self.window.show(HWND_TOPMOST))
    }
}

/// Below the cursor and to the right of it, like any hint. At the lower edge of the game it is above the
/// cursor, or it would cover the item. The margin is only a shadow, so it does not count for the distance.
fn beside(game: Area, (x, y): (i32, i32), (width, height): (i32, i32), margin: i32) -> Area {
    let gap = game.height / 45 - margin;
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
            let area = beside(game, (x, y), (200, 30), 0);
            (area.left, area.top)
        };
        assert_eq!(at(500, 400), (524, 424));
        assert_eq!(at(2000, 400), (1820, 424), "at the right edge");
        assert_eq!(at(500, 1120), (524, 1066), "above the cursor");
        assert_eq!(at(500, 1076), (524, 1100), "the last place below it");
        // A shadow around the answer does not move it away.
        assert_eq!(beside(game, (500, 400), (224, 54), 12).left + 12, 524);
        // A window that is smaller than the answer.
        assert_eq!(beside(Area { width: 90, height: 20, ..game }, (110, 60), (200, 30), 0).left, 100);
    }
}
