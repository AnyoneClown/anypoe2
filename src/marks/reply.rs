//! What follows a press on an item: usually its price over it, and sometimes something else.

use super::label::{Label, Tone};
use super::tracker::Placed;
use crate::app::{Before, State};
use std::time::{Duration, Instant};

/// Long enough to read a few words.
const READ_TIME: Duration = Duration::from_millis(2500);
/// After this long nobody waits beside the item any more.
const WAIT_TIME: Duration = Duration::from_secs(10);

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

/// A short answer beside the place where the hotkey was pressed. It goes away by itself.
#[derive(Debug)]
pub struct Tip {
    pub point: (i32, i32),
    about: About,
    ends: Instant,
}

#[derive(Debug)]
enum About {
    Words(Label),
    /// The price of the item with this number, and whether it has been shown already.
    Price(u64, bool),
}

impl Tip {
    pub fn words(point: (i32, i32), text: &str, now: Instant) -> Self {
        Self { point, about: About::Words(Label::words(text)), ends: now + READ_TIME }
    }

    pub fn price(point: (i32, i32), id: u64, now: Instant) -> Self {
        Self { point, about: About::Price(id, false), ends: now + WAIT_TIME }
    }

    /// What to write now. `None` when it is time to go.
    pub fn label(&mut self, state: &State, now: Instant) -> Option<Label> {
        let label = match &mut self.about {
            About::Words(label) => label.clone(),
            About::Price(id, was_shown) => {
                let label = Label::in_words(state.find(*id)?);
                if label.tone != Tone::Waiting && !std::mem::replace(was_shown, true) {
                    self.ends = now + READ_TIME;
                }
                label
            }
        };
        (now < self.ends).then_some(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Status;
    use crate::pricing::testing::priced;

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

    #[test]
    fn an_answer_beside_the_cursor_goes_away_by_itself() {
        let (mut state, start) = (State::default(), Instant::now());
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut tip = Tip::words((5, 6), "Nothing copied", start);
        assert_eq!(tip.label(&state, at(2400)).unwrap().amount, "Nothing copied");
        assert_eq!(tip.label(&state, at(2500)), None);

        assert!(state.add("Item Class: Waystones\nRarity: Rare\nA\nWaystone (Tier 15)\n--------\nPack Size: +20%\n"));
        let amount = |tip: &mut Tip, state: &State, ms: u64| tip.label(state, at(ms)).map(|label| label.amount);
        let mut tip = Tip::price((5, 6), 1, start);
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
        assert_eq!(amount(&mut Tip::price((5, 6), 1, start), &state, 0).as_deref(), Some("No similar listings"));
        state.entries[0].status = Status::Failed("trade answered 400".into());
        assert_eq!(amount(&mut Tip::price((5, 6), 1, start), &state, 0).as_deref(), Some("Could not be priced"));
        // Nobody waits for it that long.
        state.entries[0].status = Status::Working;
        let mut tip = Tip::price((5, 6), 1, start);
        assert_eq!((amount(&mut tip, &state, 9900).as_deref(), amount(&mut tip, &state, 10000)), (Some("…"), None));
        let mut tip = Tip::price((5, 6), 1, start);
        state.clear();
        assert_eq!(amount(&mut tip, &state, 0), None, "the item is gone");
    }
}
