//! The card of a stack in the stash comes back when the cursor rests on it: only its price hangs there, and nothing has to
//! be copied to tell the rest.

use crate::copying::Point;
use crate::layout::Area;
use crate::reply::Tip;
use std::time::{Duration, Instant};

/// The cursor does not only cross the stack on its way to another one.
const RESTED: Duration = Duration::from_millis(150);

#[derive(Debug, Default)]
pub struct Hover {
    /// Which stack is under the cursor, where its price hangs, and since when the cursor is there.
    on: Option<(Point, u64, Instant)>,
    /// Its card has been there since then. When it has gone by itself, it does not come again.
    is_told: bool,
}

impl Hover {
    /// `stack` is under the cursor now, see [`Marks::stack_at`](crate::Marks::stack_at), and `tip` is beside it. Returns
    /// what has to take its place.
    pub fn look(&mut self, game: Area, stack: Option<(Point, u64)>, tip: Option<&Tip>, now: Instant) -> Option<Tip> {
        if self.on.map(|(point, id, _)| (point, id)) != stack {
            *self = Self { on: stack.map(|(point, id)| (point, id, now)), is_told: false };
        }
        let (point, id, since) = self.on?;
        if tip.is_some_and(|tip| tip.is_of(game, point, id)) {
            self.is_told = true;
        }
        // An answer that is only there for a moment is read first.
        let is_answer = tip.is_some_and(|tip| tip.marked().is_none());
        if self.is_told || is_answer || now.duration_since(since) < RESTED {
            return None;
        }
        self.is_told = true;
        Some(Tip::price(point, id, true, now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FULL_HD;

    const HERE: Point = (120, 300);
    const THERE: Point = (175, 300);

    /// What is shown at these moments, in milliseconds, while this is under the cursor.
    struct Screen {
        hover: Hover,
        tip: Option<Tip>,
        start: Instant,
    }

    impl Screen {
        fn new(tip: impl Fn(Instant) -> Option<Tip>) -> Self {
            let start = Instant::now();
            Self { hover: Hover::default(), tip: tip(start), start }
        }

        fn at(&mut self, ms: u64, stack: Option<(Point, u64)>) -> Option<u64> {
            let new = self.hover.look(FULL_HD, stack, self.tip.as_ref(), self.start + Duration::from_millis(ms));
            self.tip = new.or(self.tip.take());
            self.tip.as_ref()?.marked()
        }
    }

    #[test]
    fn a_card_comes_when_the_cursor_rests_on_a_stack() {
        let mut screen = Screen::new(|_| None);
        assert_eq!((screen.at(0, Some((HERE, 1))), screen.at(140, Some((HERE, 1)))), (None, None));
        assert_eq!(screen.at(150, Some((HERE, 1))), Some(1));
        assert_eq!(screen.tip.as_ref().unwrap().point, HERE);
        // It goes with the cursor to the next stack, and not to one that is only crossed.
        assert_eq!((screen.at(200, Some((THERE, 2))), screen.at(300, None)), (Some(1), Some(1)));
        assert_eq!((screen.at(400, Some((THERE, 2))), screen.at(560, Some((THERE, 2)))), (Some(1), Some(2)));
    }

    #[test]
    fn a_card_that_has_gone_by_itself_does_not_come_again_at_once() {
        let mut screen = Screen::new(|_| None);
        screen.at(0, Some((HERE, 1)));
        assert_eq!(screen.at(200, Some((HERE, 1))), Some(1));
        screen.tip = None;
        assert_eq!(screen.at(20_200, Some((HERE, 1))), None);
        assert_eq!((screen.at(20_300, None), screen.at(20_400, Some((HERE, 1)))), (None, None));
        assert_eq!(screen.at(20_600, Some((HERE, 1))), Some(1), "the cursor was away");
    }

    #[test]
    fn the_answer_to_a_press_is_left_alone() {
        // The card is there already, and later it goes by itself.
        let mut screen = Screen::new(|now| Some(Tip::price((125, 310), 1, true, now)));
        assert_eq!((screen.at(0, Some((HERE, 1))), screen.at(900, Some((HERE, 1)))), (Some(1), Some(1)));
        assert_eq!(screen.tip.as_ref().unwrap().point, (125, 310), "it is still the same one");
        screen.tip = None;
        assert_eq!(screen.at(1000, Some((HERE, 1))), None);
        // A few words come first, and then the card.
        let mut screen = Screen::new(|now| Some(Tip::words(HERE, "Too fast, press again", now)));
        assert_eq!((screen.at(0, Some((HERE, 1))), screen.at(900, Some((HERE, 1)))), (None, None));
        screen.tip = None;
        assert_eq!(screen.at(2500, Some((HERE, 1))), Some(1));
    }

    #[test]
    fn two_equal_stacks_have_a_card_each() {
        let far = (400, 620);
        let mut screen = Screen::new(|_| None);
        screen.at(0, Some((HERE, 1)));
        assert_eq!(screen.at(200, Some((HERE, 1))), Some(1));
        screen.at(300, Some((far, 1)));
        assert_eq!(screen.at(500, Some((far, 1))), Some(1));
        assert_eq!(screen.tip.as_ref().unwrap().point, far);
    }
}
