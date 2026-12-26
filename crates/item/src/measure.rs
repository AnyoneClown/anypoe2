//! What items are compared by.

use super::gear::{self, Trait};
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
    /// Something that is worn or held has: the index in `gear::traits`. Its values are in hundredths.
    Trait(usize),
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

    /// Only for what is worn or held.
    pub fn of_gear(self) -> Option<&'static Trait> {
        match self {
            Self::Trait(index) => gear::traits().get(index),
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
            Self::Trait(_) => self.label(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Property(i) => PROPS[i].label,
            Self::Uses => "Uses left",
            Self::Modifier(_) => self.stat().map_or("", |s| s.label),
            Self::Trait(_) => self.of_gear().map_or("", |t| t.text.as_str()),
        }
    }

    pub fn lower_is_better(self) -> bool {
        self.stat().is_some_and(|s| s.lower_is_better) || self.of_gear().is_some_and(|t| t.lower_is_better)
    }

    /// Either there or not, without a number.
    pub fn is_flag(self) -> bool {
        self.stat().is_some_and(|s| !s.has_value) || self.of_gear().is_some_and(|t| !t.has_value)
    }

    /// What it is called in a file. The numbers of the modifiers here change with every new table, and those of trade
    /// do not.
    pub fn key(self) -> String {
        match self {
            Self::Property(i) => PROPS[i].key.into(),
            Self::Uses => "uses".into(),
            Self::Modifier(_) => format!("stat_{}", self.stat().map_or(0, |s| s.ids[0])),
            Self::Trait(_) => self.of_gear().map_or(String::new(), |t| t.ids[0].clone()),
        }
    }

    /// `None`: there is nothing like this any more.
    pub fn from_key(key: &str) -> Option<Self> {
        if key == "uses" {
            return Some(Self::Uses);
        }
        if let Some(id) = key.strip_prefix("stat_") {
            let id = id.parse().ok()?;
            return table::stats().iter().position(|s| s.ids.contains(&id)).map(Self::Modifier);
        }
        let property = PROPS.iter().position(|p| p.key == key).map(Self::Property);
        property.or_else(|| gear::place_of(key).map(Self::Trait))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_found_again_by_its_key() {
        let modifiers = (0..table::stats().len()).map(Measure::Modifier);
        let traits = (0..gear::traits().len()).map(Measure::Trait);
        for measure in (0..PROPS.len()).map(Measure::Property).chain([Measure::Uses]).chain(modifiers).chain(traits) {
            assert_eq!(Measure::from_key(&measure.key()), Some(measure), "{}", measure.key());
        }
        assert_eq!((Measure::from_key("stat_1"), Measure::from_key("stat_"), Measure::from_key("luck")), (None, None, None));
    }
}
