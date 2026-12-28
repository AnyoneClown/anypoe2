//! The checks against those of Exiled Exchange 2.

use super::super::super::{parse, Item};
use super::super::digits;
use super::*;
use std::collections::BTreeMap;

const ITEMS: &str = include_str!("../../../tests/gear_items.txt");
const CHECKS: &str = include_str!("../../../tests/gear_checks.txt");
const UNIQUES: &str = include_str!("../../../tests/unique_items.txt");
const UNIQUE_CHECKS: &str = include_str!("../../../tests/unique_checks.txt");

/// The parts of such a file by their names.
fn parts(file: &'static str) -> BTreeMap<&'static str, &'static str> {
    file.split("=== ").skip(1).map(|part| part.split_once('\n').unwrap()).map(|(name, text)| (name.trim(), text)).collect()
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
            Tag::Mutated => "mutated",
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
fn compare(items: &'static str, checks: &'static str) {
    let expected = parts(checks);
    let mut wrong = Vec::new();
    let mut seen = 0;
    for (name, text) in parts(items) {
        let item: Item = parse(text).unwrap_or_else(|| panic!("{name} is not an item"));
        for check in &item.gear().unwrap().checks {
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

#[test]
fn the_checks_are_those_of_exiled_exchange() {
    compare(ITEMS, CHECKS);
}

#[test]
fn only_what_differs_is_asked_about_a_unique_item() {
    compare(UNIQUES, UNIQUE_CHECKS);
}

/// The number tells which passive skills change, so the next one is another jewel.
#[test]
fn a_timeless_jewel_is_only_like_one_with_the_same_number() {
    let item = parse(parts(UNIQUES)["Timeless"]).unwrap();
    let limits = |row: usize, percent: i32| item.gear().unwrap().check().rows[row].ways[0].extent.unwrap().limits(percent);
    assert_eq!([limits(0, 0), limits(0, 10)], [(Some(432_100), Some(432_100)); 2]);
}
