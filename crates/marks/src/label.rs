//! What is written over a cell.

use super::Area;
use app::{Entry, State, Status};
use pricing::{Confidence, Estimate};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    Sure,
    Unsure,
    Waiting,
    #[default]
    Unknown,
}

/// The price of one item, in the currency it should be listed for, or what is written instead of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Label {
    pub amount: String,
    /// As trade calls it; empty when there is no price.
    pub currency: String,
    pub tone: Tone,
    /// The item has a modifier the player wants to be warned about.
    pub danger: bool,
}

/// The price is a guess, or that of weaker items.
pub(super) fn is_unsure(estimate: &Estimate) -> bool {
    estimate.from_weaker || matches!(estimate.confidence, Confidence::None | Confidence::Low)
}

impl Label {
    fn text(text: &str, tone: Tone) -> Self {
        Self { amount: text.into(), tone, ..Self::default() }
    }

    /// What has gone wrong, where there is no price to speak of.
    pub(super) fn words(text: &str) -> Self {
        Self::text(text, Tone::Unsure)
    }

    pub(super) fn of(entry: &Entry, state: &State) -> Self {
        let priced = entry.result.as_ref().and_then(|r| Some((&r.estimate, r.estimate.price.as_ref()?)));
        let label = match priced {
            Some((estimate, price)) => {
                let unsure = is_unsure(estimate);
                Self {
                    amount: format!("{}{}", if unsure { "~" } else { "" }, price.text()),
                    currency: price.currency.clone(),
                    tone: if unsure { Tone::Unsure } else { Tone::Sure },
                    ..Self::default()
                }
            }
            None if entry.is_queued() => Self::text("…", Tone::Waiting),
            None => Self::text("?", Tone::Unknown),
        };
        // This is known before the price, so the sign is there from the first moment.
        Self { danger: state.settings.dangers(&entry.item).next().is_some(), ..label }
    }

    /// The same where there is room for a few words.
    pub(super) fn in_words(entry: &Entry, state: &State) -> Self {
        let label = Self::of(entry, state);
        let words = match entry.status {
            _ if label.tone != Tone::Unknown => return label,
            Status::Failed(_) => "Could not be priced",
            _ => "No similar listings",
        };
        Self { amount: words.into(), ..label }
    }
}

/// One cell to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub area: Area,
    pub label: Label,
    /// The item has just been clicked.
    pub taken: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pricing::testing::{priced, rates};

    const STONE: &str = "Item Class: Waystones\nRarity: Rare\nA\nWaystone (Tier 15)\n--------\nPack Size: +20%\n--------\n{ Prefix Modifier }\nMonsters are 15% Armoured\n";

    #[test]
    fn a_dangerous_item_is_known_before_its_price() {
        let mut state = State::default();
        assert!(state.add(STONE));
        assert!(!Label::of(&state.entries[0], &state).danger);
        state.settings.warn_mods = ["Monsters are #% Armoured".to_string()].into();
        let label = Label::of(&state.entries[0], &state);
        assert_eq!((label.danger, label.tone), (true, Tone::Waiting));

        state.rates = Some(rates());
        let settings = state.settings.clone();
        let (result, conditions) = priced(&state.entries[0].item, Some(600.0), &settings);
        state.entries[0].set_result(result, conditions, &settings);
        let label = Label::of(&state.entries[0], &state);
        assert_eq!((label.danger, label.currency.is_empty()), (true, false), "the sign stays with the price");
    }
}
