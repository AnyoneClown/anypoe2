//! Everything that is exchanged in the game: currency, omens, runes, essences, uncut gems, fragments. One of them is
//! like another, so there is nothing to compare, and its price comes from the exchange instead of a search. The table
//! is written by `examples/goods_data.rs` to `goods.txt`.

use super::text::{labelled, Inside, Line};
use super::{Class, Group, Item, Limits, ModLine, Rules, Target};
use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("goods.txt");
const ID_PREFIX: &str = "Metadata/Items/";
pub(super) const STACK_LABELS: [&str; 10] = [
    "Stack Size",
    "Размер стопки",
    "중첩 개수",
    "堆疊數量",
    "Stapelgröße",
    "Tamaño de la pila",
    "Taille de l'ensemble",
    "スタック数",
    "Tamanho da Pilha",
    "ขนาดกอง",
];

/// Something that is exchanged.
#[derive(Debug, PartialEq, Eq)]
pub struct Exchanged {
    /// What trade calls it: `divine`, `omen-of-chance`.
    pub trade: &'static str,
    /// In English.
    pub name: &'static str,
}

struct Tables {
    all: Vec<Exchanged>,
    /// Both lead to the place in `all`: a name in any language, and an id of the exchange without the prefix.
    by_name: HashMap<&'static str, usize>,
    by_id: HashMap<&'static str, usize>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut tables = Tables { all: Vec::new(), by_name: HashMap::new(), by_id: HashMap::new() };
        let mut shared = Vec::new();
        for line in TABLE.lines().filter(|line| !line.starts_with('#')) {
            let mut fields = line.split('\t');
            let (Some(trade), Some(ids)) = (fields.next(), fields.next()) else { continue };
            let (place, names) = (tables.all.len(), fields.collect::<Vec<_>>());
            tables.by_id.extend(ids.split(' ').map(|id| (id, place)));
            for name in &names {
                if tables.by_name.insert(name, place).is_some_and(|other| other != place) {
                    shared.push(*name);
                }
            }
            tables.all.push(Exchanged { trade, name: names.first().copied().unwrap_or(trade) });
        }
        // In Korean two runes have the same name. No price is better than that of the other one.
        tables.by_name.retain(|name, _| !shared.contains(name));
        tables
    })
}

/// Reads the table, which takes a moment, before anybody needs it.
pub(super) fn preload() {
    tables();
}

/// Everything in the table. The place of each is the one in `Good`.
pub fn all() -> &'static [Exchanged] {
    &tables().all
}

/// What the exchange calls by this id: its place, which stays the same for as long as the program runs.
pub fn place_of(id: &str) -> Option<usize> {
    tables().by_id.get(id.strip_prefix(ID_PREFIX)?).copied()
}

/// So many of the same thing in one stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Good {
    pub place: usize,
    pub count: u32,
}

impl Good {
    pub(super) fn recognise(line: &str) -> Option<Self> {
        tables().by_name.get(line).map(|place| Self { place: *place, count: 1 })
    }

    pub fn what(&self) -> &'static Exchanged {
        &tables().all[self.place]
    }
}

impl Rules for Good {
    fn class(&self) -> Class {
        Class::Good
    }

    fn group(&self) -> Group {
        Group::Goods
    }

    fn measures(&self, _: &[ModLine]) -> Limits {
        Limits::new()
    }

    fn read(&mut self, line: &str, _: &[&str], _: Inside) -> Line {
        let Some(size) = labelled(line, &STACK_LABELS) else { return Line::Unknown };
        // Big numbers have a separator, and every language has another one: `2,448/40`.
        let digits: String = size.split('/').next().unwrap_or(size).chars().filter(char::is_ascii_digit).collect();
        self.count = digits.parse().unwrap_or(1).max(1);
        Line::Known
    }

    /// Nobody searches for it.
    fn target(&self, _: &Item) -> Target {
        Target { category: "currency", tier: None, base: None, unique: None, rarity: "nonunique", eight_mods: false }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{parse, Kind, Rarity};
    use super::*;

    fn good(text: &str) -> (Item, Good) {
        let item = parse(text).unwrap();
        let Kind::Good(good) = item.kind.clone() else { panic!("{item:?}") };
        (item, good)
    }

    #[test]
    fn a_stack_is_read_in_every_language() {
        let (item, stack) = good("Item Class: Stackable Currency\r\nRarity: Currency\r\nDivine Orb\r\n--------\r\nStack Size: 3/10\r\n--------\r\nRandomises the numeric values of modifiers on an item\r\n--------\r\nRight click this item then left click an item to apply it.\r\nShift click to unstack.\r\n");
        assert_eq!((item.name.as_str(), item.rarity, stack.count, stack.what().trade), ("Divine Orb", Rarity::Currency, 3, "divine"));
        assert_eq!((item.noun(), item.measures(), item.mods), ("currency item", Vec::new(), None));
        for text in [
            "Класс предмета: Валюта\nРедкость: Валюта\nБожественная сфера\n--------\nРазмер стопки: 2 448/10\n",
            "Classe d'objet: Monnaie\nRareté: Objet monétaire\nOrbe divin\n--------\nTaille de l'ensemble\u{a0}: 2\u{202f}448/10\n",
            "物品種類: 可堆疊通貨\n稀有度: 通貨\n神聖石\n--------\n堆疊數量: 2,448/10\n",
        ] {
            let (_, stack) = good(text);
            assert_eq!((stack.what().name, stack.count), ("Divine Orb", 2448));
        }
    }

    #[test]
    fn omens_runes_and_gems_are_goods_too() {
        for (class, name, trade) in [
            ("Omen", "Omen of Sinistral Annulment", "omen-of-sinistral-annulment"),
            ("Augment", "Adept Rune", "adept-rune"),
            ("Uncut Skill Gems", "Uncut Skill Gem (Level 20)", "uncut-skill-gem-20"),
        ] {
            let text = format!("Item Class: {class}\nRarity: Currency\n{name}\n--------\nStack Size: 1/10\n");
            assert_eq!(good(&text).1.what().trade, trade);
        }
        // Nobody can tell which of two things with one name it is.
        assert_eq!(parse("Rarity: Currency\n분해의 수호하는 룬\n--------\nStack Size: 1/10\n"), None);
        // It has a name of this kind, but nobody can exchange it.
        assert_eq!(parse("Item Class: Stackable Currency\nRarity: Currency\nSomething New\n--------\nStack Size: 1/10\n"), None);
    }

    #[test]
    fn the_ids_of_the_exchange_are_known() {
        let name = |id: &str| place_of(id).map(|place| tables().all[place].name);
        assert_eq!(name("Metadata/Items/Currency/CurrencyModValues"), Some("Divine Orb"));
        assert_eq!(name("Metadata/Items/SoulCores/RuneDexterity"), Some("Adept Rune"));
        assert_eq!((name("Metadata/Items/Currency/SomethingNew"), name("CurrencyModValues")), (None, None));
        assert!(tables().all.len() > 600 && tables().by_id.len() >= tables().all.len());
    }
}
