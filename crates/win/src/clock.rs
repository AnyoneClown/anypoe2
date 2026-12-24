//! The window with the clock of the map. It belongs to the input thread.

use super::layered::Layered;
use app::Shared;
use marks::{Area, Clock, Point};
use paint::draw_clock;
use settings::ThemeName;
use windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST;

/// Below the character and above the place where the game tells the experience: there is neither an inventory nor a stash,
/// and the life of a boss is at the other end.
const FROM_BELOW: i32 = 130;
/// What the game tells about the experience is never behind it.
const KEPT_FREE: i32 = 65;

pub(super) struct ClockWindow {
    window: Layered,
    /// What the window shows, so that it is drawn only when something changes.
    drawn: Option<Shown>,
}

/// Where the game is, where in it the clock is, what it says, and how it looks.
type Shown = (Area, Option<[i32; 2]>, Clock, ThemeName);

impl ClockWindow {
    pub fn new() -> Self {
        Self { window: Layered::new("Waystone Pricer clock"), drawn: None }
    }

    pub fn hide(&mut self) {
        self.window.hide();
    }

    /// Shows how late it is, if the player wants to know it. Returns whether they do.
    pub fn update(&mut self, shared: &Shared, game: Area) -> bool {
        let wanted = {
            let state = shared.lock();
            let settings = &state.settings;
            settings.clock.then(|| (game, settings.clock_place, Clock::of(&state.maps), settings.theme))
        };
        let Some(wanted) = wanted else {
            self.hide();
            return false;
        };
        if self.drawn.as_ref() != Some(&wanted) {
            let picture = draw_clock(&wanted.2, game.height, wanted.3);
            let area = around(game, wanted.1, (picture.width, picture.height), picture.margin);
            let is_done = self.window.paint(area, |pixels| pixels.copy_from_slice(&picture.pixels));
            self.drawn = is_done.then_some(wanted);
        }
        self.window.show(HWND_TOPMOST);
        true
    }
}

/// This point as it is kept in the settings, so that it is the same one in a game of another size.
pub(super) fn place_of(game: Area, (x, y): Point) -> [i32; 2] {
    let part = |pixels: i32| (pixels as f32 * 1000.0 / game.height.max(1) as f32).round() as i32;
    [part(x - game.left), part(y - game.top)]
}

/// With its middle at this place, but within the game. The margin is only a shadow and may stick out.
fn around(game: Area, place: Option<[i32; 2]>, (width, height): (i32, i32), margin: i32) -> Area {
    let pixels = |part: i32| (part as f32 * game.height as f32 / 1000.0).round() as i32;
    let (x, y) = place.map_or((game.width / 2, game.height - pixels(FROM_BELOW)), |[x, y]| (pixels(x), pixels(y)));
    let within = |middle: i32, size: i32, room: i32| (middle - size / 2).min(room - size + margin).max(-margin);
    Area {
        left: game.left + within(x, width, game.width),
        top: game.top + within(y, height, game.height - pixels(KEPT_FREE)),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_stays_where_the_player_has_put_it() {
        let game = Area { left: 100, top: 50, width: 2560, height: 1440 };
        let middle = |game: Area, place| {
            let area = around(game, place, (180, 84), 16);
            (area.left + 90, area.top + 42)
        };
        let place = place_of(game, (700, 482));
        assert_eq!((place, middle(game, Some(place))), ([417, 300], (700, 482)));
        // In a smaller window it is at the same place of the picture.
        assert_eq!(middle(Area { left: 0, top: 0, width: 1920, height: 1080 }, Some(place)), (450, 324));
        assert_eq!(middle(game, None), (100 + 1280, 50 + 1440 - 187));
        // Not behind an edge: only the shadow is.
        assert_eq!(around(game, Some([0, 0]), (180, 84), 16), Area { left: 84, top: 34, width: 180, height: 84 });
        let corner = around(game, Some([1778, 1000]), (180, 84), 16);
        assert_eq!((corner.left + 180, corner.top + 84), (2660 + 16, 1490 - 94 + 16));
    }
}
