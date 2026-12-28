//! What is neither worn nor exchanged in the game: the keys of some bosses and trials, wombgifts and the like. One is as good
//! as another, but they are sold only on the trade site, so their price comes from a search for the name alone. The table is
//! written by `examples/pieces_data.rs` to `pieces.txt`.

use super::good::STACK_LABELS;
use super::text::{labelled, without_links, Inside, Line};
use super::{Class, Group, Item, Limits, Measure, ModLine, Rules, Target};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("pieces.txt");
const LEVEL_LABELS: [&str; 10] = [
    "Area Level",
    "Уровень области",
    "지역 레벨",
    "區域等級",
    "Gebietsstufe",
    "Nivel del área",
    "Niveau de la zone",
    "エリアレベル",
    "Nível da Área",
    "ด่านเลเวล",
];
/// From which area level on a trial gives one Ascendancy Point more.
const TRIALS: [(&str, &[i32]); 2] = [("Djinn Barya", &[1, 45, 60, 75]), ("Inscribed Ultimatum", &[1, 60, 75])];

#[derive(Debug, PartialEq, Eq)]
pub struct Sold {
    /// In English, as trade calls it.
    pub name: &'static str,
    /// Where its picture is in the files of the game. Empty where nobody knows.
    pub picture: &'static str,
}

fn tables() -> &'static (Vec<Sold>, HashMap<&'static str, usize>) {
    static TABLES: OnceLock<(Vec<Sold>, HashMap<&'static str, usize>)> = OnceLock::new();
    TABLES.get_or_init(|| {
        let (mut all, mut by_name) = (Vec::new(), HashMap::new());
        for line in TABLE.lines().filter(|line| !line.starts_with('#')) {
            let mut fields = line.split('\t');
            let (Some(name), Some(picture)) = (fields.next(), fields.next()) else { continue };
            by_name.extend(fields.filter(|name| !name.is_empty()).chain([name]).map(|name| (name, all.len())));
            all.push(Sold { name, picture });
        }
        (all, by_name)
    })
}

/// Reads the table, which takes a moment, before anybody needs it.
pub(super) fn preload() {
    tables();
}

/// Whether trade calls something of this kind so.
pub(super) fn is_piece(name: &str) -> bool {
    tables().1.get(name).is_some_and(|place| tables().0[*place].name == name)
}

/// How many Ascendancy Points a trial of this level gives. `None`: it is no such trial.
fn points(name: &str, level: i32) -> Option<i32> {
    let (_, levels) = TRIALS.iter().find(|(trial, _)| *trial == name)?;
    Some(levels.iter().filter(|start| **start <= level).count().max(1) as i32)
}

/// The least area level with so many of them, or with the most there are.
pub fn level_of(name: &str, points: i32) -> Option<i32> {
    let (_, levels) = TRIALS.iter().find(|(trial, _)| *trial == name)?;
    levels.get(points.max(1) as usize - 1).or(levels.last()).copied()
}

/// How many the best trial with this name gives.
pub fn most_points(name: &str) -> Option<i32> {
    TRIALS.iter().find(|(trial, _)| *trial == name).map(|(_, levels)| levels.len() as i32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub what: &'static Sold,
    /// How many of them lie in one stack.
    pub count: u32,
    pub level: i32,
}

impl Piece {
    pub(super) fn recognise(line: &str) -> Option<Self> {
        let (all, by_name) = tables();
        by_name.get(line).map(|place| Self { what: &all[*place], count: 1, level: 0 })
    }

    fn values(&self) -> Limits {
        let points = points(self.what.name, self.level).filter(|_| self.level > 0);
        points.into_iter().map(|points| (Measure::Points, points)).collect()
    }

    /// What one of them on trade is compared by; `None` if it is something else.
    pub(super) fn listed(item: &Value) -> Option<Limits> {
        let mut piece = Self::recognise(item["baseType"].as_str().filter(|name| is_piece(name))?)?;
        let properties = item["properties"].as_array().into_iter().flatten();
        let number = |property: &Value| property["values"][0][0].as_str()?.parse::<i32>().ok();
        let level = |property: &Value| {
            let name = without_links(property["name"].as_str()?);
            number(property).filter(|_| name == LEVEL_LABELS[0])
        };
        piece.level = properties.filter_map(level).next().unwrap_or(0);
        Some(piece.values())
    }
}

impl Rules for Piece {
    fn class(&self) -> Class {
        Class::Piece
    }

    fn group(&self) -> Group {
        Group::Goods
    }

    fn measures(&self, _: &[ModLine]) -> Limits {
        self.values()
    }

    fn read(&mut self, line: &str, _: &[&str], _: Inside) -> Line {
        if let Some(size) = labelled(line, &STACK_LABELS) {
            // Big numbers have a separator, and every language has another one.
            let digits: String = size.split('/').next().unwrap_or(size).chars().filter(char::is_ascii_digit).collect();
            self.count = digits.parse().unwrap_or(1).max(1);
            return Line::Known;
        }
        let Some(level) = labelled(line, &LEVEL_LABELS) else { return Line::Unknown };
        let digits = level.trim_start().split(|c: char| !c.is_ascii_digit()).next().unwrap_or_default();
        self.level = digits.parse().unwrap_or(0);
        Line::Known
    }

    /// The name alone finds it, whatever trade counts it to.
    fn target(&self, _: &Item) -> Target {
        Target { category: "", tier: None, base: Some(self.what.name), unique: None, rarity: "nonunique", eight_mods: false }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{good, listed, look_of, parse, Kind};
    use super::*;
    use serde_json::json;

    fn piece(text: &str) -> Piece {
        let item = parse(text).unwrap_or_else(|| panic!("{text}"));
        let Kind::Piece(piece) = item.kind else { panic!("{item:?}") };
        piece
    }

    #[test]
    fn what_is_sold_only_on_trade_is_recognised_in_every_language() {
        let text = |name: &str| {
            format!("Item Class: Map Fragments\r\nRarity: Normal\r\n{name}\r\n--------\r\nCan be used in a personal Map Device.\r\n")
        };
        for name in ["Raven's Reflection", "Отражение Ворона", "Reflexion des Rabens", "渡鴉之映", "큰까마귀의 투영"]
        {
            assert_eq!(piece(&text(name)).what.name, "Raven's Reflection");
        }
        for name in ["The Triskelion Reforged", "Idol of Estazunti", "Test of Will Barya", "Ornate Wombgift", "Legacy of Svalinn"] {
            let item = parse(&text(name)).unwrap();
            assert_eq!((item.target().base, item.measures(), item.class()), (Some(name), Vec::new(), Class::Piece));
        }
        // The game does not call everything that is exchanged a currency either, and those keep their price from there.
        assert!(parse(&text("Kulemak's Invitation")).unwrap().good().is_some());
        assert_eq!(parse(&text("Somebody's Invitation")), None);
    }

    /// A trial is worth what it gives, and that depends on its level.
    #[test]
    fn trials_are_compared_by_their_points() {
        let barya = |level: &str| {
            let text = format!(
                "Item Class: Trial Coins\nRarity: Normal\nDjinn Barya\n--------\n{level}\nNumber of Trials: 4\n--------\nItem Level: 80\n"
            );
            parse(&text).unwrap().measures()
        };
        assert_eq!(barya("Area Level: 80"), [(Measure::Points, 4)]);
        assert_eq!((barya("Area Level: 74"), barya("Area Level: 20")), (vec![(Measure::Points, 3)], vec![(Measure::Points, 1)]));
        assert_eq!((level_of("Djinn Barya", 3), level_of("Inscribed Ultimatum", 4)), (Some(60), Some(75)));
        assert_eq!(["Djinn Barya", "Inscribed Ultimatum", "Ornate Wombgift"].map(most_points), [Some(4), Some(3), None]);
        let ultimatum = "Класс предмета: X\nРедкость: Обычный\nНачертанный Ультиматум\n--------\nУровень области: 61\n";
        assert_eq!(parse(ultimatum).unwrap().measures(), [(Measure::Points, 2)]);
    }

    #[test]
    fn a_stack_is_counted() {
        let feather = |size: &str| {
            piece(&format!("Item Class: Stackable Currency\nRarity: Currency\nAlbino Rhoa Feather\n--------\nStack Size: {size}/10\n"))
        };
        assert_eq!((feather("3").count, feather("1").count, feather("3").values()), (3, 1, Vec::new()));
    }

    #[test]
    fn a_listing_tells_the_same() {
        let barya = json!({"baseType": "Djinn Barya", "typeLine": "Djinn Barya", "ilvl": 80,
            "properties": [{"name": "Area Level", "values": [["79", 0]]}, {"name": "Number of Trials", "values": [["4", 0]]}]});
        assert_eq!((listed(&barya), look_of(&barya)), (vec![(Measure::Points, 4)], None));
        assert_eq!(listed(&json!({"baseType": "Raven's Reflection", "stackSize": 9})), Vec::new());
    }

    #[test]
    fn nothing_is_in_both_tables() {
        assert!(tables().0.len() > 100);
        for piece in &tables().0 {
            assert!(good::all().iter().all(|good| good.name != piece.name), "{}", piece.name);
            assert!(!piece.picture.contains(['.', '\\', ':']), "{}", piece.picture);
        }
        // A name leads to one thing only, whatever the language.
        let names = TABLE.lines().filter(|line| !line.starts_with('#')).flat_map(|line| {
            let mut names: Vec<&str> = line.split('\t').filter(|name| !name.is_empty() && !name.contains('/')).collect();
            names.sort_unstable();
            names.dedup();
            names
        });
        assert_eq!(names.count(), tables().1.len());
    }
}
