//! Parses the text the game puts on the clipboard after Ctrl+C over a waystone.
//!
//! The game copies items in the language of its client, so the labels below cover all ten of them,
//! in this order: English, Russian, Korean, Traditional Chinese, German, Spanish, French, Japanese,
//! Portuguese, Thai. A word that several languages share is written once. The strings come from
//! Exiled Exchange 2.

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
    text_labels: &'static [&'static str],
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Waystone {
    /// The copied text without the price note: the same stone stays the same after it is listed.
    pub identity: String,
    pub name: String,
    pub rarity: Rarity,
    pub tier: i32,
    pub revives: Option<i32>,
    pub corrupted: bool,
    pub unidentified: bool,
    /// `None` when the game did not copy modifier headers, so they cannot be counted exactly.
    pub mods: Option<u32>,
    pub mod_lines: Vec<ModLine>,
    /// The price the stone is already listed for, e.g. `~b/o 3 exalted`.
    pub note: Option<String>,
    pub values: Values,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModLine {
    /// Without the roll range: `Monsters have 18% chance to Poison on Hit`.
    pub text: String,
    /// The same for any roll: `Monsters have #% chance to Poison on Hit`.
    pub template: String,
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
const RARITY_LABELS: [&str; 10] =
    ["Rarity", "Редкость", "아이템 희귀도", "稀有度", "Seltenheit", "Rareza", "Rareté", "レアリティ", "Raridade", "ความหายาก"];
const NORMAL: [&str; 6] = ["Normal", "Обычный", "일반", "中", "ノーマル", "ปกติ"];
const MAGIC: [&str; 9] = ["Magic", "Волшебный", "마법", "魔法", "Magisch", "Mágico", "Magique", "マジック", "เมจิก"];
const RARE: [&str; 8] = ["Rare", "Редкий", "희귀", "稀有", "Selten", "Raro", "レア", "แรร์"];
const UNIQUE: [&str; 9] = ["Unique", "Уникальный", "고유", "傳奇", "Einzigartig", "Único", "Unique", "ユニーク", "ยูนิค"];
const REVIVE_LABELS: [&str; 10] = [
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
const NOTE_LABELS: [&str; 9] = ["Note", "Примечание", "메모", "備註", "Hinweis", "Nota", "Commentaire", "メモ", "หมายเหตุ"];
/// Unmodifiable stones cannot be changed either, so they count as corrupted.
const CORRUPTED: [&str; 30] = [
    "Corrupted",
    "Twice Corrupted",
    "Осквернено",
    "Дважды осквернено",
    "타락",
    "두 번 타락",
    "已汙染",
    "雙重 Corrupted",
    "Verderbt",
    "Doppelt verderbt",
    "Corrupto",
    "Doblemente corrupto",
    "Corrompu",
    "Double Corruption",
    "コラプト状態",
    "ダブルコラプト状態",
    "Corrompido",
    "Corrompido Duas Vezes",
    "มีมลทิน",
    "มีมลทินคู่",
    "Unmodifiable",
    "Неизменяемый",
    "속성 부여 불가",
    "不可調整的",
    "Nicht modifizierbar",
    "No se puede modificar",
    "Non modifiable",
    "変更不可",
    "Não Modificável",
    "ไม่สามารถเปลี่ยนแปลงได้",
];
const UNIDENTIFIED: [&str; 9] = [
    "Unidentified",
    "Неопознано",
    "미확인",
    "未鑑定", // also Japanese
    "Nicht identifiziert",
    "Sin identificar",
    "Non identifié",
    "Sem Identificação",
    "ยังไม่ได้ตรวจสอบ",
];
const MOD_HEADERS: [&str; 20] = [
    "Prefix Modifier",
    "Suffix Modifier",
    "Префикс",
    "Суффикс",
    "접두어 속성 부여",
    "접미어 속성 부여",
    "前綴",
    "後綴",
    "Präfix-Modifikator",
    "Suffix-Modifikator",
    "Mod. de prefijo",
    "Mod. de sufijo",
    "Préfixe",
    "Suffixe",
    "プレフィックスモッド",
    "サフィックスモッド",
    "Modificador de Prefixo",
    "Modificador de Sufixo",
    "ม็อดพรีฟิกซ์",
    "ม็อดซัฟฟิกซ์",
];

/// Returns `None` when the text is not a waystone.
pub fn parse(text: &str) -> Option<Waystone> {
    let text = text.replace('\u{200b}', "");
    let mut sections = text.split("--------").map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>());
    let header = sections.next()?;
    // With "You cannot use this item" the name and the base type move to the second section.
    let has_base = |section: &[&str]| section.iter().any(|l| tier_of(l).is_some());
    let plate = if has_base(&header) { header.clone() } else { sections.next()? };
    let body: Vec<Vec<&str>> = sections.filter(|s| !s.is_empty()).collect();
    if body.is_empty() {
        return None;
    }

    let rarity = header.iter().find_map(|l| labelled(l, &RARITY_LABELS)).and_then(rarity_of)?;
    let base_index = plate.iter().rposition(|l| tier_of(l).is_some())?;
    let tier = tier_of(plate[base_index])?;
    // A rare item has its own name on the line before the base type.
    let own_name = base_index.checked_sub(1).map(|i| plate[i]).filter(|l| labelled(l, &RARITY_LABELS).is_none());
    let name = own_name.unwrap_or(plate[base_index]).to_string();

    let mut stone = Waystone {
        identity: String::new(),
        name,
        rarity,
        tier,
        revives: None,
        corrupted: false,
        unidentified: false,
        mods: None,
        mod_lines: Vec::new(),
        note: None,
        values: [0; PROP_COUNT],
    };
    for section in &body {
        let mut in_mod = false;
        for &line in section {
            if line.starts_with('{') {
                in_mod = true;
                if MOD_HEADERS.iter().any(|h| line.contains(h)) {
                    stone.mods = Some(stone.mods.unwrap_or(0) + 1);
                }
            } else if in_mod {
                let text = without_ranges(line);
                stone.mod_lines.push(ModLine { template: mod_template(&text), text });
            } else if let Some((label, value)) = split_label(line) {
                if REVIVE_LABELS.contains(&label) {
                    stone.revives = first_int(value);
                } else if NOTE_LABELS.contains(&label) {
                    stone.note = Some(value.to_string());
                } else if let Some(i) = PROPS.iter().position(|p| p.text_labels.contains(&label)) {
                    stone.values[i] = first_int(value).unwrap_or(0);
                }
            } else if CORRUPTED.contains(&line) {
                stone.corrupted = true;
            } else if is_unidentified(line) {
                stone.unidentified = true;
            }
        }
    }
    let lines = header.iter().chain(&plate).chain(body.iter().flatten());
    stone.identity = lines.filter(|l| labelled(l, &NOTE_LABELS).is_none()).copied().collect::<Vec<_>>().join("\n");
    Some(stone)
}

/// `"Monsters have 18(15-20)% chance… — Unscalable Value"` → `"Monsters have 18% chance…"`.
fn without_ranges(line: &str) -> String {
    let line = line.split(" — ").next().unwrap_or(line);
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('(') {
        let after_number = rest[..open].ends_with(|c: char| c.is_ascii_digit());
        let close = rest[open..].find(')').map(|i| open + i);
        match close {
            Some(close) if after_number && rest[open + 1..close].chars().all(|c| c.is_ascii_digit() || "-+.".contains(c)) => {
                result.push_str(&rest[..open]);
                rest = &rest[close + 1..];
            }
            _ => {
                result.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    result + rest
}

fn mod_template(line: &str) -> String {
    let mut template = String::with_capacity(line.len());
    let mut in_number = false;
    for c in line.chars() {
        let digit = c.is_ascii_digit() || (in_number && c == '.');
        if !digit {
            template.push(c);
        } else if !in_number {
            template.push('#');
        }
        in_number = digit;
    }
    template
}

fn rarity_of(name: &str) -> Option<Rarity> {
    [(&NORMAL[..], Rarity::Normal), (&MAGIC, Rarity::Magic), (&RARE, Rarity::Rare), (&UNIQUE, Rarity::Unique)]
        .into_iter()
        .find_map(|(names, rarity)| names.contains(&name).then_some(rarity))
}

/// `"Pack Size: +29% (augmented)"` → `("Pack Size", "+29% (augmented)")`.
/// Clients differ in the colon and in the spaces around it (French has a non-breaking one).
fn split_label(line: &str) -> Option<(&str, &str)> {
    let (label, value) = line.split_once([':', '：'])?;
    Some((label.trim(), value.trim()))
}

fn labelled<'a>(line: &'a str, labels: &[&str]) -> Option<&'a str> {
    split_label(line).filter(|(label, _)| labels.contains(label)).map(|(_, value)| value)
}

/// The line may also carry the tier: `Unidentified (Tier 3)`.
fn is_unidentified(line: &str) -> bool {
    let word = line.split(['(', '（']).next().unwrap_or(line).trim_end();
    UNIDENTIFIED.contains(&word)
}

fn tier_of(line: &str) -> Option<i32> {
    WAYSTONE.iter().find_map(|word| {
        let rest = line[line.find(word)? + word.len()..].trim_start().strip_prefix(['(', '（'])?;
        first_int(&rest[..rest.find([')', '）'])?])
    })
}

/// The first whole number in a string: `"+52% (augmented)"` → 52.
pub fn first_int(s: &str) -> Option<i32> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let digits = &s[start..];
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let value: i32 = digits[..end].parse().ok()?;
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
        assert_eq!(w.mod_lines.len(), 10);
        assert_eq!(w.mod_lines[0].text, "Monsters have 18% chance to inflict Bleeding on Hit");
        assert_eq!(w.mod_lines[0].template, "Monsters have #% chance to inflict Bleeding on Hit");
        assert_eq!(w.mod_lines[5].text, "Area has patches of Shocked Ground");
    }

    #[test]
    fn modifier_templates_ignore_rolls() {
        assert_eq!(mod_template("Monsters have 18% chance to Poison on Hit"), "Monsters have #% chance to Poison on Hit");
        assert_eq!(mod_template("+1.5% to (hidden) 20"), "+#% to (hidden) #");
        assert_eq!(without_ranges("Players have -12(-10--15)% to X (Y) 3(2.5-4)"), "Players have -12% to X (Y) 3");
    }

    #[test]
    fn unusable_item_layout() {
        let text = "Item Class: Waystones\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\n--------\nDark Path\nWaystone (Tier 11)\n--------\nPack Size: +20%\n--------\nUnmodifiable\n";
        let w = parse(text).unwrap();
        assert_eq!((w.name.as_str(), w.tier, w.values[1], w.corrupted), ("Dark Path", 11, 20, true));
        let normal = parse(&text.replace("Dark Path\n", "").replace("Rarity: Rare", "Rarity: Normal")).unwrap();
        assert_eq!(normal.name, "Waystone (Tier 11)");
    }

    #[test]
    fn listing_a_stone_does_not_change_its_identity() {
        let listed = format!("{RARE_8_MOD}--------\r\nNote: ~b/o 3 exalted\r\n");
        assert_eq!(parse(RARE_8_MOD).unwrap().identity, parse(&listed).unwrap().identity);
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
        for line in ["Unidentified", "Unidentified (Tier 3)", "未鑑定（階級 3）", "Неопознано (Ранг 2)"] {
            let w =
                parse(&format!("Item Class: Waystones\nRarity: Rare\nWaystone (Tier 15)\n--------\nItem Level: 80\n--------\n{line}\n"))
                    .unwrap();
            assert!(w.unidentified, "{line}");
        }
    }

    /// The same stone copied from every client: rarity line, base type, properties and flags.
    #[test]
    fn every_client_language() {
        let clients = [
            (
                "Rarity: Rare",
                "Waystone (Tier 15)",
                ["Revives Available", "Item Rarity", "Pack Size", "Monster Rarity", "Monster Effectiveness", "Waystone Drop Chance"],
                "Prefix Modifier \"X\" (Tier: 1)",
                "Corrupted",
                "Note",
            ),
            (
                "Редкость: Редкий",
                "Путевой камень (Ур. 15)",
                [
                    "Доступно возрождений",
                    "Редкость предметов",
                    "Размер групп монстров",
                    "Редкость монстров",
                    "Эффективность монстров",
                    "Шанс выпадения путевого камня",
                ],
                "Префикс \"X\" (Уровень: 1)",
                "Осквернено",
                "Примечание",
            ),
            (
                "아이템 희귀도: 희귀",
                "경로석 (15등급)",
                ["부활 횟수", "아이템 희귀도", "무리 규모", "몬스터 희귀도", "몬스터 효율", "경로석 출현 확률"],
                "접두어 속성 부여 \"X\" (등급: 1)",
                "타락",
                "메모",
            ),
            (
                "稀有度: 稀有",
                "換界石（階級 15）",
                ["可用的復活數", "物品稀有度", "怪群大小", "怪物稀有度", "怪物效能", "換界石掉落機率"],
                "前綴 \"X\" (階層：1)",
                "已汙染",
                "備註",
            ),
            (
                "Seltenheit: Selten",
                "Wegstein (Level 15)",
                [
                    "Wiederbelebungen verfügbar",
                    "Gegenstandsseltenheit",
                    "Monstergruppengröße",
                    "Monsterseltenheit",
                    "Monster-Schlagkraft",
                    "Chance auf fallen gelassene Wegsteine",
                ],
                "Präfix-Modifikator \"X\" (Level: 1)",
                "Verderbt",
                "Hinweis",
            ),
            (
                "Rareza: Raro",
                "Piedra guía (grado 15)",
                [
                    "Resurrecciones disponibles",
                    "Rareza de objetos",
                    "Tamaño de los grupos de monstruos",
                    "Rareza de los monstruos",
                    "Efectividad de los monstruos",
                    "Probabilidad de que caigan piedras guía",
                ],
                "Mod. de prefijo \"X\" (Grado: 1)",
                "Corrupto",
                "Nota",
            ),
            (
                "Rareté\u{a0}: Rare",
                "Pierre de téléportation (Palier 15)",
                [
                    "Résurrections disponibles",
                    "Rareté des objets",
                    "Taille des Groupes\u{a0}",
                    "Rareté des Monstres",
                    "Efficacité des Monstres ",
                    "Chances de trouver des Pierres de téléportation",
                ],
                "Préfixe : « X » (Palier : 1)",
                "Corrompu",
                "Commentaire",
            ),
            (
                "レアリティ: レア",
                "ウェイストーン (ティア15)",
                [
                    "復活が利用可能",
                    "アイテムレアリティ",
                    "パックサイズ",
                    "モンスターレアリティ",
                    "モンスターエフェクティブ",
                    "ウェイストーンドロップ確率",
                ],
                "プレフィックスモッド \"X\" (ティア: 1)",
                "コラプト状態",
                "メモ",
            ),
            (
                "Raridade: Raro",
                "Pedra-guia (Nível 15)",
                [
                    "Renascimentos Disponíveis",
                    "Raridade de Itens",
                    "Tamanho de Grupos de Monstros",
                    "Raridade de Monstros",
                    "Efetividade dos Monstros",
                    "Chance de obtenção de Pedra-guia",
                ],
                "Modificador de Prefixo \"X\" (Nível: 1)",
                "Corrompido",
                "Nota",
            ),
            (
                "ความหายาก: แรร์",
                "ศิลานำทาง (ระดับ 15)",
                [
                    "จำนวนสิทธิ์คืนชีพ",
                    "ระดับความหายากของไอเทม",
                    "ขนาดกองมอนสเตอร์",
                    "ระดับความหายากของมอนสเตอร์",
                    "ประสิทธิภาพของมอนสเตอร์",
                    "โอกาสดรอปศิลานำทาง",
                ],
                "ม็อดพรีฟิกซ์ \"X\" (อันดับ: 1)",
                "มีมลทิน",
                "หมายเหตุ",
            ),
        ];
        for (rarity, base, labels, header, corrupted, note) in clients {
            let props: String = labels.iter().zip([1, 31, 14, 22, 18, 85]).map(|(l, v)| format!("{l}: +{v}% (augmented)\n")).collect();
            let text = format!("Class: X\n{rarity}\nDark Path\n{base}\n--------\n{props}--------\n{{ {header} }}\nText: 5% more\n--------\n{corrupted}\n--------\n{note}: ~price 2 divine\n");
            let w = parse(&text).unwrap_or_else(|| panic!("{base} was not recognised"));
            assert_eq!((w.name.as_str(), w.tier, w.rarity), ("Dark Path", 15, Rarity::Rare), "{base}");
            assert_eq!(w.values, [31, 14, 22, 18, 85], "{base}");
            assert_eq!((w.revives, w.mods, w.corrupted), (Some(1), Some(1), true), "{base}");
            assert_eq!(w.note.as_deref(), Some("~price 2 divine"), "{base}");
        }
    }

    /// All languages are matched at once, so one label must never mean two things.
    #[test]
    fn labels_are_unambiguous() {
        let mut groups: Vec<&[&str]> = PROPS.iter().map(|p| p.text_labels).collect();
        groups.extend([&REVIVE_LABELS[..], &NOTE_LABELS]);
        for (i, a) in groups.iter().enumerate() {
            for b in &groups[i + 1..] {
                assert!(a.iter().all(|label| !b.contains(label)), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn other_items_and_garbage_are_rejected() {
        for text in [
            "",
            "hello",
            "Waystone (Tier 15)",
            "Item Class: Boots\nRarity: Rare\nDoom Track\nSandals\n--------\nItem Level: 80\n",
            "Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier abc)\n--------\nItem Level: 1\n",
            "Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier 99999999999)\n--------\nItem Level: 1\n",
        ] {
            assert!(parse(text).is_none(), "{text:?}");
        }
    }
}
