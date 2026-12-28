//! What the game calls the classes of things to wear and to hold, and what it tells about one of them, in every
//! language of its client.

use super::super::text::split_label;
use std::sync::OnceLock;

/// Written by `examples/gear_data.rs`.
const TABLE: &str = include_str!("names.txt");

/// How many languages the client has. The numbers of the languages are those of the columns of the tables.
pub(super) const LANGUAGES: usize = 10;

/// Rings, boots, crossbows.
#[derive(Debug, PartialEq, Eq)]
pub struct GearClass {
    /// What trade calls it: `accessory.ring`.
    pub category: &'static str,
    names: Vec<&'static str>,
}

impl GearClass {
    /// In English, and as the game writes it: `Rings`.
    pub fn name(&self) -> &'static str {
        self.names[0]
    }
}

/// What the lines of the text are about, in the order of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Label {
    Class,
    Level,
    Quality,
    Sockets,
    Physical,
    Elemental,
    Fire,
    Cold,
    Lightning,
    Crit,
    Speed,
    Reload,
    Armour,
    Evasion,
    Shield,
    Ward,
    Block,
    Spirit,
    /// The whole line: "You cannot use this item".
    Unusable,
    /// These are in the headers of the modifiers.
    Implicit,
    Enchant,
    Corruption,
    Prefix,
    Suffix,
    Fractured,
    Desecrated,
    Crafted,
    /// Who can use it: `Level 79, 89 Str`.
    Requires,
    /// The whole line again: nobody can change it any more.
    Mirrored,
    Sanctified,
    TwiceCorrupted,
    Unmodifiable,
    /// In the place of a modifier that nobody has seen yet.
    HiddenPrefix,
    HiddenSuffix,
    /// In the header of a modifier that the Vaal have changed on a unique item.
    Mutated,
}

const LABELS: [Label; 35] = [
    Label::Class,
    Label::Level,
    Label::Quality,
    Label::Sockets,
    Label::Physical,
    Label::Elemental,
    Label::Fire,
    Label::Cold,
    Label::Lightning,
    Label::Crit,
    Label::Speed,
    Label::Reload,
    Label::Armour,
    Label::Evasion,
    Label::Shield,
    Label::Ward,
    Label::Block,
    Label::Spirit,
    Label::Unusable,
    Label::Implicit,
    Label::Enchant,
    Label::Corruption,
    Label::Prefix,
    Label::Suffix,
    Label::Fractured,
    Label::Desecrated,
    Label::Crafted,
    Label::Requires,
    Label::Mirrored,
    Label::Sanctified,
    Label::TwiceCorrupted,
    Label::Unmodifiable,
    Label::HiddenPrefix,
    Label::HiddenSuffix,
    Label::Mutated,
];

struct Names {
    /// In every language, in the order of `LABELS`.
    labels: Vec<Vec<&'static str>>,
    classes: Vec<GearClass>,
}

fn names() -> &'static Names {
    static NAMES: OnceLock<Names> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut all = Names { labels: Vec::new(), classes: Vec::new() };
        for line in TABLE.lines().filter(|line| !line.starts_with('#')) {
            let mut fields = line.split('\t');
            match (fields.next(), fields.next()) {
                (Some("label"), Some(_)) => all.labels.push(fields.collect()),
                (Some("class"), Some(category)) => all.classes.push(GearClass { category, names: fields.collect() }),
                _ => {}
            }
        }
        all
    })
}

#[cfg(test)]
pub(super) fn classes() -> &'static [GearClass] {
    &names().classes
}

/// How the client with this language writes it.
pub(super) fn written(label: Label, language: usize) -> &'static str {
    names().labels[label as usize][language]
}

/// The header of a modifier without its name, and the name. Every language has quotation marks of its own.
pub(super) fn without_name(header: &str) -> (String, &str) {
    let quoted = |(open, close): (char, char)| {
        let (before, rest) = header.split_once(open)?;
        let (name, after) = rest.split_once(close)?;
        Some((format!("{before} {after}"), name.trim()))
    };
    [('"', '"'), ('«', '»'), ('「', '」')].into_iter().find_map(quoted).unwrap_or_else(|| (header.into(), ""))
}

/// What a line of the copied text is about, and the rest of it.
pub(super) fn read(line: &str, language: usize) -> Option<(Label, &str)> {
    let (label, value) = split_label(line)?;
    // `Quality (Life Modifiers)`: that of a ring with a catalyst.
    let label =
        if label.starts_with(written(Label::Quality, language)) { label.split(['(', '（']).next().unwrap_or(label).trim() } else { label };
    LABELS.into_iter().find(|known| written(*known, language) == label).map(|known| (known, value))
}

/// The class of the item with this header, and the language of the client. `None`: it is nothing to wear or to hold.
pub(super) fn class_in(header: &[&str]) -> Option<(&'static GearClass, usize)> {
    header.iter().find_map(|line| {
        let (label, value) = split_label(line)?;
        let language = (0..LANGUAGES).find(|language| written(Label::Class, *language) == label)?;
        Some((names().classes.iter().find(|class| class.names[language] == value)?, language))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_table_is_complete() {
        assert_eq!(names().labels.len(), LABELS.len());
        assert!(names().labels.iter().chain(names().classes.iter().map(|class| &class.names)).all(|names| names.len() == LANGUAGES));
        let class = |category: &str| names().classes.iter().find(|class| class.category == category).unwrap().name();
        assert_eq!((class("accessory.ring"), class("weapon.warstaff")), ("Rings", "Quarterstaves"));
        // The order of the labels in the table is that of the program.
        for (label, english) in
            [(Label::Class, "Item Class"), (Label::Block, "Block chance"), (Label::Corruption, "Corruption Enhancement")]
        {
            assert_eq!(written(label, 0), english);
        }
    }

    #[test]
    fn a_class_is_found_in_every_language() {
        for class in &names().classes {
            for (language, name) in class.names.iter().enumerate() {
                let header = format!("{}: {name}", written(Label::Class, language));
                assert_eq!(class_in(&[&header]), Some((class, language)), "{header}");
            }
        }
        assert_eq!(class_in(&["Item Class: Waystones", "Rarity: Rare"]), None);
        assert_eq!(class_in(&["Rarity: Rare"]), None);
    }

    /// Within one language a label must not mean two things.
    #[test]
    fn labels_are_told_apart() {
        for language in 0..LANGUAGES {
            let all: HashSet<&str> = LABELS.into_iter().map(|label| written(label, language)).collect();
            assert_eq!(all.len(), LABELS.len(), "language {language}");
        }
    }
}
