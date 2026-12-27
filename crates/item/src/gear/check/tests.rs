//! The checks against those of Exiled Exchange 2.

use super::super::super::{parse, Item};
use super::super::digits;
use super::*;
use std::collections::BTreeMap;

const ITEMS: &str = include_str!("../../../tests/gear_items.txt");
const CHECKS: &str = include_str!("../../../tests/gear_checks.txt");

/// The parts of such a file by their names.
fn parts(file: &'static str) -> BTreeMap<&'static str, &'static str> {
    file.split("=== ").skip(1).map(|part| part.split_once('\n').unwrap()).map(|(name, text)| (name.trim(), text)).collect()
}

fn item(name: &str) -> Item {
    parse(parts(ITEMS)[name]).unwrap_or_else(|| panic!("{name} is not an item"))
}

/// A check in words, as in the file.
fn told(check: &Check) -> Vec<String> {
    let mark = |is_on: bool| if is_on { "+" } else { "-" };
    let chip = |chip: &Chip| {
        let value = chip.value.map(|value| format!(" {}", digits(value))).unwrap_or_default();
        format!("{}{}{value}", mark(chip.is_on), chip.name)
    };
    let chips: Vec<String> = check.chips.iter().map(chip).collect();
    let row = |row: &Row| {
        let text = format!("{} {}", mark(row.is_on), row.text);
        let text = if row.hidden.is_some() { format!("({text})") } else { text };
        let tag = match row.tag {
            Tag::Property | Tag::Empty => "",
            Tag::Pseudo => "pseudo",
            Tag::Explicit => "explicit",
            Tag::Fractured => "fractured",
            Tag::Desecrated => "desecrated",
            Tag::Crafted => "crafted",
            Tag::Incursion => "incursion",
            Tag::Relic => "sanctum",
            Tag::Implicit => "implicit",
            Tag::Skill => "skill",
            Tag::Rune => "augment",
            Tag::Enchant => "enchant",
            Tag::Corrupted => "corrupted",
            Tag::Variant => "variant",
            Tag::Not => "not",
        };
        let count = if row.parts.len() > 1 && !tag.is_empty() { format!(" x {}", row.parts.len()) } else { String::new() };
        let quality = row.quality.map(|quality| format!("Q{quality}")).unwrap_or_default();
        let way = |(i, way): (usize, &Way)| if i == row.way { format!("[{}]", way.name) } else { way.name.to_string() };
        let ways: Vec<String> = row.ways.iter().enumerate().filter(|_| row.ways.len() > 1).map(way).collect();
        let badge = |(tier, badge): &(i32, Badge)| format!("{tier}{}", if *badge == Badge::Plain { "p" } else { "" });
        let badges: Vec<String> = row.badges.iter().map(badge).collect();
        let limits = match row.ways[row.way].extent.map(|extent| extent.limits(row.slack.percent(10))) {
            Some((Some(least), _)) => format!(">= {}", digits(least)),
            Some((None, Some(most))) => format!("<= {}", digits(most)),
            _ => String::new(),
        };
        format!("{text} | {tag}{count}{quality}{} | {} | {limits}", ways.join(", "), badges.join(" ")).trim_end().to_string()
    };
    [format!("chips: {}", chips.join(", ")).trim_end().to_string()].into_iter().chain(check.rows.iter().map(row)).collect()
}

/// Every item with all of its checks, so that a check too many is noticed as well.
#[test]
fn the_checks_are_those_of_exiled_exchange() {
    let expected = parts(CHECKS);
    let mut wrong = Vec::new();
    let mut seen = 0;
    for name in parts(ITEMS).into_keys() {
        for check in &item(name).gear().unwrap().checks {
            let title = format!("{name}, {:?}", check.preset);
            let Some(expected) = expected.get(title.as_str()) else {
                // Of these only the usual one is written down.
                assert!(matches!(name, "ColdRing"), "{title} is not in the file");
                continue;
            };
            seen += 1;
            // A space between two bars is only there where something is missing.
            let plain = |text: &str| text.split('|').map(str::trim).collect::<Vec<_>>().join(" | ").trim_end().to_string();
            let (told, expected): (Vec<_>, Vec<_>) =
                (told(check).iter().map(|line| plain(line)).collect(), expected.lines().map(plain).collect());
            for i in 0..told.len().max(expected.len()) {
                if told.get(i) != expected.get(i) {
                    wrong.push(format!("{title}\n   is {:?}\n   not {:?}", told.get(i), expected.get(i)));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(seen, expected.len(), "every check in the file is there");
}
