//! The names of unique items in every language of the client, and what differs from one to another of the same name.

use super::bases;
use super::names::LANGUAGES;
use std::sync::OnceLock;

/// Written by `examples/unique_data.rs`.
const TABLE: &str = include_str!("uniques.txt");
/// In the place of the numbers: whatever does not say otherwise is the same on all of them.
const SAME: &str = "=";

#[derive(Debug, PartialEq)]
pub struct Unique {
    /// The first one is English, and trade knows only that. Empty where only the English one is known.
    names: [&'static str; LANGUAGES],
    /// In English. The same one can have several, such as `Garment` and `Runeforged Garment`.
    types: Vec<&'static str>,
    pub(super) picture: Option<&'static str>,
    /// The numbers on trade of what every one of them has, if the rest differs from one to another without a range that
    /// would tell so: `Megalomaniac` allocates other passive skills every time.
    fixed: Option<Vec<u32>>,
}

/// What is known about the name of a unique item.
#[derive(Clone, Debug, PartialEq)]
pub enum Naming {
    Known(&'static Unique),
    /// It is newer than the table, but the English client writes it like trade.
    New(String),
    /// Nobody has identified the item, or the name is new and in another language.
    Unknown,
}

impl Unique {
    pub fn name(&self) -> &'static str {
        self.names[0]
    }

    /// The modifiers that every one of them has, if the others are chosen from many.
    pub(super) fn fixed(&self) -> Option<&[u32]> {
        self.fixed.as_deref()
    }

    /// The type that this line names.
    fn written_type(&self, language: usize, line: &str) -> Option<&'static str> {
        self.types.iter().copied().find(|kind| *kind == line || bases::is_called(kind, language, line))
    }

    /// Its type in English. `kind` is the one that was found without the name: none where several types are called the same.
    pub(super) fn type_of(&self, language: usize, line: &str, kind: Option<&'static str>) -> Option<&'static str> {
        let only = || self.types.first().copied().filter(|_| self.types.len() == 1);
        self.written_type(language, line).or(kind).or_else(only)
    }
}

fn uniques() -> &'static [Unique] {
    static UNIQUES: OnceLock<Vec<Unique>> = OnceLock::new();
    UNIQUES.get_or_init(|| {
        let unique = |line: &'static str| {
            let mut fields = line.split('\t');
            let (types, picture, fixed) = (fields.next()?, fields.next()?, fields.next()?);
            Some(Unique {
                types: types.split('|').collect(),
                picture: Some(picture).filter(|picture| !picture.is_empty()),
                fixed: (fixed != SAME).then(|| fixed.split(' ').filter_map(|number| number.parse().ok()).collect()),
                names: std::array::from_fn(|_| fields.next().unwrap_or_default()),
            })
        };
        TABLE.lines().filter(|line| !line.starts_with('#')).filter_map(unique).collect()
    })
}

/// The type that this line names, for one that no other item has: that of the timeless jewels. An unidentified one tells nothing
/// but its type.
pub(super) fn type_called(line: &str) -> Option<&'static str> {
    uniques().iter().flat_map(|unique| &unique.types).copied().find(|kind| *kind == line)
}

/// The unique item with this name and this line below it.
pub(super) fn named(language: usize, name: &str, line: &str) -> Naming {
    // The game shows some names in English whatever its language is.
    let all: Vec<&Unique> = uniques().iter().filter(|unique| unique.names[language] == name || unique.names[0] == name).collect();
    // In some languages two of them have the same name.
    let by_type = || all.iter().find(|unique| unique.written_type(language, line).is_some());
    match all.as_slice() {
        [] if language == 0 => Naming::New(name.into()),
        [only] => Naming::Known(only),
        _ => by_type().map_or(Naming::Unknown, |unique| Naming::Known(unique)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn found(language: usize, name: &str, line: &str) -> Option<&'static str> {
        match named(language, name, line) {
            Naming::Known(unique) => Some(unique.name()),
            _ => None,
        }
    }

    #[test]
    fn every_unique_item_has_a_name_and_a_type() {
        assert!(uniques().len() > 450, "{}", uniques().len());
        let mut seen = HashSet::new();
        for unique in uniques() {
            assert!(!unique.name().is_empty() && seen.insert(unique.name()), "{}", unique.name());
            assert!(!unique.types.is_empty() && unique.types.iter().all(|kind| !kind.is_empty()), "{}", unique.name());
            assert!(unique.picture.is_none_or(|picture| picture.contains('/') && !picture.contains(['.', '\\', ':'])), "{unique:?}");
            // Whatever was copied, the item is found again.
            for (language, name) in unique.names.iter().enumerate().filter(|(_, name)| !name.is_empty()) {
                assert_eq!(found(language, name, unique.types[0]), Some(unique.name()), "language {language}: {name}");
            }
        }
    }

    #[test]
    fn a_name_is_found_in_every_language() {
        for (language, name) in [(0, "Headhunter"), (4, "Kopfjäger"), (0, "Mageblood")] {
            assert!(found(language, name, "").is_some(), "language {language}: {name}");
        }
        // In English in another client, and the other way round.
        assert_eq!((found(1, "Headhunter", ""), found(0, "Kopfjäger", "")), (Some("Headhunter"), None));
        assert_eq!((named(0, "Newest Thing", ""), named(4, "Neuestes Ding", "")), (Naming::New("Newest Thing".into()), Naming::Unknown));
    }

    /// The German client calls a bow and a spear the same.
    #[test]
    fn the_same_name_is_told_apart_by_the_type() {
        let name = "Spaltzunge";
        assert_eq!((found(4, name, "Zealot Bow"), found(4, name, "Forked Spear")), (Some("Slivertongue"), Some("Tangletongue")));
        assert_eq!(found(4, name, "Newest Bow"), None);
    }

    #[test]
    fn the_type_is_told_as_exactly_as_it_can_be() {
        let kind = |name: &str, language: usize, line: &str, kind: Option<&'static str>| {
            let Naming::Known(unique) = named(language, name, line) else { panic!("{name}") };
            unique.type_of(language, line, kind)
        };
        assert_eq!(kind("Tabula Rasa", 0, "Runeforged Garment", Some("Garment")), Some("Runeforged Garment"));
        assert_eq!(kind("Tabula Rasa", 0, "Garment", Some("Garment")), Some("Garment"));
        // No rare item has this type, so it is not among the others.
        assert_eq!(kind("Heroic Tragedy", 4, "Immerwährendes Juwel", None), Some("Timeless Jewel"));
        assert_eq!((kind("Headhunter", 0, "New Belt", Some("New Belt")), kind("Tabula Rasa", 0, "?", None)), (Some("New Belt"), None));
    }
}
