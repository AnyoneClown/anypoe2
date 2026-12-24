//! What all the waystones and tablets in the inventory are worth together, as it is told beside the cursor.
//!
//! The inventory itself cannot be read: every item in it has to be copied with a press of its own, because one press may be
//! only one action in the game. So this adds up what has been priced there, and asks neither the game nor trade for anything.

use super::card::{Headline, Worth};
use super::label::{is_unsure, Tone};
use app::{plural, Entry, State};
use item::Class;
use pricing::Price;

/// All of one kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sum {
    /// How many there are: `12 waystones`.
    pub what: String,
    pub worth: Headline,
}

/// It has the same lines in every state, so nothing jumps while the prices come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Total {
    pub headline: Headline,
    /// The same in another currency.
    pub same: Option<Worth>,
    pub waystones: Sum,
    pub tablets: Sum,
    /// How many are still being priced for the first time.
    pub waiting: usize,
    /// Whether that is everything.
    pub state: String,
    pub tone: Tone,
    /// What else is worth knowing, or nothing.
    pub note: String,
}

/// Together in Exalted Orbs. `None` when nothing has a price.
fn together(entries: &[&Entry]) -> Option<f64> {
    entries.iter().filter_map(|entry| entry.price_ex()).reduce(|sum, ex| sum + ex)
}

fn is_waiting(entry: &&&Entry) -> bool {
    !entry.has_answer()
}

impl Total {
    /// `items` are the numbers of the entries. The same one may lie there more than once. `None` when none of them is in
    /// the list any more.
    pub(super) fn of(items: &[u64], state: &State) -> Option<Self> {
        let all: Vec<&Entry> = items.iter().filter_map(|id| state.find(*id)).collect();
        if all.is_empty() {
            return None;
        }
        let rates = state.rates.unwrap_or_default();
        let price = |ex: f64| Price::exchanged(ex, &rates, &state.settings);
        let headline = |entries: &[&Entry], none| match together(entries) {
            Some(ex) => Headline::Worth(Worth::of(&price(ex))),
            None if entries.iter().any(|entry| is_waiting(&entry)) => Headline::Waiting,
            None => Headline::Words(none),
        };
        let kind = |class: Class| {
            let entries: Vec<&Entry> = all.iter().copied().filter(|entry| entry.item.class() == class).collect();
            match entries.len() {
                0 => Sum { what: format!("No {}s", class.noun()), worth: Headline::Words("") },
                count => Sum { what: plural(count, class.noun()), worth: headline(&entries, "?") },
            }
        };
        let waiting = all.iter().filter(is_waiting).count();
        let missing = all.iter().filter(|entry| entry.has_answer() && entry.price_ex().is_none()).count();
        let guesses = all.iter().filter_map(|entry| entry.result.as_ref()).filter(|r| r.estimate.price.is_some() && is_unsure(&r.estimate));
        let without = format!("{missing} without a price");
        let (state, tone, note) = match (waiting, missing) {
            (0, 0) => ("All are priced".into(), Tone::Sure, String::new()),
            (0, _) => (without, Tone::Unsure, String::new()),
            (_, 0) => (format!("{waiting} still to come"), Tone::Waiting, String::new()),
            _ => (format!("{waiting} still to come"), Tone::Waiting, without),
        };
        let note = match guesses.count() {
            _ if !note.is_empty() => note,
            0 => note,
            1 => "1 is a guess".into(),
            count => format!("{count} are guesses"),
        };
        Some(Self {
            headline: headline(&all, "No prices were found"),
            same: together(&all).and_then(|ex| price(ex).other(&rates)).map(|other| Worth::of(&other)),
            waystones: kind(Class::Waystone),
            tablets: kind(Class::Tablet),
            waiting,
            state,
            tone,
            note,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app::Status;
    use item::testing::text;
    use pricing::testing::{priced, rates};

    const TABLET: &str = "Item Class: Tablet\nRarity: Normal\nBreach Tablet\n--------\n10 uses remaining\n";

    /// Two waystones and a tablet, and nothing has a price yet.
    fn state() -> State {
        let mut state = State::default();
        state.rates = Some(rates());
        for text in [text("A"), text("B"), TABLET.into()] {
            assert!(state.add(&text), "{text}");
        }
        state
    }

    /// The item with this number costs so many Exalted Orbs, or nothing like it is for sale.
    fn price(state: &mut State, id: u64, ex: Option<f64>) {
        let settings = state.settings.clone();
        let entry = state.entries.iter_mut().find(|entry| entry.id == id).unwrap();
        let (result, conditions) = priced(&entry.item, ex, &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
    }

    fn worth(amount: &str, currency: &str) -> Headline {
        Headline::Worth(Worth { amount: amount.into(), currency: currency.into() })
    }

    #[test]
    fn a_total_is_that_of_both_kinds_and_of_each() {
        let mut state = state();
        [(1, 450.0), (2, 150.0), (3, 90.0)].into_iter().for_each(|(id, ex)| price(&mut state, id, Some(ex)));
        let ex: Vec<f64> = (1..=3).map(|id| state.find(id).unwrap().price_ex().unwrap()).collect();
        let total = Total::of(&[1, 2, 3], &state).unwrap();
        let wanted = |ex: f64| Headline::Worth(Worth::of(&Price::exchanged(ex, &rates(), &state.settings)));
        assert_eq!(total.headline, wanted(ex.iter().sum()));
        assert_eq!(total.same, Some(Worth { amount: format!("{:.0}", ex.iter().sum::<f64>()), currency: "exalted".into() }));
        assert_eq!(total.waystones, Sum { what: "2 waystones".into(), worth: wanted(ex[0] + ex[1]) });
        assert_eq!(total.tablets, Sum { what: "1 tablet".into(), worth: wanted(ex[2]) });
        assert_eq!((total.waiting, total.state.as_str(), total.tone), (0, "All are priced", Tone::Sure));
        assert_eq!(total.note, "3 are guesses", "there was only one listing for each");
        // Two that read the same are one entry, and both count.
        assert_eq!(Total::of(&[1, 1], &state).unwrap().headline, wanted(2.0 * ex[0]));
    }

    #[test]
    fn a_total_tells_what_it_is_still_without() {
        let mut state = state();
        let total = Total::of(&[1, 2, 3], &state).unwrap();
        assert_eq!((total.headline, total.same, total.state.as_str()), (Headline::Waiting, None, "3 still to come"));
        assert_eq!(total.tablets.worth, Headline::Waiting);

        price(&mut state, 1, Some(35.0));
        price(&mut state, 3, None);
        let total = Total::of(&[1, 2, 3], &state).unwrap();
        assert_eq!((total.headline, &total.waystones.worth), (worth("35", "exalted"), &worth("35", "exalted")));
        assert_eq!((total.state.as_str(), total.note.as_str()), ("1 still to come", "1 without a price"));
        assert_eq!(total.tablets.worth, Headline::Words("?"));

        price(&mut state, 2, None);
        let total = Total::of(&[1, 2, 3], &state).unwrap();
        assert_eq!((total.state.as_str(), total.tone), ("2 without a price", Tone::Unsure));
        let total = Total::of(&[2], &state).unwrap();
        assert_eq!((total.headline, total.tablets.what.as_str()), (Headline::Words("No prices were found"), "No tablets"));
    }

    #[test]
    fn an_older_price_counts_while_a_new_one_is_looked_for() {
        let mut state = state();
        price(&mut state, 1, Some(35.0));
        state.entries.iter_mut().for_each(|entry| entry.status = Status::Pending);
        let total = Total::of(&[1], &state).unwrap();
        assert_eq!((total.headline, total.waiting), (worth("35", "exalted"), 0));
    }

    #[test]
    fn what_is_not_in_the_list_any_more_does_not_count() {
        let mut state = state();
        price(&mut state, 1, Some(35.0));
        price(&mut state, 2, Some(60.0));
        state.remove(2);
        assert_eq!(Total::of(&[1, 2], &state).unwrap().headline, worth("35", "exalted"));
        state.remove(1);
        assert_eq!(Total::of(&[1, 2], &state), None);
    }
}
