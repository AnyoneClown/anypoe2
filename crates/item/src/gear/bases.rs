//! The types of things to wear and to hold: what each is called in every language of the client, and its picture.

use super::names::LANGUAGES;
use std::sync::OnceLock;

/// Written by `examples/gear_data.rs`.
const TABLE: &str = include_str!("bases.txt");

struct Base {
    category: &'static str,
    picture: &'static str,
    /// Empty where only the English one is known.
    names: [&'static str; LANGUAGES],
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

/// The picture of the type that is named in this line. On a magic item the names of its modifiers stand around it.
pub(super) fn picture(category: &str, language: usize, line: &str) -> Option<&'static str> {
    let name = |base: &Base| [base.names[language], base.names[0]].into_iter().find(|name| !name.is_empty()).unwrap_or_default();
    let named = bases().iter().filter(|base| base.category == category && line.contains(name(base)));
    // `Expert Bow` has the name of a `Bow` in it.
    named.max_by_key(|base| name(base).len()).map(|base| base.picture)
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
        let sword = Some("Weapons/TwoHandWeapons/TwoHandSwords/Basetypes/2HSword05");
        assert_eq!(picture("weapon.twosword", 0, "Ritual Sword"), sword);
        assert_eq!(picture("weapon.twosword", 1, "Ритуальный меч"), sword);
        assert_eq!(picture("accessory.ring", 0, "Hearty Gold Ring of the Fox"), Some("Rings/Basetypes/GoldRing"));
        assert_eq!((picture("accessory.belt", 0, "Gold Ring"), picture("accessory.ring", 0, "Newest Thing")), (None, None));
    }
}
