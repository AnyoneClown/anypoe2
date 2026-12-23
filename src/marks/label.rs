//! What is written over a cell.

use super::Area;
use crate::app::{Entry, Status};
use crate::pricing::Confidence;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Sure,
    Unsure,
    Waiting,
    Unknown,
}

/// The price of one item, in the currency it should be listed for, or what is written instead of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Label {
    pub amount: String,
    /// As trade calls it; empty when there is no price.
    pub currency: String,
    pub tone: Tone,
}

impl Label {
    fn text(text: &str, tone: Tone) -> Self {
        Self { amount: text.into(), currency: String::new(), tone }
    }

    /// What has gone wrong, where there is no price to speak of.
    pub(super) fn words(text: &str) -> Self {
        Self::text(text, Tone::Unsure)
    }

    pub(super) fn of(entry: &Entry) -> Self {
        let priced = entry.result.as_ref().and_then(|r| Some((&r.estimate, r.estimate.price.as_ref()?)));
        match priced {
            Some((estimate, price)) => {
                let unsure = estimate.from_weaker || matches!(estimate.confidence, Confidence::None | Confidence::Low);
                Self {
                    amount: format!("{}{}", if unsure { "~" } else { "" }, price.amount),
                    currency: price.currency.clone(),
                    tone: if unsure { Tone::Unsure } else { Tone::Sure },
                }
            }
            None if entry.is_queued() => Self::text("…", Tone::Waiting),
            None => Self::text("?", Tone::Unknown),
        }
    }

    /// The same where there is room for a few words.
    pub(super) fn in_words(entry: &Entry) -> Self {
        let label = Self::of(entry);
        match entry.status {
            _ if label.tone != Tone::Unknown => label,
            Status::Failed(_) => Self::text("Could not be priced", label.tone),
            _ => Self::text("No similar listings", label.tone),
        }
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
