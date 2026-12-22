//! What items are compared by.

use super::table::{self, Stat};
use super::PROPS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Measure {
    /// A property of a waystone: the index in `PROPS`.
    Property(usize),
    /// How many maps a tablet is still good for.
    Uses,
    /// A modifier of a tablet: the index in `table::stats`.
    Modifier(usize),
}

/// Values of what items are compared by. As conditions of a search they are the worst that are still
/// good enough, and what is not here does not matter.
pub type Limits = Vec<(Measure, i32)>;

impl Measure {
    pub fn stat(self) -> Option<&'static Stat> {
        match self {
            Self::Modifier(index) => table::stats().get(index),
            _ => None,
        }
    }

    pub fn is_property(self) -> bool {
        matches!(self, Self::Property(_))
    }

    pub fn is_modifier(self) -> bool {
        matches!(self, Self::Modifier(_))
    }

    /// Two characters for the columns.
    pub fn code(self) -> &'static str {
        match self {
            Self::Property(i) => PROPS[i].short,
            Self::Uses => "Uses",
            Self::Modifier(_) => self.stat().map_or("", |s| s.code),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Property(i) => PROPS[i].label,
            Self::Uses => "Uses left",
            Self::Modifier(_) => self.stat().map_or("", |s| s.label),
        }
    }

    pub fn lower_is_better(self) -> bool {
        self.stat().is_some_and(|s| s.lower_is_better)
    }

    /// Either there or not, without a number.
    pub fn is_flag(self) -> bool {
        self.stat().is_some_and(|s| !s.has_value)
    }

    /// Whether `value` is not worse than `limit`.
    pub fn is_within(self, value: i32, limit: i32) -> bool {
        if self.lower_is_better() {
            value <= limit
        } else {
            value >= limit
        }
    }

    /// Two modifiers that do the same count together.
    pub fn add_to(self, measures: &mut Limits, value: i32) {
        match measures.iter_mut().find(|(known, _)| *known == self) {
            Some((_, sum)) if !self.is_flag() => *sum += value,
            Some(_) => {}
            None => measures.push((self, value)),
        }
    }
}
