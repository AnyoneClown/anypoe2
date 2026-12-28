//! What follows a press on an item: usually its price over it, and sometimes something else.

use super::card::Card;
use super::label::Label;
use super::layout::{apart, Area};
use super::progress::Progress;
use super::total::Total;
use super::tracker::{Placed, SAME_CELL};
use app::{Before, State};
use std::time::{Duration, Instant};

/// Long enough to read a few words.
const READ_TIME: Duration = Duration::from_millis(2500);
/// After this long nobody waits beside the item any more.
const WAIT_TIME: Duration = Duration::from_secs(10);
/// A card has more to read. It goes sooner when the cursor leaves the item whose price stays over it.
const READ_CARD: Duration = Duration::from_millis(4000);
const LOOK_AT_CARD: Duration = Duration::from_secs(20);
/// The sum of the inventory and the experience have the most to read.
const READ_MUCH: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply {
    /// The price is enough, or the sign that it is on its way: over the item, or beside the cursor when
    /// it cannot be there.
    Price,
    /// The player has the price already and wants to know more.
    Details,
    /// The player waits for the price in vain, and the panel tells why.
    Panel,
}

/// The first press on an item asks for its price. Another one asks for more, but only if what the first
/// one has brought was still there: otherwise the player just wants it back.
pub fn reply(before: Before, was_shown: bool, placed: Placed, is_stuck: bool) -> Reply {
    let again = was_shown || placed != Placed::Over;
    match before {
        Before::Answered if again => Reply::Details,
        Before::Waiting if again && is_stuck => Reply::Panel,
        _ => Reply::Price,
    }
}

/// What is drawn beside the cursor.
#[derive(Clone, Debug, PartialEq)]
pub enum Hint {
    Label(Label),
    /// For what is exchanged in the game.
    Card(Card),
    /// For all that is in the inventory.
    Total(Total),
    /// For the experience.
    Progress(Progress),
}

/// A short answer beside the place where the hotkey was pressed. It goes away by itself.
#[derive(Debug)]
pub struct Tip {
    pub point: (i32, i32),
    /// The cell of the item, if it is known. Some are so large that their edge is far from the point.
    cell: Option<Area>,
    /// The price stays over the item, so this is needed only while the cursor is there.
    is_marked: bool,
    about: About,
    ends: Instant,
}

#[derive(Debug)]
enum About {
    Words(Label),
    /// The price of the item with this number, and whether it has been shown already.
    Price(u64, bool),
    /// What these items are worth together, and whether all their prices have been shown already.
    Total(Vec<u64>, bool),
    /// How the experience has grown.
    Progress,
}

impl Tip {
    pub fn words(point: (i32, i32), text: &str, now: Instant) -> Self {
        Self { point, cell: None, is_marked: false, about: About::Words(Label::words(text)), ends: now + READ_TIME }
    }

    /// Something is being looked for, and the answer comes to the same place.
    pub fn waiting(point: (i32, i32), now: Instant) -> Self {
        Self { ends: now + WAIT_TIME, ..Self::words(point, "…", now) }
    }

    /// `is_marked`: the price is over the item too.
    pub fn price(point: (i32, i32), id: u64, is_marked: bool, now: Instant) -> Self {
        Self { point, cell: None, is_marked, about: About::Price(id, false), ends: now + WAIT_TIME }
    }

    /// The same for an item in this cell, see [`Marks::cell_at`](crate::Marks::cell_at).
    pub fn within(self, cell: Option<Area>) -> Self {
        Self { cell, ..self }
    }

    /// What these items are worth together. While some are still being priced, it waits for them.
    pub fn total(point: (i32, i32), items: Vec<u64>, now: Instant) -> Self {
        Self { point, cell: None, is_marked: false, about: About::Total(items, false), ends: now + LOOK_AT_CARD }
    }

    /// How the experience has grown until the last look at it.
    pub fn progress(point: (i32, i32), now: Instant) -> Self {
        Self { point, cell: None, is_marked: false, about: About::Progress, ends: now + READ_MUCH }
    }

    /// The cursor has gone to something else, and the price is still over the item.
    pub fn is_left(&self, game: Area, cursor: (i32, i32)) -> bool {
        let is_in_cell = self.cell.is_some_and(|cell| cell.has(cursor));
        self.is_marked && !is_in_cell && apart(game, self.point, cursor) > SAME_CELL
    }

    /// This is about the item with this number at this place, and its price is over it too.
    pub(super) fn is_of(&self, game: Area, point: (i32, i32), id: u64) -> bool {
        self.marked() == Some(id) && !self.is_left(game, point)
    }

    /// The item whose price has to be over it for as long as this is shown.
    pub fn marked(&self) -> Option<u64> {
        match self.about {
            About::Price(id, _) if self.is_marked => Some(id),
            _ => None,
        }
    }

    /// What to show now. `None` when it is time to go.
    pub fn hint(&mut self, state: &State, now: Instant) -> Option<Hint> {
        let hint = match &mut self.about {
            About::Words(label) => Hint::Label(label.clone()),
            About::Price(id, was_shown) => {
                let entry = state.find(*id)?;
                let card = Card::of(entry, state);
                if entry.has_answer() && !std::mem::replace(was_shown, true) {
                    self.ends = now
                        + match card {
                            Some(_) if self.is_marked => LOOK_AT_CARD,
                            Some(_) => READ_CARD,
                            None => READ_TIME,
                        };
                }
                card.map_or_else(|| Hint::Label(Label::in_words(entry, state)), Hint::Card)
            }
            About::Total(items, was_shown) => {
                let total = Total::of(items, state)?;
                if total.waiting == 0 && !std::mem::replace(was_shown, true) {
                    self.ends = now + READ_MUCH;
                }
                Hint::Total(total)
            }
            About::Progress => Hint::Progress(Progress::of(&state.maps)?),
        };
        (now < self.ends).then_some(hint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::Headline;
    use crate::testing::FULL_HD;
    use app::Status;
    use pricing::testing::{exchanged, priced, rates, text};

    #[test]
    fn only_a_second_press_on_what_is_seen_opens_the_panel() {
        use Before::*;
        use Placed::*;
        for (before, was_shown, placed, is_stuck, wanted) in [
            (New, false, Over, false, Reply::Price),
            (New, false, Over, true, Reply::Price),
            // The price has been hidden, or another tab has been opened since then.
            (Answered, false, Over, false, Reply::Price),
            (Waiting, false, Over, true, Reply::Price),
            (Answered, true, Over, false, Reply::Details),
            // It will be there soon, so there is nothing else to say.
            (Waiting, true, Over, false, Reply::Price),
            (Waiting, true, Over, true, Reply::Panel),
            // Nothing can be over the item.
            (New, false, Nowhere, true, Reply::Price),
            (New, false, WrongTab, false, Reply::Price),
            (Waiting, false, Nowhere, false, Reply::Price),
            (Waiting, false, Nowhere, true, Reply::Panel),
            (Answered, false, WrongTab, false, Reply::Details),
        ] {
            assert_eq!(reply(before, was_shown, placed, is_stuck), wanted, "{before:?} {was_shown} {placed:?} {is_stuck}");
        }
    }

    fn amount(tip: &mut Tip, state: &State, now: Instant) -> Option<String> {
        match tip.hint(state, now)? {
            Hint::Label(label) => Some(label.amount),
            Hint::Card(Card { headline, .. }) | Hint::Total(Total { headline, .. }) => match headline {
                Headline::Worth(worth) => Some(worth.amount),
                Headline::Waiting => Some("…".into()),
                Headline::Words(words) => Some(words.into()),
            },
            Hint::Progress(progress) => Some(progress.headline),
        }
    }

    #[test]
    fn the_sum_of_the_inventory_waits_for_the_last_price() {
        let (mut state, start) = (State::default(), Instant::now());
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        assert!(state.add(&text("A")) && state.add(&text("B")));
        let price = |state: &mut State, i: usize| {
            let settings = state.settings.clone();
            let (result, conditions) = priced(&state.entries[i].item, Some(35.0), &settings);
            state.entries[i].set_result(result, conditions, &settings);
            state.entries[i].status = Status::Done;
        };
        price(&mut state, 0);
        let mut tip = Tip::total((5, 6), vec![1, 2], start);
        assert_eq!(amount(&mut tip, &state, at(15)).as_deref(), Some("35"));
        price(&mut state, 1);
        assert_eq!(amount(&mut tip, &state, at(16)).as_deref(), Some("70"));
        assert!(amount(&mut tip, &state, at(23)).is_some() && amount(&mut tip, &state, at(24)).is_none());
        assert!(!tip.is_left(FULL_HD, (900, 400)) && tip.marked().is_none(), "it is not about the item under the cursor");
        // Nobody looks at it that long.
        state.entries[1].result = None;
        state.entries[1].status = Status::Working;
        let mut tip = Tip::total((5, 6), vec![1, 2], start);
        assert!(amount(&mut tip, &state, at(19)).is_some() && amount(&mut tip, &state, at(20)).is_none());
    }

    #[test]
    fn the_experience_stays_long_enough_to_read_all_of_it() {
        let (mut state, start) = (State::default(), Instant::now());
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        assert_eq!(amount(&mut Tip::progress((5, 6), start), &state, start), None, "nobody has looked at it yet");
        state.maps.look(7, journal::Experience::new(2_958_905_000).unwrap());
        let mut tip = Tip::progress((5, 6), start);
        assert_eq!(amount(&mut tip, &state, at(7)).as_deref(), Some("35.2%"));
        assert_eq!(amount(&mut tip, &state, at(8)), None);
    }

    #[test]
    fn an_answer_beside_the_cursor_goes_away_by_itself() {
        let (mut state, start) = (State::default(), Instant::now());
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut tip = Tip::words((5, 6), "Nothing copied", start);
        assert_eq!(amount(&mut tip, &state, at(2400)).as_deref(), Some("Nothing copied"));
        assert_eq!(amount(&mut tip, &state, at(2500)), None);

        assert!(state.add(&text("A")));
        let amount = |tip: &mut Tip, state: &State, ms: u64| amount(tip, state, at(ms));
        let mut tip = Tip::price((5, 6), 1, false, start);
        assert_eq!(amount(&mut tip, &state, 6000).as_deref(), Some("…"));
        // The price has come, and now there is time to read it.
        let (result, conditions) = priced(&state.entries[0].item, Some(35.0), &state.settings);
        let settings = state.settings.clone();
        state.entries[0].set_result(result, conditions, &settings);
        state.entries[0].status = Status::Done;
        for ms in [9000, 11400] {
            assert_eq!(amount(&mut tip, &state, ms).as_deref(), Some("~35"));
        }
        assert_eq!(amount(&mut tip, &state, 11500), None);
        // There is room to say why there is none.
        state.entries[0].result = None;
        assert_eq!(amount(&mut Tip::price((5, 6), 1, false, start), &state, 0).as_deref(), Some("No similar listings"));
        state.entries[0].status = Status::Failed("trade answered 400".into());
        assert_eq!(amount(&mut Tip::price((5, 6), 1, false, start), &state, 0).as_deref(), Some("Could not be priced"));
        // Nobody waits for it that long.
        state.entries[0].status = Status::Working;
        let mut tip = Tip::price((5, 6), 1, false, start);
        assert_eq!((amount(&mut tip, &state, 9900).as_deref(), amount(&mut tip, &state, 10000)), (Some("…"), None));
        let mut tip = Tip::price((5, 6), 1, false, start);
        state.clear();
        assert_eq!(amount(&mut tip, &state, 0), None, "the item is gone");
    }

    #[test]
    fn a_card_stays_while_the_cursor_is_on_its_stack() {
        let (mut state, start) = (State::default(), Instant::now());
        state.rates = Some(rates());
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        assert!(state.add("Item Class: Omen\nRarity: Currency\nOmen of Chance\n--------\nStack Size: 5/10\n"));
        let settings = state.settings.clone();
        let (result, conditions) = exchanged(&state.entries[0].item, 40.0, 4800.0, &settings);
        state.entries[0].set_result(result, conditions, &settings);
        state.entries[0].status = Status::Done;

        let point = (500, 400);
        let mut tip = Tip::price(point, 1, true, start);
        assert_eq!((amount(&mut tip, &state, at(0)).as_deref(), tip.marked()), (Some("2"), Some(1)));
        assert!(amount(&mut tip, &state, at(19)).is_some() && amount(&mut tip, &state, at(20)).is_none());
        assert!(!tip.is_left(FULL_HD, point) && !tip.is_left(FULL_HD, (520, 420)));
        assert!(tip.is_left(FULL_HD, (560, 400)), "it is on the next stack");
        // Some cells are four times as large as the others, and in any the key may be pressed near an edge.
        let cell = Area { left: 495, top: 395, width: 106, height: 106 };
        let tip = Tip::price(point, 1, true, start).within(Some(cell));
        assert!(!tip.is_left(FULL_HD, (595, 495)) && !tip.is_left(FULL_HD, (520, 380)));
        assert!(tip.is_left(FULL_HD, (610, 495)) && tip.is_left(FULL_HD, (450, 400)));
        // Without a price over the stack this is the only answer, so it does not depend on the cursor.
        let mut tip = Tip::price(point, 1, false, start);
        assert!(amount(&mut tip, &state, at(0)).is_some() && !tip.is_left(FULL_HD, (900, 400)) && tip.marked().is_none());
        assert!(amount(&mut tip, &state, at(3)).is_some() && amount(&mut tip, &state, at(4)).is_none());
    }
}
