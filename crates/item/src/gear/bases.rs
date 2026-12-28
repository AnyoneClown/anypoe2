//! The types of things to wear and to hold: what each is called in every language of the client, and its picture.

use super::names::LANGUAGES;
use std::sync::OnceLock;

/// Written by `examples/gear_data.rs`.
const TABLE: &str = include_str!("bases.txt");

pub(super) struct Base {
    category: &'static str,
    pub picture: &'static str,
    /// Empty where only the English one is known.
    pub names: [&'static str; LANGUAGES],
}

fn bases() -> &'static [Base] {
    static BASES: OnceLock<Vec<Base>> = OnceLock::new();
    BASES.get_or_init(|| {
        let base = |line: &'static str| {
            let mut fields = line.split('\t');
            let (category, picture) = (fields.next()?, fields.next()?);
            Some(Base { category, picture, names: std::array::from_fn(|_| fields.next().unwrap_or_default()) })
        };
        TABLE.lines().filter(|line| !line.starts_with('#')).filter_map(base).collect()
    })
}

/// The type that a line names.
pub(super) struct Named {
    pub base: &'static Base,
    /// As the line has it.
    pub name: &'static str,
    /// Another type of the class is called the same in this language, so nobody can tell which of them it is.
    pub is_shared: bool,
}

/// The type that is named in this line. On a magic item the names of its modifiers stand around it.
pub(super) fn named(category: &str, language: usize, line: &str) -> Option<Named> {
    let of_class = || bases().iter().filter(|base| base.category == category);
    // The game shows some types in English whatever its language is.
    let names = |base: &'static Base| [base.names[language], base.names[0]];
    let named = of_class().flat_map(|base| names(base).map(|name| (base, name)));
    // `Expert Bow` has the name of a `Bow` in it.
    let (base, name) = named.filter(|(_, name)| !name.is_empty() && line.contains(name)).max_by_key(|(_, name)| name.len())?;
    let is_shared = of_class().filter(|base| names(base).contains(&name)).count() > 1;
    Some(Named { base, name, is_shared })
}

/// Whether this type is written like that in this language.
pub(super) fn is_called(english: &str, language: usize, line: &str) -> bool {
    bases().iter().any(|base| base.names[0] == english && [base.names[language], base.names[0]].contains(&line))
}

#[cfg(test)]
mod tests {
    use super::super::names::classes;
    use super::*;

    #[test]
    fn every_type_has_a_picture_and_a_class() {
        assert!(bases().len() > 1700);
        for base in bases() {
            assert!(classes().iter().any(|class| class.category == base.category), "{}", base.category);
            // The slash tells it from the names of trade, and it becomes a path on the disk.
            assert!(base.picture.contains('/') && !base.picture.contains(['.', '\\', ':']), "{}", base.picture);
            assert!(!base.names[0].is_empty());
        }
        // Without one the player would see an empty tile.
        let missing: Vec<_> = classes().iter().filter(|class| bases().iter().all(|base| base.category != class.category)).collect();
        assert!(missing.iter().all(|class| matches!(class.category, "weapon.claw" | "weapon.rod")), "{missing:?}");
    }

    #[test]
    fn a_picture_is_found_by_the_name_of_the_type() {
        let picture = |category, language, line| named(category, language, line).map(|named| named.base.picture);
        let sword = Some("Weapons/TwoHandWeapons/TwoHandSwords/Basetypes/2HSword05");
        assert_eq!(picture("weapon.twosword", 0, "Ritual Sword"), sword);
        assert_eq!(picture("weapon.twosword", 1, "Ритуальный меч"), sword);
        assert_eq!(picture("accessory.ring", 0, "Hearty Gold Ring of the Fox"), Some("Rings/Basetypes/GoldRing"));
        assert_eq!((picture("accessory.belt", 0, "Gold Ring"), picture("accessory.ring", 0, "Newest Thing")), (None, None));
    }

    #[test]
    fn a_type_is_told_only_if_no_other_has_its_name() {
        let kind = |category, language, line| {
            let named = named(category, language, line).unwrap_or_else(|| panic!("not found: {line}"));
            (named.base.names[0], named.name, named.is_shared)
        };
        // The Twin Crossbow and the Gemini Crossbow.
        assert!(kind("weapon.crossbow", 4, "Zwillingsarmbrust").2);
        assert_eq!(kind("weapon.crossbow", 0, "Superior Gemini Crossbow"), ("Gemini Crossbow", "Gemini Crossbow", false));
        assert_eq!(kind("accessory.ring", 1, "Ruby Ring"), ("Ruby Ring", "Ruby Ring", false), "in English in a Russian client");
        for base in bases() {
            assert!(!named(base.category, 0, base.names[0]).unwrap().is_shared, "{}", base.names[0]);
        }
    }
}
