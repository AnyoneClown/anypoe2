//! Clicking again and again while a key is held: when the button goes down, when it comes up, and when that is over.
//!
//! The player moves the cursor. Whether a click may be made where it is now is asked at every look, because an item may be
//! left at any moment, and beside it a click would be a step in the world.
//!
//! This is only bookkeeping, like `copying`.

use std::time::{Duration, Instant};

/// From one click to the next one: about ten in a second, always the same.
const PACE: Duration = Duration::from_millis(100);
/// The button stays down for a moment. If it came up at once, the game could miss it, as it does with a key.
const DOWN: Duration = Duration::from_millis(15);

/// What to do now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    Wait,
    /// The button goes down.
    Press,
    /// It comes up again.
    Release,
    /// The key has been released, and the button is up.
    End,
}

#[derive(Default)]
pub struct Clicks {
    /// When the last click began.
    last: Option<Instant>,
    is_down: bool,
    /// Shift has been down since the key was pressed.
    had_shift: bool,
}

impl Clicks {
    /// Whoever clicks with Shift does it only with Shift. Fingers do not leave both keys at the same moment, and without it the
    /// game puts the currency away and the next click takes the item into the hand.
    pub fn may_click(&mut self, shift: bool) -> bool {
        self.had_shift |= shift;
        shift || !self.had_shift
    }

    /// Call it many times a second. `is_held`: the key is still down, and nothing else has ended it. `may_press`: an item may
    /// lie under the cursor, and a click there reaches it.
    pub fn step(&mut self, is_held: bool, may_press: bool, now: Instant) -> Click {
        let since = self.last.map(|last| now.duration_since(last));
        let is_over = |time: Duration| since.is_none_or(|since| since >= time);
        if self.is_down {
            // Wherever the cursor is by now, and whether the key is still held or not.
            self.is_down = !is_over(DOWN);
            return if self.is_down { Click::Wait } else { Click::Release };
        }
        if !is_held {
            return Click::End;
        }
        if !may_press || !is_over(PACE) {
            return Click::Wait;
        }
        (self.last, self.is_down) = (Some(now), true);
        Click::Press
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Container, Layout, Tab};
    use crate::sweep::Cells;
    use crate::testing::FULL_HD;
    use settings::StashTab;

    /// Windows calls about as often as this, in milliseconds.
    const TICK: u64 = 16;

    /// Looks from one time to another, in milliseconds, and returns when something was done and what.
    fn go(clicks: &mut Clicks, start: Instant, (from, to): (u64, u64), is_held: bool, may_press: bool) -> Vec<(u64, Click)> {
        let looks = (from..to).step_by(TICK as usize);
        let steps = looks.map(|ms| (ms, clicks.step(is_held, may_press, start + Duration::from_millis(ms))));
        steps.filter(|(_, step)| *step != Click::Wait).collect()
    }

    #[test]
    fn a_held_key_clicks_about_ten_times_a_second() {
        let steps = go(&mut Clicks::default(), Instant::now(), (0, 10_000), true, true);
        let presses: Vec<u64> = steps.iter().filter(|(_, step)| *step == Click::Press).map(|(ms, _)| *ms).collect();
        assert!((85..=100).contains(&presses.len()), "{}", presses.len());
        assert_eq!(presses[0], 0, "the first one comes at once");
        assert!(presses.windows(2).all(|two| two[1] - two[0] == presses[1]), "the pace never changes: {presses:?}");
        for (i, (ms, step)) in steps.iter().enumerate() {
            assert_eq!(*step, if i % 2 == 0 { Click::Press } else { Click::Release }, "at {ms}");
        }
    }

    #[test]
    fn the_button_comes_up_before_the_end() {
        for held_for in 1..300 {
            let (mut clicks, start) = (Clicks::default(), Instant::now());
            let mut steps = go(&mut clicks, start, (0, held_for), true, true);
            steps.extend(go(&mut clicks, start, (held_for, held_for + 40), false, true));
            let count = |wanted: Click| steps.iter().filter(|(_, step)| *step == wanted).count();
            assert_eq!(count(Click::Press), count(Click::Release), "held for {held_for}");
            let end = steps.iter().position(|(_, step)| *step == Click::End).expect("it has to end");
            assert!(steps[end..].iter().all(|(_, step)| *step == Click::End), "held for {held_for}");
        }
    }

    #[test]
    fn it_waits_beside_the_items_and_goes_on_over_them() {
        let (mut clicks, start) = (Clicks::default(), Instant::now());
        assert_eq!(go(&mut clicks, start, (0, 1), true, true), [(0, Click::Press)]);
        // The cursor has left the item while the button was down.
        assert_eq!(go(&mut clicks, start, (16, 2000), true, false), [(16, Click::Release)]);
        // What was not clicked there is not made up for.
        let steps = go(&mut clicks, start, (2000, 2100), true, true);
        assert_eq!(steps, [(2000, Click::Press), (2016, Click::Release)]);
    }

    #[test]
    fn nothing_is_clicked_after_shift_is_released() {
        let mut clicks = Clicks::default();
        assert!(clicks.may_click(false), "not everybody needs Shift");
        assert!(clicks.may_click(true));
        assert_eq!([false, false, true].map(|shift| clicks.may_click(shift)), [false, false, true]);
    }

    #[test]
    fn a_key_that_is_up_already_clicks_nothing() {
        assert_eq!(Clicks::default().step(false, true, Instant::now()), Click::End);
    }

    #[test]
    fn every_place_for_items_is_clicked_and_the_world_is_not() {
        let kinds = [StashTab::Waystones, StashTab::Normal, StashTab::Quad].map(|kind| Tab::new(kind, false));
        for tab in kinds.into_iter().chain([Tab::SHOP, Tab::GOODS]) {
            let (cells, layout) = (Cells::of(FULL_HD, [tab].into_iter()), Layout::of(FULL_HD, tab));
            for container in [Container::Inventory, Container::Stash] {
                let Some(whole) = layout.grid(container).map(|grid| grid.whole()) else { continue };
                assert!(cells.may_hold((whole.left + whole.width / 2, whole.top + whole.height / 2)), "{tab:?}");
                assert!(cells.may_hold((whole.left + 1, whole.top + whole.height - 2)), "{tab:?}");
            }
            assert!(cells.may_hold((300, 400)), "a stack in a special tab, whichever the player has chosen: {tab:?}");
            for (x, y) in [
                (1000, 500), // the world
                (700, 400),  // the list of the tabs, or the world while the stash is closed
                (1887, 67),  // the cross of the inventory
                (1500, 300), // the equipment
                (960, 1060), // the experience bar
                (120, 1000), // life
                (1800, 1000),
            ] {
                assert!(!cells.may_hold((x, y)), "{x}, {y} with {tab:?}");
            }
        }
    }
}
