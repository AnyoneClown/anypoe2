//! Розбирає текст, який гра кладе в буфер обміну після Ctrl+C над waystone.

/// Властивість waystone: як вона зветься в тексті гри, у фільтрах trade і в лотах.
pub struct PropDef {
    pub key: &'static str,
    pub label: &'static str,
    /// Одна-дві літери для компактного рядка списку.
    pub short: &'static str,
    /// Ключ у `map_filters`.
    pub trade_filter: &'static str,
    /// `properties[].type` у відповіді trade.
    pub listing_type: i64,
    /// Нижче цього значення властивість не впливає на пошук.
    pub notable: i32,
    /// Крок округлення, щоб схожі камені ділили один запит.
    pub step: i32,
    pub on_by_default: bool,
    /// Підписи в скопійованому тексті (en, ru).
    text_labels: &'static [&'static str],
}

pub const PROP_COUNT: usize = 5;
/// Значення властивостей у тому ж порядку, що й `PROPS`; 0 — властивості немає.
pub type Values = [i32; PROP_COUNT];

// Monster Rarity та Effectiveness успадкували старі ключі trade:
// map_rare_monsters і map_magic_monsters відповідно.
pub static PROPS: [PropDef; PROP_COUNT] = [
    PropDef {
        key: "rarity",
        label: "Item Rarity",
        short: "IR",
        trade_filter: "map_iir",
        listing_type: 3,
        notable: 15,
        step: 5,
        on_by_default: true,
        text_labels: &["Item Rarity: ", "Редкость предметов: "],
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
        text_labels: &["Pack Size: ", "Monster Pack Size: ", "Размер групп монстров: "],
    },
    PropDef {
        key: "mrarity",
        label: "Monster Rarity",
        short: "MR",
        trade_filter: "map_rare_monsters",
        listing_type: 103,
        notable: 15,
        step: 5,
        on_by_default: true,
        text_labels: &["Monster Rarity: ", "Редкость монстров: "],
    },
    PropDef {
        key: "effect",
        label: "Effectiveness",
        short: "ME",
        trade_filter: "map_magic_monsters",
        listing_type: 102,
        notable: 15,
        step: 5,
        on_by_default: true,
        text_labels: &["Monster Effectiveness: ", "Эффективность монстров: "],
    },
    PropDef {
        key: "drop",
        label: "Drop Chance",
        short: "DC",
        trade_filter: "map_bonus",
        listing_type: 66,
        notable: 60,
        step: 10,
        on_by_default: false,
        text_labels: &["Waystone Drop Chance: ", "Шанс выпадения путевого камня: "],
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Waystone {
    pub raw: String,
    pub name: String,
    pub rarity: Rarity,
    pub tier: i32,
    pub revives: Option<i32>,
    pub corrupted: bool,
    pub unidentified: bool,
    /// `None`, якщо гра не скопіювала заголовки модів і їх не порахувати точно.
    pub mods: Option<u32>,
    /// Ціна, з якою камінь уже виставлено, напр. `~b/o 3 exalted`.
    pub note: Option<String>,
    pub values: Values,
}

const TIER_MARKERS: [&str; 2] = ["Waystone (Tier ", "Путевой камень (Ур. "];
const RARITY_LABELS: [&str; 2] = ["Rarity: ", "Редкость: "];
const REVIVE_LABELS: [&str; 2] = ["Revives Available: ", "Доступно возрождений: "];
const NOTE_LABELS: [&str; 2] = ["Note: ", "Примечание: "];
const CORRUPTED: [&str; 4] = ["Corrupted", "Twice Corrupted", "Осквернено", "Дважды осквернено"];
const UNIDENTIFIED: [&str; 2] = ["Unidentified", "Неопознано"];
const MOD_HEADERS: [&str; 4] = ["Prefix Modifier", "Suffix Modifier", "Префикс", "Суффикс"];

/// Повертає `None`, якщо текст не є waystone.
pub fn parse(text: &str) -> Option<Waystone> {
    let raw = text.replace("\r\n", "\n").replace('\u{200b}', "").trim().to_string();
    let sections: Vec<Vec<&str>> = raw
        .split("--------")
        .map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>())
        .filter(|s| !s.is_empty())
        .collect();
    let (plate, body) = sections.split_first()?;
    if body.is_empty() {
        return None;
    }

    let rarity = match plate.iter().find_map(|l| strip(l, &RARITY_LABELS))? {
        "Normal" | "Обычный" => Rarity::Normal,
        "Magic" | "Волшебный" => Rarity::Magic,
        "Rare" | "Редкий" => Rarity::Rare,
        "Unique" | "Уникальный" => Rarity::Unique,
        _ => return None,
    };
    let base_index = plate.iter().rposition(|l| tier_of(l).is_some())?;
    let tier = tier_of(plate[base_index])?;

    // Рідкісний предмет має окремий рядок з назвою перед базою.
    let own_name = base_index
        .checked_sub(1)
        .map(|i| plate[i])
        .filter(|l| strip(l, &RARITY_LABELS).is_none());
    let name = own_name.unwrap_or(plate[base_index]).to_string();

    let mut stone = Waystone {
        raw: String::new(),
        name,
        rarity,
        tier,
        revives: None,
        corrupted: false,
        unidentified: false,
        mods: None,
        note: None,
        values: [0; PROP_COUNT],
    };
    for line in body.iter().flatten() {
        if line.starts_with('{') {
            if MOD_HEADERS.iter().any(|h| line.contains(h)) {
                stone.mods = Some(stone.mods.unwrap_or(0) + 1);
            }
        } else if CORRUPTED.contains(line) {
            stone.corrupted = true;
        } else if UNIDENTIFIED.iter().any(|u| line.strip_prefix(u).is_some_and(|r| r.is_empty() || r.starts_with(" ("))) {
            stone.unidentified = true;
        } else if let Some(v) = strip(line, &REVIVE_LABELS) {
            stone.revives = first_int(v);
        } else if let Some(v) = strip(line, &NOTE_LABELS) {
            stone.note = Some(v.to_string());
        } else {
            for (i, prop) in PROPS.iter().enumerate() {
                if let Some(v) = strip(line, prop.text_labels) {
                    stone.values[i] = first_int(v).unwrap_or(0);
                    break;
                }
            }
        }
    }
    stone.raw = raw;
    Some(stone)
}

fn strip<'a>(line: &'a str, labels: &[&str]) -> Option<&'a str> {
    labels.iter().find_map(|l| line.strip_prefix(l)).map(str::trim)
}

fn tier_of(line: &str) -> Option<i32> {
    TIER_MARKERS.iter().find_map(|m| {
        let rest = &line[line.find(m)? + m.len()..];
        rest[..rest.find(')')?].trim().parse().ok()
    })
}

/// Перше ціле число в рядку: `"+52% (augmented)"` → 52.
pub fn first_int(s: &str) -> Option<i32> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let digits: String = s[start..].chars().take_while(char::is_ascii_digit).collect();
    let value: i32 = digits.parse().ok()?;
    Some(if s[..start].ends_with('-') { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RARE_8_MOD: &str = "Item Class: Waystones\r\nRarity: Rare\r\nTranquil Progression\r\nWaystone (Tier 15)\r\n--------\r\nMonster Level: 79\r\nRevives Available: 0 (augmented)\r\nItem Rarity: +12% (augmented)\r\nPack Size: +29% (augmented)\r\nMonster Rarity: +19% (augmented)\r\nMonster Effectiveness: +26% (augmented)\r\nWaystone Drop Chance: +100% (augmented)\r\n--------\r\nItem Level: 81\r\n--------\r\n{ Prefix Modifier \"Puncturing\" (Tier: 1) }\r\nMonsters have 18(15-20)% chance to inflict Bleeding on Hit\r\n{ Prefix Modifier \"Venomous\" (Tier: 1) }\r\nMonsters have 30(27-33)% chance to Poison on Hit\r\n{ Prefix Modifier \"Destructive\" (Tier: 1) }\r\nMonsters have 232(200-240)% increased Critical Hit Chance\r\nMonsters have +24(21-25)% Critical Damage Bonus\r\n{ Prefix Modifier \"Shattering\" (Tier: 1) }\r\nMonsters Break Armour equal to 29(25-30)% of Physical Damage dealt\r\n{ Suffix Modifier \"of Shocking\" (Tier: 1) }\r\nArea has patches of Shocked Ground — Unscalable Value\r\n{ Suffix Modifier \"of Fatigue\" (Tier: 1) }\r\nPlayers have 27(30-25)% less Cooldown Recovery Rate\r\n{ Suffix Modifier \"of Evasion\" (Tier: 1) }\r\nMonsters are Evasive\r\n{ Suffix Modifier \"of the Unwavering\" (Tier: 1) }\r\nMonsters have 76(70-79)% increased Ailment Threshold\r\nMonsters have 69(60-69)% increased Stun Threshold\r\n--------\r\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\r\n--------\r\nCorrupted\r\n";

    #[test]
    fn rare_with_eight_mods() {
        let w = parse(RARE_8_MOD).unwrap();
        assert_eq!((w.name.as_str(), w.tier, w.rarity), ("Tranquil Progression", 15, Rarity::Rare));
        assert_eq!(w.values, [12, 29, 19, 26, 100]);
        assert_eq!((w.mods, w.revives), (Some(8), Some(0)));
        assert!(w.corrupted && !w.unidentified);
        assert_eq!(w.note, None);
    }

    #[test]
    fn simple_copy_without_mod_headers_and_with_price_note() {
        let w = parse("Item Class: Waystones\nRarity: Rare\nTwisted Vector\nWaystone (Tier 14)\n--------\nRevives Available: 2\nPack Size: +9%\n--------\nItem Level: 82\n--------\n20% more Monster Life\n--------\nNote: ~b/o 3 exalted\n").unwrap();
        assert_eq!(w.mods, None);
        assert_eq!(w.values, [0, 9, 0, 0, 0]);
        assert_eq!(w.note.as_deref(), Some("~b/o 3 exalted"));
        assert!(!w.corrupted);
    }

    #[test]
    fn magic_name_wraps_the_base() {
        let w = parse("Item Class: Waystones\nRarity: Magic\nFleeting Waystone (Tier 12) of Evasion\n--------\nMonster Level: 76\n--------\nItem Level: 76\n").unwrap();
        assert_eq!((w.tier, w.rarity), (12, Rarity::Magic));
        assert_eq!(w.name, "Fleeting Waystone (Tier 12) of Evasion");
    }

    #[test]
    fn unidentified_tiers() {
        for line in ["Unidentified", "Unidentified (Tier 3)"] {
            let w = parse(&format!("Item Class: Waystones\nRarity: Rare\nWaystone (Tier 15)\n--------\nItem Level: 80\n--------\n{line}\n")).unwrap();
            assert!(w.unidentified, "{line}");
        }
    }

    #[test]
    fn russian_client() {
        let w = parse("Класс предмета: Путевые камни\nРедкость: Редкий\nТёмный путь\nПутевой камень (Ур. 15)\n--------\nУровень монстров: 79\nДоступно возрождений: 1 (augmented)\nРедкость предметов: +31% (augmented)\nРазмер групп монстров: +14% (augmented)\nРедкость монстров: +22% (augmented)\nЭффективность монстров: +18% (augmented)\nШанс выпадения путевого камня: +85% (augmented)\n--------\nУровень предмета: 80\n--------\n{ Префикс \"Тест\" (Ранг: 1) }\nМонстры сильнее\n--------\nОсквернено\n").unwrap();
        assert_eq!((w.tier, w.rarity), (15, Rarity::Rare));
        assert_eq!(w.values, [31, 14, 22, 18, 85]);
        assert_eq!((w.revives, w.mods), (Some(1), Some(1)));
        assert!(w.corrupted);
    }

    #[test]
    fn other_items_and_garbage_are_rejected() {
        for text in [
            "",
            "hello",
            "Waystone (Tier 15)",
            "Item Class: Boots\nRarity: Rare\nDoom Track\nSandals\n--------\nItem Level: 80\n",
            "Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier abc)\n--------\nItem Level: 1\n",
        ] {
            assert!(parse(text).is_none(), "{text:?}");
        }
    }
}
