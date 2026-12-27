//! Parses the text the game puts on the clipboard after Ctrl+C over an item.
//!
//! The game copies items in the language of its client, so the labels below cover all ten of them,
//! in this order: English, Russian, Korean, Traditional Chinese, German, Spanish, French, Japanese,
//! Portuguese, Thai. A word that several languages share is written once. The strings come from
//! Exiled Exchange 2.

use super::text::{labelled, split_label, Inside, Line};
use super::{Gear, Item, Kind, ModLine, Rarity};

const RARITY_LABELS: [&str; 10] =
    ["Rarity", "Редкость", "아이템 희귀도", "稀有度", "Seltenheit", "Rareza", "Rareté", "レアリティ", "Raridade", "ความหายาก"];
const NORMAL: [&str; 6] = ["Normal", "Обычный", "일반", "中", "ノーマル", "ปกติ"];
const MAGIC: [&str; 9] = ["Magic", "Волшебный", "마법", "魔法", "Magisch", "Mágico", "Magique", "マジック", "เมจิก"];
const RARE: [&str; 8] = ["Rare", "Редкий", "희귀", "稀有", "Selten", "Raro", "レア", "แรร์"];
const UNIQUE: [&str; 8] = ["Unique", "Уникальный", "고유", "傳奇", "Einzigartig", "Único", "ユニーク", "ยูนิค"];
const CURRENCY: [&str; 10] =
    ["Currency", "Валюта", "화폐", "通貨", "Währung", "Objetos monetarios", "Objet monétaire", "カレンシー", "Moeda", "เงินตรา"];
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
    let header = sections.next()?;
    let gear = Gear::recognise(&header);
    let base_of = |section: &[&str]| match &gear {
        // The name of the type is the last line there is before the first section ends.
        Some(gear) => {
            let line = section.last().filter(|line| labelled(line, &RARITY_LABELS).is_none() && !gear.is_unusable(line))?;
            Some((section.len() - 1, Kind::Gear(gear.of_type(line))))
        }
        None => section.iter().enumerate().rev().find_map(|(i, line)| Some((i, Kind::recognise(line)?))),
    };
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
    match kind {
        Kind::Good(_) | Kind::Piece(_) => {}
        _ if rarity == Rarity::Currency => return None,
        // It is found by its name, and nobody knows the names yet.
        Kind::Gear(_) if rarity == Rarity::Unique => return None,
        _ => {}
    }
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
    if let Kind::Gear(gear) = &mut item.kind {
        gear.finish(item.rarity, item.corrupted, item.unidentified);
    }
    Some(item)
}

fn read_section(item: &mut Item, section: &[&str]) {
    let mut inside = Inside::Nothing;
    let mut rest = section;
    while let [line, after @ ..] = rest {
        rest = after;
        if line.starts_with('{') {
            // The French client writes both `Préfixe` and `Modificateur de préfixe`.
            let header = line.to_lowercase();
            let is_one_of = |known: &[&str]| known.iter().any(|known| header.contains(&known.to_lowercase()));
            inside = if is_one_of(&IMPLICIT_HEADERS) { Inside::Implicit } else { Inside::Modifier };
            if is_one_of(&MOD_HEADERS) {
                item.mods = Some(item.mods.unwrap_or(0) + 1);
            }
            item.kind.rules_mut().header(line);
            continue;
        }
        match item.kind.rules_mut().read(line, after, inside) {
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
    [
        (&NORMAL[..], Rarity::Normal),
        (&MAGIC, Rarity::Magic),
        (&RARE, Rarity::Rare),
        (&UNIQUE, Rarity::Unique),
        (&CURRENCY, Rarity::Currency),
    ]
    .into_iter()
    .find_map(|(names, rarity)| names.contains(&name).then_some(rarity))
}

/// The line may also carry the tier: `Unidentified (Tier 3)`.
pub(super) fn is_unidentified(line: &str) -> bool {
    let word = line.split(['(', '（']).next().unwrap_or(line).trim_end();
    UNIDENTIFIED.contains(&word)
}

#[cfg(test)]
mod tests;
