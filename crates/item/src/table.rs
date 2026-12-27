//! What the game knows about tablets: their names, pictures and modifiers. The table is written by
//! `examples/tablet_data.rs` to `tablets.txt`, and its texts come from Exiled Exchange 2.

use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("tablets.txt");

/// A type of tablets, or a unique one.
#[derive(Debug, PartialEq, Eq)]
pub struct Named {
    /// The path of the picture on the server of the game.
    pub picture: &'static str,
    /// In every language of the client; the first one is English, and trade knows only that.
    names: Vec<&'static str>,
}

impl Named {
    pub fn name(&self) -> &'static str {
        self.names[0]
    }
}

/// A modifier that trade can search for.
#[derive(Debug)]
pub struct Stat {
    /// Trade has more than one number for some modifiers that read the same in the game.
    pub ids: Vec<u32>,
    pub lower_is_better: bool,
    /// Two characters for the columns.
    pub code: &'static str,
    pub label: &'static str,
    /// The English text: `#% increased Pack Size in Map`.
    pub text: String,
    /// `false`: a tablet either has this modifier or does not.
    pub has_value: bool,
}

/// One of the texts of a modifier.
struct Form {
    /// The index of the modifier in `stats`.
    stat: usize,
    reading: Reading,
    /// The numbers that are a part of the text: "up to 100%". `None` where any number may be.
    fixed: Vec<Option<i32>>,
}

/// Where the value of the modifier is.
#[derive(Clone, Copy)]
enum Reading {
    /// The number with this index. `10% reduced` is -10 of the same modifier.
    Number {
        index: usize,
        negative: bool,
    },
    Always(i32),
}

struct Tables {
    types: Vec<Named>,
    uniques: Vec<Named>,
    stats: Vec<Stat>,
    /// The text without its numbers → the modifiers that read like this.
    forms: HashMap<String, Vec<Form>>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut t = Tables { types: Vec::new(), uniques: Vec::new(), stats: Vec::new(), forms: HashMap::new() };
        for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
            let mut fields = line.split('\t');
            let mut next = || fields.next().unwrap_or_default();
            match next() {
                kind @ ("base" | "unique") => {
                    let named = Named { picture: next(), names: fields.collect() };
                    if kind == "base" { &mut t.types } else { &mut t.uniques }.push(named);
                }
                "stat" => t.stats.push(Stat {
                    ids: next().split(',').filter_map(|id| id.parse().ok()).collect(),
                    lower_is_better: next() == "less",
                    code: next(),
                    label: next(),
                    text: next().replace("\\n", "\n"),
                    has_value: false,
                }),
                kind => {
                    let Some(stat) = t.stats.last_mut() else { continue };
                    stat.has_value |= kind == "+";
                    let (key, form) = form(t.stats.len() - 1, kind, &next().replace("\\n", " "));
                    t.forms.entry(key).or_default().push(form);
                }
            }
        }
        // "Four Abysses" may differ from any other number of them only by the number.
        for forms in t.forms.values_mut().filter(|forms| forms.len() > 1) {
            forms.sort_by_key(|f| f.fixed.iter().filter(|n| n.is_none()).count());
        }
        t
    })
}

/// Reads the table ahead. It takes a few milliseconds, and otherwise the panel would wait for them.
pub fn preload() {
    tables();
    super::good::preload();
    super::gear::preload();
    super::piece::preload();
}

fn form(stat: usize, kind: &str, text: &str) -> (String, Form) {
    let (key, numbers) = outline(&text.replace('#', "0"));
    let mut fixed: Vec<Option<i32>> = numbers.into_iter().map(Some).collect();
    let reading = match kind.strip_prefix('=') {
        Some(value) => Reading::Always(value.parse().unwrap_or(1)),
        None => {
            let index = outline(text.split('#').next().unwrap_or_default()).1.len();
            fixed[index] = None;
            Reading::Number { index, negative: kind == "-" }
        }
    };
    (key, Form { stat, reading, fixed })
}

/// The text without what may differ from one tablet to another, and the numbers it had.
/// `+7% increased` → `#% increased`, 7
fn outline(text: &str) -> (String, Vec<i32>) {
    let mut result = String::with_capacity(text.len());
    let mut numbers = Vec::new();
    for word in text.split_whitespace() {
        if !result.is_empty() {
            result.push(' ');
        }
        let mut rest = word;
        while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
            let end = rest[start..].find(|c: char| !c.is_ascii_digit() && c != '.').map_or(rest.len(), |i| start + i);
            // The point at the end belongs to the sentence.
            let digits = rest[start..end].trim_end_matches('.');
            let before = rest[..start].strip_suffix(['+', '-']);
            let sign = if before.is_some() && rest[..start].ends_with('-') { -1.0 } else { 1.0 };
            result += before.unwrap_or(&rest[..start]);
            result.push('#');
            numbers.push((sign * digits.parse::<f64>().unwrap_or(0.0)).round() as i32);
            rest = &rest[start + digits.len()..];
        }
        result += rest;
    }
    (result.to_lowercase(), numbers)
}

pub fn stats() -> &'static [Stat] {
    &tables().stats
}

/// The type of the tablet whose name is in this line, and that name as the client writes it. The
/// name of a magic tablet has words around the type.
pub fn type_in(line: &str) -> Option<(&'static Named, &'static str)> {
    tables().types.iter().find_map(|t| Some((t, *t.names.iter().find(|name| line.contains(**name))?)))
}

pub fn type_named(english: &str) -> Option<&'static Named> {
    tables().types.iter().find(|t| t.name() == english)
}

pub fn types() -> &'static [Named] {
    &tables().types
}

pub fn unique(name: &str) -> Option<&'static Named> {
    tables().uniques.iter().find(|u| u.names.contains(&name))
}

/// The names and the paths of all pictures.
pub fn pictures() -> impl Iterator<Item = (&'static str, &'static str)> {
    tables().types.iter().chain(&tables().uniques).map(|t| (t.name(), t.picture))
}

/// Finds the modifier with this text, in any language: its index in `stats` and its value.
pub fn read(text: &str) -> Option<(usize, i32)> {
    let (key, numbers) = outline(text);
    let fits = |form: &&Form| form.fixed.iter().zip(&numbers).all(|(fixed, number)| fixed.is_none_or(|n| n == *number));
    let form = tables().forms.get(&key)?.iter().find(fits)?;
    let value = match form.reading {
        Reading::Always(value) => value,
        Reading::Number { index, negative } => numbers.get(index).copied()? * if negative { -1 } else { 1 },
    };
    Some((form.stat, value))
}

/// The same for a modifier of a listing, whose number on trade is known.
pub fn read_listed(id: u32, text: &str) -> Option<(usize, i32)> {
    let read = read(text);
    match stats().iter().position(|s| s.ids.contains(&id)) {
        // An unknown text still has a known number.
        Some(stat) => Some((stat, read.map(|(_, value)| value).or_else(|| outline(text).1.first().copied()).unwrap_or(1))),
        None => read,
    }
}

/// Part of the line that tells how many maps the tablet is good for, in every language. Some of
/// them put it on the line with the effect of the tablet.
const USES: [&str; 14] = [
    "uses remaining",
    "use remaining",
    "Осталось зарядов",
    "잔여 사용 횟수",
    "次使用",
    "Nutzungen übrig",
    "Nutzung übrig",
    "usos restantes",
    "uso restante",
    "utilisations restantes",
    "utilisation restante",
    "残り使用",
    "utilizações",
    "utilização",
];
const USES_THAI: &str = "เหลือการใช้งานอีก";

/// `Adds Ritual Altars to a Map 10 uses remaining` → 10
pub fn uses_in(line: &str) -> Option<i32> {
    if !USES.iter().chain(&[USES_THAI]).any(|phrase| line.contains(phrase)) {
        return None;
    }
    outline(line).1.last().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> (&'static str, i32) {
        let (stat, value) = read(text).unwrap_or_else(|| panic!("not found: {text}"));
        (stats()[stat].label, value)
    }

    /// Everything tablets could have in December 2026, one modifier on every line.
    #[test]
    fn every_modifier_is_known() {
        let all = include_str!("../tests/tablet_modifiers.txt");
        assert!(all.lines().count() > 90);
        for line in all.lines() {
            let (stat, _) = read(line).unwrap_or_else(|| panic!("not found: {line}"));
            assert!(stats()[stat].label.chars().count() <= 22, "{} needs a shorter name", stats()[stat].label);
        }
    }

    #[test]
    fn a_modifier_is_found_with_its_value() {
        assert_eq!(found("7% increased Pack Size in Map"), ("Pack Size", 7));
        assert_eq!(found("Map contains an additional Shrine"), ("Shrines", 1));
        assert_eq!(found("Map contains 2 additional Shrines"), ("Shrines", 2));
        assert_eq!(found("Rerolling Favours at Ritual Altars in Map costs 25% reduced Tribute"), ("Reroll Cost", -25));
        assert_eq!(found("Delirium Fog in Map dissipates 22% slower"), ("Fog Dissipation", -22));
        assert_eq!(found("Verisium Remnants have +30% chance to add an additional Runic Modifier in Map"), ("Runic Modifiers", 30));
        assert_eq!(found("Abyss Pits in Map are twice as likely to have Rewards"), ("Pit Rewards", 1));
        let pits = "Abyssal Monsters have 9% increased Effectiveness for each closed Pit, up to 100%";
        assert_eq!(found(pits), ("Pit Effectiveness", 9));
        assert_eq!(found("6% увеличение размера групп монстров на карте").1, 6);
        assert!(read("Players are Cursed with Temporal Chains").is_none());
        assert!(read("").is_none());
    }

    /// The data these texts come from has the wrong sign for them.
    #[test]
    fn what_increases_is_positive_in_every_language() {
        for (text, label, value) in [
            ("マップのデリリウムの霧がスポーンさせる割れた鏡の破片の数が19%増加する", "Mirror Shards", 19),
            ("地圖中的譫妄會增加22%玩家的譫妄程度", "Deliriousness", 22),
        ] {
            assert_eq!(read(text).map(|(stat, value)| (stats()[stat].label, value)), Some((label, value)), "{text}");
        }
    }

    #[test]
    fn no_text_means_two_modifiers() {
        for forms in tables().forms.values() {
            for (i, form) in forms.iter().enumerate() {
                let same = forms[..i].iter().find(|f| f.fixed == form.fixed && f.stat != form.stat);
                assert_eq!(same.map(|other| [other, form].map(|f| stats()[f.stat].label)), None);
            }
        }
        assert_eq!(found("Mapa contém 3 Abismos adicionais"), ("Abysses", 3));
    }

    #[test]
    fn modifiers_without_a_value_are_told_apart() {
        let has_value = |text: &str| stats()[read(text).unwrap().0].has_value;
        assert!(has_value("Map contains an additional Shrine") && !has_value("Map also counts as a Water Map"));
        assert!(!has_value("Abyss Pits in Map are twice as likely to have Rewards"));
    }

    #[test]
    fn a_listed_modifier_is_found_by_its_number() {
        let (stat, value) = read_listed(2017682521, "a new text with 12 in it").unwrap();
        assert_eq!((stats()[stat].label, value), ("Pack Size", 12));
        assert!(read_listed(1, "a new text").is_none());
    }

    #[test]
    fn names_are_found_in_every_language() {
        assert_eq!(types().len(), 8);
        for t in types() {
            assert_eq!(t.names.len(), 10);
            for name in &t.names {
                let (found, _) = type_in(&format!("Teeming {name} of Shrines")).unwrap();
                assert_eq!(found, t, "{name}");
            }
        }
        assert_eq!(unique("Wraeclast Besieged").unwrap().name(), "Wraeclast Besieged");
        assert!(type_in("Waystone (Tier 15)").is_none() && unique("Doom Track").is_none());
        assert_eq!(pictures().count(), 18);
        assert!(pictures().all(|(_, path)| path.starts_with("/gen/image/") && path.ends_with(".png")));
    }

    #[test]
    fn uses_are_read_in_every_language() {
        for line in [
            "7 uses remaining",
            "Осталось зарядов - 7",
            "지도에 저세상 균열 1개 추가, 잔여 사용 횟수 7회",
            "剩餘7次使用",
            "剩餘7次使用次數",
            "7 Nutzungen übrig",
            "Agrega Irradiado a un mapa 7 usos restantes",
            "7 utilisations restantes",
            "残り使用回数 7回",
            "残り使用可能回数 7回",
            "Restam 7 utilizações",
            "เพิ่ม แท่นพิธีกรรม ลงไปในแผนที่ เหลือการใช้งานอีก 7 ครั้ง",
        ] {
            assert_eq!(uses_in(line), Some(7), "{line}");
        }
        assert_eq!(uses_in("1 use remaining"), Some(1));
        assert_eq!(uses_in("Item Level: 84"), None);
    }
}
