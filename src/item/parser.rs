//! Parses the text the game puts on the clipboard after Ctrl+C over an item.
//!
//! The game copies items in the language of its client, so the labels below cover all ten of them,
//! in this order: English, Russian, Korean, Traditional Chinese, German, Spanish, French, Japanese,
//! Portuguese, Thai. A word that several languages share is written once. The strings come from
//! Exiled Exchange 2.

use super::text::{labelled, split_label, Inside, Line};
use super::{Item, Kind, ModLine, Rarity};

const RARITY_LABELS: [&str; 10] =
    ["Rarity", "Редкость", "아이템 희귀도", "稀有度", "Seltenheit", "Rareza", "Rareté", "レアリティ", "Raridade", "ความหายาก"];
const NORMAL: [&str; 6] = ["Normal", "Обычный", "일반", "中", "ノーマル", "ปกติ"];
const MAGIC: [&str; 9] = ["Magic", "Волшебный", "마법", "魔法", "Magisch", "Mágico", "Magique", "マジック", "เมจิก"];
const RARE: [&str; 8] = ["Rare", "Редкий", "희귀", "稀有", "Selten", "Raro", "レア", "แรร์"];
const UNIQUE: [&str; 9] = ["Unique", "Уникальный", "고유", "傳奇", "Einzigartig", "Único", "Unique", "ユニーク", "ยูนิค"];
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

/// They describe the type itself, not this very item.
const IMPLICIT_HEADERS: [&str; 10] = [
    "Implicit Modifier",
    "Собственное свойство",
    "고정 속성 부여",
    "固定詞綴",
    "Impliziter Modifikator",
    "Mod. implícito",
    "Modificateur Implicite",
    "暗黙モッド",
    "Modificador Implícito",
    "ม็อดแฝง",
];

/// Returns `None` when the text is not an item that can be priced.
pub fn parse(text: &str) -> Option<Item> {
    let text = text.replace('\u{200b}', "");
    let mut sections = text.split("--------").map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>());
    let base_of = |section: &[&str]| section.iter().enumerate().rev().find_map(|(i, line)| Some((i, Kind::recognise(line)?)));
    let header = sections.next()?;
    let (plate, (base_index, kind)) = match base_of(&header) {
        Some(base) => (header.clone(), base),
        // With "You cannot use this item" the name and the base type move to the second section.
        None => {
            let second = sections.next()?;
            let base = base_of(&second)?;
            (second, base)
        }
    };
    let body: Vec<Vec<&str>> = sections.filter(|s| !s.is_empty()).collect();
    if body.is_empty() {
        return None;
    }

    let rarity = header.iter().find_map(|l| labelled(l, &RARITY_LABELS)).and_then(rarity_of)?;
    // A rare item has its own name on the line before the base type.
    let own_name = base_index.checked_sub(1).map(|i| plate[i]).filter(|l| labelled(l, &RARITY_LABELS).is_none());
    let lines = header.iter().chain(&plate).chain(body.iter().flatten());
    let mut item = Item {
        identity: lines.filter(|l| labelled(l, &NOTE_LABELS).is_none()).copied().collect::<Vec<_>>().join("\n"),
        name: own_name.unwrap_or(plate[base_index]).to_string(),
        rarity,
        corrupted: false,
        unidentified: false,
        mods: None,
        mod_lines: Vec::new(),
        note: None,
        kind,
    };
    if let (Rarity::Unique, Some(name)) = (rarity, own_name) {
        item.kind.rules_mut().set_unique_name(name);
    }
    for section in &body {
        read_section(&mut item, section);
    }
    Some(item)
}

fn read_section(item: &mut Item, section: &[&str]) {
    let mut inside = Inside::Nothing;
    let mut rest = section;
    while let [line, after @ ..] = rest {
        rest = after;
        if line.starts_with('{') {
            inside = if IMPLICIT_HEADERS.iter().any(|h| line.contains(h)) { Inside::Implicit } else { Inside::Modifier };
            if MOD_HEADERS.iter().any(|h| line.contains(h)) {
                item.mods = Some(item.mods.unwrap_or(0) + 1);
            }
            continue;
        }
        match item.kind.rules_mut().read(line, after.first().copied(), inside) {
            Line::Known => {}
            Line::Modifier { text, stat, lines } => {
                item.mod_lines.push(ModLine::new(text, stat));
                rest = &after[lines - 1..];
            }
            Line::Unknown => read_common(item, line),
        }
    }
}

/// What a line may say about an item of any kind.
fn read_common(item: &mut Item, line: &str) {
    if let Some((label, value)) = split_label(line) {
        if NOTE_LABELS.contains(&label) {
            item.note = Some(value.to_string());
        }
    } else if CORRUPTED.contains(&line) {
        item.corrupted = true;
    } else if is_unidentified(line) {
        item.unidentified = true;
    }
}

fn rarity_of(name: &str) -> Option<Rarity> {
    [(&NORMAL[..], Rarity::Normal), (&MAGIC, Rarity::Magic), (&RARE, Rarity::Rare), (&UNIQUE, Rarity::Unique)]
        .into_iter()
        .find_map(|(names, rarity)| names.contains(&name).then_some(rarity))
}

/// The line may also carry the tier: `Unidentified (Tier 3)`.
fn is_unidentified(line: &str) -> bool {
    let word = line.split(['(', '（']).next().unwrap_or(line).trim_end();
    UNIDENTIFIED.contains(&word)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::waystone::{PROPS, REVIVE_LABELS};
    use crate::item::Waystone;

    const RARE_8_MOD: &str = "Item Class: Waystones\r\nRarity: Rare\r\nTranquil Progression\r\nWaystone (Tier 15)\r\n--------\r\nMonster Level: 79\r\nRevives Available: 0 (augmented)\r\nItem Rarity: +12% (augmented)\r\nPack Size: +29% (augmented)\r\nMonster Rarity: +19% (augmented)\r\nMonster Effectiveness: +26% (augmented)\r\nWaystone Drop Chance: +100% (augmented)\r\n--------\r\nItem Level: 81\r\n--------\r\n{ Prefix Modifier \"Puncturing\" (Tier: 1) }\r\nMonsters have 18(15-20)% chance to inflict Bleeding on Hit\r\n{ Prefix Modifier \"Venomous\" (Tier: 1) }\r\nMonsters have 30(27-33)% chance to Poison on Hit\r\n{ Prefix Modifier \"Destructive\" (Tier: 1) }\r\nMonsters have 232(200-240)% increased Critical Hit Chance\r\nMonsters have +24(21-25)% Critical Damage Bonus\r\n{ Prefix Modifier \"Shattering\" (Tier: 1) }\r\nMonsters Break Armour equal to 29(25-30)% of Physical Damage dealt\r\n{ Suffix Modifier \"of Shocking\" (Tier: 1) }\r\nArea has patches of Shocked Ground — Unscalable Value\r\n{ Suffix Modifier \"of Fatigue\" (Tier: 1) }\r\nPlayers have 27(30-25)% less Cooldown Recovery Rate\r\n{ Suffix Modifier \"of Evasion\" (Tier: 1) }\r\nMonsters are Evasive\r\n{ Suffix Modifier \"of the Unwavering\" (Tier: 1) }\r\nMonsters have 76(70-79)% increased Ailment Threshold\r\nMonsters have 69(60-69)% increased Stun Threshold\r\n--------\r\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\r\n--------\r\nCorrupted\r\n";

    /// The item and what only waystones have.
    fn stone(text: &str) -> (Item, Waystone) {
        let item = parse(text).unwrap();
        let stone = item.waystone().unwrap().clone();
        (item, stone)
    }

    #[test]
    fn rare_with_eight_mods() {
        let (w, stone) = stone(RARE_8_MOD);
        assert_eq!((w.name.as_str(), w.title(), stone.tier, w.rarity), ("Tranquil Progression", "Tranquil Progression", 15, Rarity::Rare));
        assert_eq!(stone.values, [12, 29, 19, 26, 100]);
        assert_eq!((w.mods, stone.revives), (Some(8), Some(0)));
        assert!(w.corrupted && !w.unidentified);
        assert_eq!(w.note, None);
        assert_eq!(w.mod_lines.len(), 10);
        assert_eq!(w.mod_lines[0].text, "Monsters have 18% chance to inflict Bleeding on Hit");
        assert_eq!(w.mod_lines[0].template, "Monsters have #% chance to inflict Bleeding on Hit");
        assert_eq!(w.mod_lines[5].text, "Area has patches of Shocked Ground");
    }

    #[test]
    fn unusable_item_layout() {
        let text = "Item Class: Waystones\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\n--------\nDark Path\nWaystone (Tier 11)\n--------\nPack Size: +20%\n--------\nUnmodifiable\n";
        let (w, path) = stone(text);
        assert_eq!((w.name.as_str(), path.tier, path.values[1], w.corrupted), ("Dark Path", 11, 20, true));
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
        let (w, vector) = stone("Item Class: Waystones\nRarity: Rare\nTwisted Vector\nWaystone (Tier 14)\n--------\nRevives Available: 2\nPack Size: +9%\n--------\nItem Level: 82\n--------\n20% more Monster Life\n--------\nNote: ~b/o 3 exalted\n");
        assert_eq!(w.mods, None);
        assert_eq!(vector.values, [0, 9, 0, 0, 0]);
        assert_eq!(w.note.as_deref(), Some("~b/o 3 exalted"));
        assert!(!w.corrupted);
    }

    #[test]
    fn magic_name_wraps_the_base() {
        let text = "Item Class: Waystones\nRarity: Magic\nFleeting Waystone (Tier 12) of Evasion\n--------\nMonster Level: 76\n--------\nItem Level: 76\n";
        let (w, fleeting) = stone(text);
        assert_eq!((fleeting.tier, w.rarity), (12, Rarity::Magic));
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
            let (w, path) = stone(&text);
            assert_eq!((w.name.as_str(), path.tier, w.rarity), ("Dark Path", 15, Rarity::Rare), "{base}");
            assert_eq!(path.values, [31, 14, 22, 18, 85], "{base}");
            assert_eq!((path.revives, w.mods, w.corrupted), (Some(1), Some(1), true), "{base}");
            assert_eq!(w.note.as_deref(), Some("~price 2 divine"), "{base}");
        }
    }

    const RARE_TABLET: &str = "Item Class: Tablet\r\nRarity: Rare\r\nPlanar Challenge\r\nDelirium Tablet\r\n--------\r\nItem Level: 84\r\n--------\r\n{ Implicit Modifier }\r\nAdds a Mirror of Delirium to a Map\r\n7 uses remaining\r\n--------\r\n{ Prefix Modifier \"Breeding\" }\r\n7(5-7)% increased Pack Size in Map\r\n{ Prefix Modifier \"Teeming\" }\r\nMap has 36(30-40)% increased Magic Monsters\r\n{ Suffix Modifier \"of the Unending\" (Tier: 1) }\r\nDelirium Fog in Map dissipates 25(30-20)% slower\r\n{ Suffix Modifier \"of Novelty\" (Tier: 1) }\r\nNobody has seen 5(4-6) of these before\r\n--------\r\nCan be used in a personal Map Device to add modifiers to a Map.\r\n--------\r\nCorrupted\r\n--------\r\nNote: ~b/o 1 exalted\r\n";

    /// The name of every measure and the value.
    fn measured(item: &Item) -> Vec<(&'static str, i32)> {
        item.measures().into_iter().map(|(m, value)| (m.label(), value)).collect()
    }

    #[test]
    fn rare_tablet() {
        let item = parse(RARE_TABLET).unwrap();
        let tablet = item.tablet().unwrap();
        assert_eq!((item.name.as_str(), item.title(), item.noun()), ("Planar Challenge", "Delirium Tablet", "tablet"));
        assert_eq!((tablet.base.name(), tablet.unique, tablet.uses), ("Delirium Tablet", None, Some(7)));
        assert_eq!((item.rarity, item.mods, item.corrupted, item.unidentified), (Rarity::Rare, Some(4), true, false));
        assert_eq!(item.note.as_deref(), Some("~b/o 1 exalted"));
        assert_eq!(measured(&item), [("Uses left", 7), ("Pack Size", 7), ("Magic Monsters", 36), ("Fog Dissipation", -25)]);
        // An unknown modifier is shown, but cannot be searched for.
        let lines: Vec<(&str, bool)> = item.mod_lines.iter().map(|l| (l.text.as_str(), l.stat.is_some())).collect();
        assert_eq!(lines[0], ("7% increased Pack Size in Map", true));
        assert_eq!(lines[3], ("Nobody has seen 5 of these before", false));
        assert_eq!(lines.len(), 4);
    }

    #[test]
    fn tablets_of_other_rarities() {
        let tablet = |rarity: &str, name: &str, rest: &str| {
            let text = format!("Item Class: Tablet\nRarity: {rarity}\n{name}\n--------\nItem Level: 80\n--------\n{{ Implicit Modifier }}\nAdds Irradiated to a Map\n1 use remaining\n--------\n{rest}");
            parse(&text).unwrap()
        };
        let normal = tablet("Normal", "Irradiated Tablet", "Can be used in a personal Map Device.\n");
        assert_eq!((normal.rarity, normal.title(), measured(&normal)), (Rarity::Normal, "Irradiated Tablet", vec![("Uses left", 1)]));

        let magic = tablet("Magic", "Teeming Irradiated Tablet of Shrines", "{ Prefix Modifier }\nMap contains an additional Shrine\n");
        assert_eq!((magic.name.as_str(), magic.title()), ("Teeming Irradiated Tablet of Shrines", "Irradiated Tablet"));
        assert_eq!(measured(&magic)[1], ("Shrines", 1));

        let text = "{ Unique Modifier }\nCan only be applied to Precursor Tower Maps\nCompleting the Tower makes all nearby Maps accessible\n--------\nIt was meant to reach 100 floors\n";
        let unique = tablet("Unique", "The Grand Project\nIrradiated Tablet", text);
        assert_eq!((unique.title(), unique.tablet().unwrap().unique.unwrap().name()), ("The Grand Project", "The Grand Project"));
        assert_eq!((unique.mods, unique.mod_lines.len(), measured(&unique)[1]), (None, 1, ("Tower Maps", 1)));

        let unknown = tablet("Unique", "Irradiated Tablet", "Unidentified\n");
        assert!(unknown.unidentified && unknown.tablet().unwrap().unique.is_none());
    }

    #[test]
    fn a_tablet_copied_without_headers() {
        let text = "Item Class: Tablet\nRarity: Rare\nDoom Slab\nOverseer Tablet\n--------\nItem Level: 80\n--------\nEmpowers the Map Boss of a Map\n10 uses remaining\n--------\nMap contains an additional Shrine\nMap contains 2 additional Shrines\nMap Bosses grant 50% increased Experience\n--------\nCan be used in a personal Map Device.\n";
        let item = parse(text).unwrap();
        // Two modifiers may do the same.
        assert_eq!(measured(&item), [("Uses left", 10), ("Shrines", 3), ("Boss Experience", 50)]);
        assert_eq!((item.mods, item.mod_lines.len()), (None, 3));
    }

    /// The same tablet copied from every client.
    #[test]
    fn tablets_in_every_client_language() {
        let clients = [
            ("Rarity: Rare", "Breach Tablet", "Implicit Modifier", "Adds an Otherworldy Breach to a Map\n7 uses remaining", "Prefix Modifier", "6(5-7)% increased Pack Size in Map", "Rerolling Favours at Ritual Altars in Map costs 25(30-20)% reduced Tribute"),
            ("Редкость: Редкий", "Плитка Разлома", "Собственное свойство", "Добавляет Потусторонний Разлом на карту\nОсталось зарядов - 7", "Префикс", "6(5-7)% увеличение размера групп монстров на карте", "25(30-20)% уменьшение стоимости в дани для обновления наград в алтарях Ритуала на карте"),
            ("아이템 희귀도: 희귀", "균열 서판", "고정 속성 부여", "지도에 저세상 균열 1개 추가\n잔여 사용 횟수 7회", "접두어 속성 부여", "지도 내 무리 규모 6(5-7)% 증가", "지도 내 의식 제단에서 헌정품을 무작위 변경하는 데 소모되는 공물 점수 25(30-20)% 감소"),
            ("稀有度: 稀有", "裂痕碑牌", "固定詞綴", "在地圖內加入一個裂痕\n剩餘7次使用次數", "前綴", "增加6(5-7)%地圖內的怪物群大小", "減少25(30-20)%地圖內的祭祀神壇重骰所需的貢禮數量"),
            ("Seltenheit: Selten", "Riss-Tafel", "Impliziter Modifikator", "Fügt einer Karte einen Riss ins Jenseits hinzu\n7 Nutzungen übrig", "Präfix-Modifikator", "6(5-7)% erhöhte Gruppengröße in der Karte", "Das Würfeln von Gaben bei Ritual-Altären in der Karte kostet 25(30-20)% verringerten Tribut"),
            ("Rareza: Raro", "Tablilla de fisura", "Mod. implícito", "Agrega una fisura de otro mundo a un mapa 7 usos restantes", "Mod. de prefijo", "Tamaño de los grupos de monstruos del mapa aumentado un 6(5-7)%", "Aleatorizar favores en los altares de ritual en el mapa cuesta tributo reducido un 25(30-20)%"),
            ("Rareté\u{a0}: Rare", "Tablette de Brèche", "Modificateur Implicite", "Ajoute une Brèche à une Carte\n7 utilisations restantes", "Préfixe", "6(5-7)% d'Augmentation de la Taille des Groupes dans la Carte", "Dans la Carte, le coût en Tribut d'un tirage aléatoire de nouvelles Faveurs auprès d'un Autel de Rituel a 25(30-20)% de Réduction"),
            ("レアリティ: レア", "ブリーチの石板", "暗黙モッド", "マップに異世界からのブリーチを追加する\n残り使用可能回数 7回", "プレフィックスモッド", "マップのパックサイズが6(5-7)%増加する", "マップのリチュアルの祭壇で恩寵のリロールでコストとして消費するトリビュートが25(30-20)%減少する"),
            ("Raridade: Raro", "Tábua de Fenda", "Modificador Implícito", "Adiciona uma Fenda de Outro Mundo a um mapa\nRestam 7 utilizações", "Modificador de Prefixo", "Tamanho de grupos do mapa aumentado em 6(5-7)%", "Favores recriados em Altares Ritualísticos no mapa têm o custo de tributo reduzido em 25(30-20)%"),
            ("ความหายาก: แรร์", "แผ่นหินบรีช", "ม็อดแฝง", "เพิ่ม บรีชเหนือโลก ลงไปในแผนที่\nเหลือการใช้งานอีก 7 ครั้ง", "ม็อดพรีฟิกซ์", "เพิ่มขนาดกองมอนสเตอร์ ในแผนที่ 6(5-7)%", "การสุ่มของสนองบรรณาการที่ แท่นพิธีกรรม ในแผนที่มี ค่าบรรณาการ ลดลง 25(30-20)%"),
        ];
        for (rarity, base, implicit, uses, header, pack, reroll) in clients {
            let text = format!("Class: X\n{rarity}\nDark Path\n{base}\n--------\n{{ {implicit} }}\n{uses}\n--------\n{{ {header} \"X\" }}\n{pack}\n{{ {header} \"Y\" }}\n{reroll}\n");
            let item = parse(&text).unwrap_or_else(|| panic!("{base} was not recognised"));
            assert_eq!((item.title(), item.tablet().unwrap().base.name(), item.mods), (base, "Breach Tablet", Some(2)));
            assert_eq!(measured(&item), [("Uses left", 7), ("Pack Size", 6), ("Reroll Cost", -25)], "{base}");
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
            "Item Class: Currency\nRarity: Currency\nBreach Tablet\n--------\nStack Size: 1/10\n",
            "Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier abc)\n--------\nItem Level: 1\n",
            "Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier 99999999999)\n--------\nItem Level: 1\n",
        ] {
            assert!(parse(text).is_none(), "{text:?}");
        }
    }
}
