//! What is told beside the cursor about something that is exchanged in the game.
//!
//! The tab of the currency has cells of many sizes, so nothing can be framed there, and a stack has two prices. That
//! needs more room than a cell has.

use app::{Entry, State, Status};
use pricing::{Confidence, Price, PriceResult, Stack};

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

/// It has the same lines in every state, so nothing jumps when the price comes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// In English.
    pub name: &'static str,
    /// What trade calls it, which is the name of its picture too.
    pub trade: &'static str,
    pub headline: Headline,
    pub detail: Detail,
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
            bars: 0,
            state: "Looking at the exchange".into(),
            is_failed: false,
            note: Note::Nothing,
        };
        let result = entry.result.as_ref();
        if let Some((result, price)) = result.and_then(|result| Some((result, result.estimate.price.as_ref()?))) {
            return Some(card.priced(result, price, count, state));
        }
        if entry.is_queued() {
            return Some(card);
        }
        if matches!(entry.status, Status::Failed(_)) {
            let state = "The exchange did not answer".into();
            return Some(Self { headline: Headline::Words("Could not be priced"), state, is_failed: true, ..card });
        }
        let stack = result.and_then(|result| result.stack.as_ref());
        let state = stack.map_or("No trades".into(), |(_, stack)| format!("No trades in {}", period(stack)));
        Some(Self { headline: Headline::Words("Nobody exchanges it"), state, ..card })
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
            None if price.ex > 0.0 && price.ex < 0.7 => Detail::ForOne(format!("{:.0}", 1.0 / price.ex)),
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

    #[test]
    fn only_what_is_exchanged_has_a_card() {
        let mut state = State::default();
        assert!(state.add(&item::testing::text("A")));
        assert_eq!(Card::of(&state.entries[0], &state), None);
    }
}
