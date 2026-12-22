//! What is written over a cell.

use super::Area;
use crate::app::Entry;
use crate::pricing::Confidence;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Sure,
    Unsure,
    Waiting,
    Unknown,
}

/// The price of one item, in the currency it should be listed for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Label {
    pub amount: String,
    /// As trade calls it; empty when there is no price.
    pub currency: String,
    pub tone: Tone,
}

impl Label {
    pub(super) fn of(entry: &Entry) -> Self {
        let priced = entry.result.as_ref().and_then(|r| Some((&r.estimate, r.estimate.price.as_ref()?)));
        let sign = |text: &str, tone| Self { amount: text.into(), currency: String::new(), tone };
        match priced {
            Some((estimate, price)) => {
                let unsure = estimate.from_weaker || matches!(estimate.confidence, Confidence::None | Confidence::Low);
                Self {
                    amount: format!("{}{}", if unsure { "~" } else { "" }, price.amount),
                    currency: price.currency.clone(),
                    tone: if unsure { Tone::Unsure } else { Tone::Sure },
                }
            }
            None if entry.is_queued() => sign("…", Tone::Waiting),
            None => sign("?", Tone::Unknown),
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
