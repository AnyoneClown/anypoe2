//! What is told beside the cursor about something that is exchanged in the game.
//!
//! The tab of the currency has cells of many sizes, so nothing can be framed there, and a stack has two prices. That
//! needs more room than a cell has.

use app::{Entry, State, Status};
use pricing::{digits, Confidence, Past, Price, PriceResult, Stack};

/// So much of a currency, by its name on trade.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Worth {
    pub amount: String,
    pub currency: String,
}

impl Worth {
    pub(super) fn of(price: &Price) -> Self {
        Self { amount: price.text(), currency: price.currency.clone() }
    }
}

/// The line that is read first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Headline {
    /// What the whole stack is worth.
    Worth(Worth),
    /// Nothing is known yet.
    Waiting,
    /// Why there is no price.
    Words(&'static str),
}

/// The line below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    /// So many of them, and what one is worth.
    Each(u32, Worth),
    /// The price of a single one in another currency.
    Same(Worth),
    /// So many of them are worth one Exalted Orb, because one is worth next to nothing.
    ForOne(String),
    /// How many there are, while nothing else is known.
    Count(u32),
}

/// What stands at the right end of the last line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Nothing,
    /// It brings the most in this currency.
    Best(&'static str),
    /// How little the price is based on.
    Few(String),
}

/// How the price of one has changed in the last days.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chart {
    /// The price itself is not known yet.
    Nothing,
    /// Why there is nothing to see.
    Words(&'static str),
    Course(Course),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Course {
    /// How long ago it begins.
    pub days: String,
    /// By how much the price has risen or fallen since then.
    pub change: String,
    /// Between which prices it was, such as "1.5 – 2.7".
    pub range: Worth,
    /// From 0 for the lowest price to 1000 for the highest one, always the same time apart. The last one is the price
    /// now. `None`: too few were exchanged to tell.
    pub heights: Vec<Option<u16>>,
}

impl Course {
    fn of(past: &Past, is_guess: bool) -> Self {
        let days = past.days();
        let change = match past.change().map(f64::round) {
            // From a few trades a change would only be luck.
            None => "few trades".into(),
            _ if is_guess || past.is_sparse() => "few trades".into(),
            Some(0.0) => "no change".into(),
            Some(change) if change > 0.0 => format!("+{change}%"),
            Some(change) => format!("−{}%", -change),
        };
        let (low, high) = past.range();
        let currency = past.currency.as_str();
        let range = match (digits(low), digits(high)) {
            (low, high) if low == high => Worth { amount: high, currency: currency.into() },
            (low, high) => Worth { amount: format!("{low} – {high}"), currency: currency.into() },
        };
        // A price that has never changed is in the middle.
        let height = |point: f64| if high > low { ((point - low) / (high - low) * 1000.0).round() as u16 } else { 500 };
        let heights = past.line().into_iter().map(|point| point.map(height)).collect();
        Self { days: if days == 1 { "1 day".into() } else { format!("{days} days") }, change, range, heights }
    }
}

/// It has the same lines in every state, so nothing jumps when the price comes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// In English.
    pub name: &'static str,
    /// What trade calls it, which is the name of its picture too.
    pub trade: &'static str,
    pub headline: Headline,
    pub detail: Detail,
    pub chart: Chart,
    /// How sure the price is, from 1 to 3. Without a price it is 0.
    pub bars: u8,
    pub state: String,
    pub is_failed: bool,
    pub note: Note,
}

/// For how long the exchange was looked at.
fn period(stack: &Stack) -> String {
    if stack.hours <= 1 {
        "the last hour".into()
    } else {
        format!("{} hours", stack.hours)
    }
}

fn chart(result: &PriceResult, place: usize, state: &State) -> Chart {
    let Some(history) = state.history() else {
        return Chart::Words(if state.history_failed { "The history did not load" } else { "The history is on its way" });
    };
    let past = result.past(place, history, &state.rates.unwrap_or_default(), &state.settings);
    match past.filter(|past| !past.is_empty()) {
        Some(past) => Chart::Course(Course::of(&past, result.estimate.confidence <= Confidence::Low)),
        None => Chart::Words("Too few trades for a chart"),
    }
}

impl Card {
    /// `None` for what is not exchanged.
    pub(super) fn of(entry: &Entry, state: &State) -> Option<Self> {
        let good = entry.item.good()?;
        let (what, count) = (good.what(), good.count);
        let card = Self {
            name: what.name,
            trade: what.trade,
            headline: Headline::Waiting,
            detail: Detail::Count(count),
            chart: Chart::Nothing,
            bars: 0,
            state: "Looking at the exchange".into(),
            is_failed: false,
            note: Note::Nothing,
        };
        let result = entry.result.as_ref();
        if let Some((result, price)) = result.and_then(|result| Some((result, result.estimate.price.as_ref()?))) {
            let chart = chart(result, good.place, state);
            return Some(Self { chart, ..card.priced(result, price, count, state) });
        }
        if entry.is_queued() {
            return Some(card);
        }
        if matches!(entry.status, Status::Failed(_)) {
            let state = "The exchange did not answer".into();
            return Some(Self { headline: Headline::Words("Could not be priced"), state, is_failed: true, ..card });
        }
        let stack = result.and_then(|result| result.stack.as_ref());
        let words = stack.map_or("No trades".into(), |(_, stack)| format!("No trades in {}", period(stack)));
        let chart = result.map_or(Chart::Nothing, |result| chart(result, good.place, state));
        Some(Self { headline: Headline::Words("Nobody exchanges it"), chart, state: words, ..card })
    }

    fn priced(self, result: &PriceResult, price: &Price, count: u32, state: &State) -> Self {
        let rates = state.rates.unwrap_or_default();
        let confidence = result.estimate.confidence;
        let is_guess = matches!(confidence, Confidence::None | Confidence::Low);
        let mut worth = Worth::of(price);
        if is_guess {
            worth.amount.insert(0, '~');
        }
        let detail = match result.one(&rates, &state.settings).filter(|_| count > 1) {
            Some(one) => Detail::Each(count, Worth::of(&one)),
            // At least two of them, or this would say that one is worth a whole orb.
            None if price.ex > 0.0 && 1.0 / price.ex >= 1.5 => Detail::ForOne(format!("{:.0}", 1.0 / price.ex)),
            None => price.other(&rates).map_or(Detail::Count(count), |other| Detail::Same(Worth::of(&other))),
        };
        let note = match &result.stack {
            Some((_, stack)) if is_guess => Note::Few(format!("{:.0} traded in {}", stack.traded.amount(), period(stack))),
            Some((_, stack)) => stack.best(&rates).map_or(Note::Nothing, |(currency, _)| Note::Best(currency)),
            None => Note::Nothing,
        };
        Self { headline: Headline::Worth(worth), detail, bars: confidence as u8, state: confidence.word().into(), note, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pricing::testing::{exchanged, rates};
    use std::sync::Arc;
    use trade::{unix_now, Goods, History};

    fn stack(count: u32) -> State {
        let mut state = State::default();
        state.rates = Some(rates());
        assert!(state.add(&format!("Item Class: Omen\nRarity: Currency\nOmen of Chance\n--------\nStack Size: {count}/10\n")));
        state
    }

    /// What the card says about so many things, after so many others were exchanged for so many Exalted Orbs.
    fn priced(count: u32, given: f64, got: f64) -> Card {
        let mut state = stack(count);
        let settings = state.settings.clone();
        let (result, conditions) = exchanged(&state.entries[0].item, given, got, &settings);
        state.entries[0].set_result(result, conditions, &settings);
        state.entries[0].status = Status::Done;
        Card::of(&state.entries[0], &state).unwrap()
    }

    fn worth(amount: &str, currency: &str) -> Worth {
        Worth { amount: amount.into(), currency: currency.into() }
    }

    #[test]
    fn a_card_tells_what_the_stack_and_one_of_it_are_worth() {
        let card = priced(5, 60.0, 7200.0);
        assert_eq!((card.name, card.trade), ("Omen of Chance", "omen-of-chance"));
        assert_eq!(card.headline, Headline::Worth(worth("2", "divine")));
        assert_eq!(card.detail, Detail::Each(5, worth("120", "exalted")));
        assert_eq!((card.bars, card.state.as_str(), card.note), (3, "Reliable", Note::Nothing));
    }

    #[test]
    fn a_single_thing_has_its_price_in_another_currency_too() {
        let below = |ex: f64| priced(1, 60.0, 60.0 * ex).detail;
        assert_eq!(below(120.0), Detail::Same(worth("0.4", "divine")));
        assert_eq!(below(600.0), Detail::Same(worth("600", "exalted")));
        assert_eq!(below(0.05), Detail::ForOne("20".into()));
        assert_eq!((below(0.6), below(0.68)), (Detail::ForOne("2".into()), Detail::Count(1)));
        assert_eq!(below(1.0), Detail::Count(1), "next to nothing in Divine Orbs");
    }

    #[test]
    fn a_price_from_a_few_trades_says_so() {
        let card = priced(5, 3.0, 24.0);
        assert_eq!((card.headline, card.bars), (Headline::Worth(worth("~40", "exalted")), 1));
        assert_eq!((card.state.as_str(), card.note), ("Rough guess", Note::Few("3 traded in the last hour".into())));
    }

    #[test]
    fn a_card_without_a_price_tells_why() {
        let mut state = stack(4);
        let card = Card::of(&state.entries[0], &state).unwrap();
        assert_eq!((card.headline, card.detail, card.is_failed), (Headline::Waiting, Detail::Count(4), false));
        state.entries[0].status = Status::Failed("no connection".into());
        let card = Card::of(&state.entries[0], &state).unwrap();
        assert_eq!((card.headline, card.detail, card.is_failed), (Headline::Words("Could not be priced"), Detail::Count(4), true));

        let card = priced(4, 0.0, 0.0);
        assert_eq!((card.headline, card.bars), (Headline::Words("Nobody exchanges it"), 0));
        assert_eq!((card.state.as_str(), card.is_failed), ("No trades in the last hour", false));
    }

    /// The card of five things that are worth 120 ex now, after others were exchanged for so many Exalted Orbs in every
    /// hour of the last days, the oldest first.
    fn with_past(state: &mut State, given: f64, prices: impl Fn(usize) -> f64) -> Chart {
        let place = state.entries[0].item.good().unwrap().place;
        let (now, mut history) = (unix_now(), History::new(&state.settings.league));
        let missing: Vec<i64> = history.missing(now).collect();
        for (i, hour) in missing.into_iter().rev().enumerate() {
            history.add(hour, rates(), Goods::fixed(&[(place, given, given * prices(i))]), now);
        }
        state.learn_history(Arc::new(history));
        Card::of(&state.entries[0], state).unwrap().chart
    }

    fn priced_state(given: f64) -> State {
        let mut state = stack(5);
        let settings = state.settings.clone();
        let (result, conditions) = exchanged(&state.entries[0].item, given, given * 120.0, &settings);
        state.entries[0].set_result(result, conditions, &settings);
        state.entries[0].status = Status::Done;
        state
    }

    #[test]
    fn a_card_shows_how_the_price_has_changed() {
        let mut state = priced_state(60.0);
        let course = |chart| match chart {
            Chart::Course(course) => course,
            other => panic!("{other:?}"),
        };
        let risen = course(with_past(&mut state, 20.0, |i| if i < 21 { 80.0 } else { 100.0 }));
        assert_eq!((risen.days.as_str(), risen.change.as_str(), risen.range), ("7 days", "+50%", worth("80 – 120", "exalted")));
        assert_eq!((risen.heights.len(), risen.heights[0], risen.heights[41], risen.heights[42]), (43, Some(0), Some(500), Some(1000)));
        assert_eq!(course(with_past(&mut state, 20.0, |_| 480.0)).change, "−75%");
        let same = course(with_past(&mut state, 20.0, |_| 120.0));
        assert_eq!((same.change.as_str(), same.range, same.heights[0]), ("no change", worth("120", "exalted"), Some(500)));
        // From a guess nobody can tell how much it has changed.
        let mut state = priced_state(3.0);
        assert_eq!(course(with_past(&mut state, 20.0, |_| 80.0)).change, "few trades");
        assert_eq!(with_past(&mut state, 2.0, |_| 80.0), Chart::Words("Too few trades for a chart"));
    }

    #[test]
    fn a_card_tells_why_there_is_no_chart() {
        let state = stack(4);
        let chart = |state: &State| Card::of(&state.entries[0], state).unwrap().chart;
        assert_eq!(chart(&state), Chart::Nothing, "the price comes first");
        let mut state = priced_state(60.0);
        assert_eq!(chart(&state), Chart::Words("The history is on its way"));
        state.history_failed = true;
        assert_eq!(chart(&state), Chart::Words("The history did not load"));
        with_past(&mut state, 20.0, |_| 80.0);
        assert!(matches!(chart(&state), Chart::Course(_)));
        // The next league has a history of its own.
        state.settings.league = "Next".into();
        assert!(matches!(chart(&state), Chart::Words(_)));
    }

    #[test]
    fn only_what_is_exchanged_has_a_card() {
        let mut state = State::default();
        assert!(state.add(&item::testing::text("A")));
        assert_eq!(Card::of(&state.entries[0], &state), None);
    }
}
