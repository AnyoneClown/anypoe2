//! Waystones: their properties and how the game and trade write them.

use super::text::{first_int, split_label, without_ranges, Inside, Line};
use super::{Class, Group, Item, Limits, Measure, ModLine, Rarity, Rules, Target};
use serde_json::Value;

/// A waystone property: what it is called in the item text, in trade filters and in listings.
pub struct PropDef {
    pub key: &'static str,
    pub label: &'static str,
    /// Two letters for the list rows, the tiles and the table.
    pub short: &'static str,
    /// Key in `map_filters`.
    pub trade_filter: &'static str,
    /// `properties[].type` in the trade response.
    pub listing_type: i64,
    /// By default the property does not affect the search below this value.
    pub notable: i32,
    /// Rounding step, so that similar stones share one search.
    pub step: i32,
    pub on_by_default: bool,
    /// Labels in the copied text, without the colon.
    pub(super) text_labels: &'static [&'static str],
}

pub const PROP_COUNT: usize = 5;
/// Property values in the same order as `PROPS`; 0 means the stone does not have the property.
pub type Values = [i32; PROP_COUNT];
// Monster Rarity and Effectiveness inherited old trade keys:
// map_rare_monsters and map_magic_monsters respectively.
pub static PROPS: [PropDef; PROP_COUNT] = [
    PropDef {
        key: "rarity",
        label: "Item Rarity",
        short: "IR",
        trade_filter: "map_iir",
        listing_type: 3,
        notable: 15,
        step: 2,
        on_by_default: true,
        text_labels: &[
            "Item Rarity",
            "Редкость предметов",
            "아이템 희귀도",
            "物品稀有度",
            "Gegenstandsseltenheit",
            "Rareza de objetos",
            "Rareté des objets",
            "アイテムレアリティ",
            "Raridade de Itens",
            "ระดับความหายากของไอเทม",
        ],
    },
    PropDef {
        key: "pack",
        label: "Pack Size",
        short: "PS",
        trade_filter: "map_packsize",
        listing_type: 4,
        notable: 10,
        step: 2,
        on_by_default: true,
        text_labels: &[
            "Pack Size",
            "Monster Pack Size",
            "Размер групп монстров",
            "무리 규모",
            "怪群大小",
            "Monstergruppengröße",
            "Tamaño de los grupos de monstruos",
            "Taille des Groupes",
            "パックサイズ",
            "Tamanho de Grupos de Monstros",
            "ขนาดกองมอนสเตอร์",
        ],
    },
    PropDef {
        key: "mrarity",
        label: "Monster Rarity",
        short: "MR",
        trade_filter: "map_rare_monsters",
        listing_type: 103,
        notable: 15,
        step: 2,
        on_by_default: true,
        text_labels: &[
            "Monster Rarity",
            "Редкость монстров",
            "몬스터 희귀도",
            "怪物稀有度",
            "Monsterseltenheit",
            "Rareza de los monstruos",
            "Rareté des Monstres",
            "モンスターレアリティ",
            "Raridade de Monstros",
            "ระดับความหายากของมอนสเตอร์",
        ],
    },
    PropDef {
        key: "effect",
        label: "Effectiveness",
        short: "ME",
        trade_filter: "map_magic_monsters",
        listing_type: 102,
        notable: 15,
        step: 2,
        on_by_default: true,
        text_labels: &[
            "Monster Effectiveness",
            "Эффективность монстров",
            "몬스터 효율",
            "怪物效能",
            "Monster-Schlagkraft",
            "Efectividad de los monstruos",
            "Efficacité des Monstres",
            "モンスターエフェクティブ",
            "Efetividade dos Monstros",
            "ประสิทธิภาพของมอนสเตอร์",
        ],
    },
    PropDef {
        key: "drop",
        label: "Drop Chance",
        short: "DC",
        trade_filter: "map_bonus",
        listing_type: 66,
        notable: 60,
        step: 5,
        on_by_default: false,
        text_labels: &[
            "Waystone Drop Chance",
            "Шанс выпадения путевого камня",
            "경로석 출현 확률",
            "換界石掉落機率",
            "Chance auf fallen gelassene Wegsteine",
            "Probabilidad de que caigan piedras guía",
            "Chances de trouver des Pierres de téléportation",
            "ウェイストーンドロップ確率",
            "Chance de obtenção de Pedra-guia",
            "โอกาสดรอปศิลานำทาง",
        ],
    },
];

#[derive(Clone, Debug, PartialEq)]
pub struct Waystone {
    pub tier: i32,
    pub revives: Option<i32>,
    pub values: Values,
}

/// The base type is this word followed by the tier in brackets: `Waystone (Tier 15)`, `경로석 (15등급)`.
const WAYSTONE: [&str; 10] = [
    "Waystone",
    "Путевой камень",
    "경로석",
    "換界石",
    "Wegstein",
    "Piedra guía",
    "Pierre de téléportation",
    "ウェイストーン",
    "Pedra-guia",
    "ศิลานำทาง",
];

pub(super) const REVIVE_LABELS: [&str; 10] = [
    "Revives Available",
    "Доступно возрождений",
    "부활 횟수",
    "可用的復活數",
    "Wiederbelebungen verfügbar",
    "Resurrecciones disponibles",
    "Résurrections disponibles",
    "復活が利用可能",
    "Renascimentos Disponíveis",
    "จำนวนสิทธิ์คืนชีพ",
];

impl Waystone {
    /// Recognises the line with the type and the tier.
    pub(super) fn recognise(line: &str) -> Option<Self> {
        let tier = WAYSTONE.iter().find_map(|word| {
            let rest = line[line.find(word)? + word.len()..].trim_start().strip_prefix(['(', '（'])?;
            first_int(&rest[..rest.find([')', '）'])?])
        })?;
        Some(Self { tier, revives: None, values: [0; PROP_COUNT] })
    }

    /// What a waystone on trade is compared by.
    pub(super) fn listed(item: &Value) -> Limits {
        let value = |prop: &Value| {
            let i = PROPS.iter().position(|p| prop["type"].as_i64() == Some(p.listing_type))?;
            Some((Measure::Property(i), prop["values"][0][0].as_str().and_then(first_int).unwrap_or(0)))
        };
        item["properties"].as_array().into_iter().flatten().filter_map(value).collect()
    }
}

impl Rules for Waystone {
    fn class(&self) -> Class {
        Class::Waystone
    }

    fn group(&self) -> Group {
        Group::Waystones
    }

    /// A property that a waystone does not have is 0.
    fn measures(&self, _: &[ModLine]) -> Limits {
        self.values.iter().enumerate().map(|(i, value)| (Measure::Property(i), *value)).collect()
    }

    fn read(&mut self, line: &str, _: Option<&str>, inside: Inside) -> Line {
        if inside != Inside::Nothing {
            return Line::Modifier { text: without_ranges(line), stat: None, lines: 1 };
        }
        let Some((label, value)) = split_label(line) else { return Line::Unknown };
        if REVIVE_LABELS.contains(&label) {
            self.revives = first_int(value);
        } else if let Some(i) = PROPS.iter().position(|p| p.text_labels.contains(&label)) {
            self.values[i] = first_int(value).unwrap_or(0);
        } else {
            return Line::Unknown;
        }
        Line::Known
    }

    fn target(&self, item: &Item) -> Target {
        let rarity = match item.rarity {
            Rarity::Normal => "normal",
            // Its properties are not known yet, and a rare one gets more of them.
            Rarity::Magic if item.unidentified => "magic",
            Rarity::Rare if item.unidentified => "rare",
            _ => "nonunique",
        };
        let eight_mods = item.mods.is_some_and(|m| m >= 8);
        Target { category: "map.waystone", tier: Some(self.tier), base: None, unique: None, rarity, eight_mods }
    }
}
