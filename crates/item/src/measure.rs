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
    /// How many Ascendancy Points a trial gives.
    Points,
    /// A modifier of a tablet: the index in `table::stats`.
    Modifier(usize),
    /// Something that is worn or held has: the index in `gear::traits`. Its values are in hundredths. As a condition it is
    /// the worst that is still good enough.
    Trait(usize),
    /// The same from the other side: hardly anybody wants less of something good, but it is cheaper.
    Far(usize),
    /// It only has to be there, however much of it.
    Present(usize),
}

/// Values of what items are compared by. As conditions of a search they are the worst that are still
/// good enough, and what is not here does not matter.
pub type Limits = Vec<(Measure, i32)>;

/// After the names of trade in a file. None of them has a space in it.
const FAR: &str = " far";
const PRESENT: &str = " any";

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
            Self::Trait(index) | Self::Far(index) | Self::Present(index) => gear::traits().get(index),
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
            Self::Points => "Points",
            Self::Modifier(_) => self.stat().map_or("", |s| s.code),
            Self::Trait(_) | Self::Far(_) | Self::Present(_) => self.label(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Property(i) => PROPS[i].label,
            Self::Uses => "Uses left",
            Self::Points => "Ascendancy Points",
            Self::Modifier(_) => self.stat().map_or("", |s| s.label),
            Self::Trait(_) | Self::Far(_) | Self::Present(_) => self.of_gear().map_or("", |t| t.text.as_str()),
        }
    }

    pub fn lower_is_better(self) -> bool {
        let is_far = matches!(self, Self::Far(_));
        self.stat().is_some_and(|s| s.lower_is_better) || self.of_gear().is_some_and(|t| t.lower_is_better != is_far)
    }

    /// Either there or not, without a number.
    pub fn is_flag(self) -> bool {
        let is_present = matches!(self, Self::Present(_));
        is_present || self.stat().is_some_and(|s| !s.has_value) || self.of_gear().is_some_and(|t| !t.has_value)
    }

    /// What trade calls something that is worn or held has.
    pub fn id(self) -> &'static str {
        self.of_gear().map_or("", |t| t.ids[0].as_str())
    }

    /// What it is called in a file. The numbers of the modifiers here change with every new table, and those of trade
    /// do not.
    pub fn key(self) -> String {
        match self {
            Self::Property(i) => PROPS[i].key.into(),
            Self::Uses => "uses".into(),
            Self::Points => "points".into(),
            Self::Modifier(_) => format!("stat_{}", self.stat().map_or(0, |s| s.ids[0])),
            Self::Trait(_) => self.id().into(),
            Self::Far(_) => format!("{}{FAR}", self.id()),
            Self::Present(_) => format!("{}{PRESENT}", self.id()),
        }
    }

    /// `None`: there is nothing like this any more.
    pub fn from_key(key: &str) -> Option<Self> {
        if let Some(plain) = [Self::Uses, Self::Points].into_iter().find(|measure| measure.key() == key) {
            return Some(plain);
        }
        if let Some(id) = key.strip_prefix("stat_") {
            let id = id.parse().ok()?;
            return table::stats().iter().position(|s| s.ids.contains(&id)).map(Self::Modifier);
        }
        let property = PROPS.iter().position(|p| p.key == key).map(Self::Property);
        let of_gear = || {
            let ends = [(FAR, Self::Far as fn(usize) -> Self), (PRESENT, Self::Present)];
            let end = ends.into_iter().find_map(|(end, measure)| Some((key.strip_suffix(end)?, measure)));
            let (id, measure) = end.unwrap_or((key, Self::Trait));
            gear::place_of(id).map(measure)
        };
        property.or_else(of_gear)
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
        let traits = (0..gear::traits().len()).flat_map(|i| [Measure::Trait(i), Measure::Far(i), Measure::Present(i)]);
        assert!(gear::traits().iter().flat_map(|t| &t.ids).all(|id| !id.contains(' ')));
        for measure in (0..PROPS.len()).map(Measure::Property).chain([Measure::Uses, Measure::Points]).chain(modifiers).chain(traits) {
            assert_eq!(Measure::from_key(&measure.key()), Some(measure), "{}", measure.key());
        }
        assert_eq!((Measure::from_key("stat_1"), Measure::from_key("stat_"), Measure::from_key("luck")), (None, None, None));
    }
}
