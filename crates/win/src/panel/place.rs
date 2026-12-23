//! Where the panel belongs: beside the inventory, or where the player has dropped it. Nothing here moves it.

use super::{panel, Look, PANEL_WIDTH};
use crate::game::area;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};

/// The left and the upper edge, the width and the height.
pub(super) type Place = (i32, i32, i32, i32);

pub(super) fn panel_width(look: Look) -> i32 {
    let dpi = unsafe { GetDpiForWindow(panel()) };
    (PANEL_WIDTH * look.scale as f32 / 100.0 * dpi as f32 / 96.0).round() as i32
}

/// The scale of the monitor that would have the larger part of the panel in this place.
pub(super) fn dpi_at((x, y, width, height): Place) -> u32 {
    let rect = RECT { left: x, top: y, right: x + width, bottom: y + height };
    let (mut dpi, mut same) = (0, 0);
    unsafe { GetDpiForMonitor(MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
    dpi
}

/// Where the panel belongs. This depends on the scale of the monitor it is on now.
pub(super) fn wanted(game: &RECT, look: Look) -> Place {
    panel_rect(game, panel_width(look), look.free_position)
}

/// The usual place is beside the inventory, which is 370 pixels wide at a height of 600 and grows with
/// the height of the game.
fn usual_x(game: &RECT, width: i32) -> i32 {
    let inventory = (game.bottom - game.top) as f32 * 370.0 / 600.0;
    game.right - (area(game).black_bar() + inventory).round() as i32 - width
}

/// The panel always reaches down to the lower edge of the game, so it gets lower when it is dragged down,
/// but never so low that the listings no longer fit.
fn panel_rect(game: &RECT, width: i32, free_position: Option<[i32; 2]>) -> Place {
    let [x, y] = free_position.unwrap_or([usual_x(game, width), game.top]);
    let inside = |value: i32, from: i32, to: i32| value.clamp(from, to.max(from));
    let y = inside(y, game.top, game.bottom - width * 7 / 5);
    (inside(x, game.left, game.right - width), y, width, game.bottom - y)
}

/// The place to remember for a panel that was dropped here. Next to the upper edge it goes up to it, and
/// next to its usual place back there.
pub(super) fn settle(game: &RECT, width: i32, [x, y]: [i32; 2]) -> Option<[i32; 2]> {
    let snap = width / 20;
    let (x, y, _, _) = panel_rect(game, width, Some([x, if y < game.top + snap { game.top } else { y }]));
    let is_top = y == game.top;
    let is_usual = is_top && (x - usual_x(game, width).max(game.left)).abs() < snap;
    // It stays at the top when the game is at another height the next time.
    (!is_usual).then_some([x, if is_top { i32::MIN } else { y }])
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
    /// A narrow window on a second monitor.
    const SMALL: RECT = RECT { left: -800, top: 100, right: 0, bottom: 700 };

    #[test]
    fn the_panel_stands_beside_the_inventory() {
        assert_eq!(panel_rect(&GAME, 460, None), (794, 0, 460, 1080));
        assert_eq!(panel_rect(&RECT { left: 0, top: 0, right: 2560, bottom: 1440 }, 552, None), (1120, 0, 552, 1440));
        // The game ends 832 pixels before the edge of this screen.
        assert_eq!(panel_rect(&RECT { left: 0, top: 0, right: 5120, bottom: 1440 }, 552, None), (2848, 0, 552, 1440));
        // There is no room beside it here, but the panel stays within the game.
        assert_eq!(panel_rect(&SMALL, 460, None), (-800, 100, 460, 600));
    }

    #[test]
    fn a_panel_moved_by_hand_stays_there_but_within_the_game() {
        let at = |x, y| panel_rect(&GAME, 460, Some([x, y]));
        assert_eq!(at(100, 50), (100, 50, 460, 1030));
        // Never too low for the listings.
        assert_eq!(at(5000, 900), (1460, 436, 460, 644));
        assert_eq!(at(100, i32::MIN), (100, 0, 460, 1080), "at the top");
        assert_eq!(panel_rect(&SMALL, 460, Some([-500, 400])), (-500, 100, 460, 600));
    }

    #[test]
    fn a_panel_dropped_near_its_usual_place_goes_back_there() {
        let drop = |x, y| settle(&GAME, 460, [x, y]);
        for (x, y) in [(794, 0), (780, 20), (816, -300), (772, 22)] {
            assert_eq!(drop(x, y), None, "{x} {y}");
        }
        assert_eq!(drop(794, 60), Some([794, 60]));
        assert_eq!(drop(-50, 5000), Some([0, 436]));
        // At the top it stays at the top, also of a game on the monitor above.
        assert_eq!(drop(130, 22), Some([130, i32::MIN]));
        let above = RECT { left: 0, top: -1080, right: 1920, bottom: 0 };
        assert_eq!(panel_rect(&above, 460, drop(130, 22)), (130, -1080, 460, 1080));
        // What is remembered is where the panel really stands.
        for place in [drop(130, 22), drop(-50, 5000), drop(700, 300)] {
            let (x, y, _, _) = panel_rect(&GAME, 460, place);
            assert_eq!(settle(&GAME, 460, [x, y]), place);
        }
        // Without room for the usual place it is at the left edge.
        assert_eq!(settle(&SMALL, 460, [-790, 110]), None);
        assert_eq!(settle(&SMALL, 460, [-500, 110]), Some([-500, i32::MIN]));
    }
}
