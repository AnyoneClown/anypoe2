//! Everything trade can search for on things to wear and to hold, and how the game writes it. The tables are written
//! by `examples/gear_data.rs`.
//!
//! Values are kept in hundredths, because some of them are as small as `+1.52% to Critical Hit Chance`.

use super::names::LANGUAGES;
use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("traits.txt");
/// The texts of each language. Only those of the player's client and the English ones of trade are ever read.
const TEXTS: [&str; LANGUAGES] = [
    include_str!("en.txt"),
    include_str!("ru.txt"),
    include_str!("ko.txt"),
    include_str!("cmn-Hant.txt"),
    include_str!("de.txt"),
    include_str!("es.txt"),
    include_str!("fr.txt"),
    include_str!("ja.txt"),
    include_str!("pt.txt"),
    include_str!("th.txt"),
];

/// Where an item has something from. The same words are another thing on trade when they come from somewhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The numbers above its modifiers, such as its damage.
    Property,
    /// What several of its modifiers give together.
    Sum,
    /// The prefixes and suffixes, also those that were fractured, desecrated or crafted: trade finds these too.
    Modifier,
    /// The same of a relic, which has modifiers of its own.
    Relic,
    Implicit,
    Skill,
    Rune,
    Enchant,
}

/// Something trade can search for.
#[derive(Debug)]
pub struct Trait {
    /// What trade calls it. Of several numbers an item can have only one, and any of them will do.
    pub ids: Vec<String>,
    pub source: Source,
    /// In English, with `#` in place of the value: `+#% to Fire Resistance`.
    pub text: String,
    pub lower_is_better: bool,
    /// `false`: an item either has it or does not.
    pub has_value: bool,
}

impl Trait {
    /// What every item has and hardly anybody looks for.
    pub fn is_minor(&self) -> bool {
        self.is_threshold() || self.source == Source::Property && self.ids[0] == "quality"
    }

    /// The level and the sockets of an item. A little less of them is not almost as good: it allows something else.
    pub fn is_threshold(&self) -> bool {
        self.source == Source::Property && matches!(self.ids[0].as_str(), "ilvl" | "total_augment_sockets")
    }
}

/// The numbers above the modifiers: the filter of trade, what it is called, and whether less is better.
pub(super) const PROPERTIES: [(&str, &str, bool); 15] = [
    ("dps", "Total DPS: #", false),
    ("pdps", "Physical DPS: #", false),
    ("edps", "Elemental DPS: #", false),
    ("aps", "Attacks per Second: #", false),
    ("crit", "Critical Hit Chance: #%", false),
    ("reload_time", "Reload Time: #", true),
    ("ar", "Armour: #", false),
    ("ev", "Evasion Rating: #", false),
    ("es", "Energy Shield: #", false),
    ("ward", "Runic Ward: #", false),
    ("block", "Block Chance: #%", false),
    ("spirit", "Spirit: #", false),
    ("total_augment_sockets", "Sockets: #", false),
    ("ilvl", "Item Level: #", false),
    ("quality", "Quality: #%", false),
];

const FIRE: u32 = 3372524247;
const COLD: u32 = 4220027924;
const LIGHTNING: u32 = 1671376347;
const CHAOS: u32 = 2923486259;
const ELEMENTAL: u32 = 2901986750;
const FIRE_COLD: u32 = 2915988346;
const FIRE_LIGHTNING: u32 = 3441501978;
const COLD_LIGHTNING: u32 = 4277795662;
const FIRE_CHAOS: u32 = 378817135;
const COLD_CHAOS: u32 = 3393628375;
const LIGHTNING_CHAOS: u32 = 3465022881;
const LIFE: u32 = 3299347043;
const MANA: u32 = 1050105434;
const STRENGTH: u32 = 4080418644;
const DEXTERITY: u32 = 3261801346;
const INTELLIGENCE: u32 = 328541901;
const ATTRIBUTES: u32 = 1379411836;
const STRENGTH_DEXTERITY: u32 = 538848803;
const STRENGTH_INTELLIGENCE: u32 = 1535626285;
const DEXTERITY_INTELLIGENCE: u32 = 2300185227;

/// A sum of trade.
pub(super) struct Sum {
    pub id: &'static str,
    text: &'static str,
    /// The numbers of what counts in it, and how many times.
    pub parts: &'static [(u32, i32)],
    /// Without one of these it says nothing new. Empty: any of the parts will do.
    pub needed: &'static [u32],
    /// How many of the parts there have to be.
    pub least: usize,
}

const AGAINST_CHAOS: [u32; 4] = [CHAOS, FIRE_CHAOS, COLD_CHAOS, LIGHTNING_CHAOS];

/// Whoever looks for resistances does not care which modifier they come from.
pub(super) const SUMS: [Sum; 5] = [
    // It is there for a single one too: another item with as much of the other elements is as good.
    Sum {
        id: "pseudo.pseudo_total_elemental_resistance",
        text: "+#% total Elemental Resistance",
        parts: &[
            (FIRE, 1),
            (COLD, 1),
            (LIGHTNING, 1),
            (ELEMENTAL, 3),
            (FIRE_COLD, 2),
            (FIRE_LIGHTNING, 2),
            (COLD_LIGHTNING, 2),
            (FIRE_CHAOS, 1),
            (COLD_CHAOS, 1),
            (LIGHTNING_CHAOS, 1),
        ],
        needed: &[],
        least: 1,
    },
    // Without any against Chaos, all resistances are the elemental ones.
    Sum {
        id: "pseudo.pseudo_total_resistance",
        text: "+#% total Resistance",
        parts: &[
            (CHAOS, 1),
            (FIRE, 1),
            (COLD, 1),
            (LIGHTNING, 1),
            (ELEMENTAL, 3),
            (FIRE_COLD, 2),
            (FIRE_LIGHTNING, 2),
            (COLD_LIGHTNING, 2),
            (FIRE_CHAOS, 2),
            (COLD_CHAOS, 2),
            (LIGHTNING_CHAOS, 2),
        ],
        needed: &AGAINST_CHAOS,
        least: 2,
    },
    // One Strength gives two Life, and one Intelligence two Mana. But nobody looks for Life on what has only Strength.
    Sum {
        id: "pseudo.pseudo_total_life",
        text: "+# total maximum Life",
        parts: &[(LIFE, 1), (STRENGTH, 2), (ATTRIBUTES, 2), (STRENGTH_DEXTERITY, 2), (STRENGTH_INTELLIGENCE, 2)],
        needed: &[LIFE],
        least: 2,
    },
    Sum {
        id: "pseudo.pseudo_total_mana",
        text: "+# total maximum Mana",
        parts: &[(MANA, 1), (INTELLIGENCE, 2), (ATTRIBUTES, 2), (STRENGTH_INTELLIGENCE, 2), (DEXTERITY_INTELLIGENCE, 2)],
        needed: &[MANA],
        least: 2,
    },
    Sum {
        id: "pseudo.pseudo_total_attributes",
        text: "+# total to Attributes",
        parts: &[
            (STRENGTH, 1),
            (DEXTERITY, 1),
            (INTELLIGENCE, 1),
            (ATTRIBUTES, 3),
            (STRENGTH_DEXTERITY, 2),
            (STRENGTH_INTELLIGENCE, 2),
            (DEXTERITY_INTELLIGENCE, 2),
        ],
        needed: &[],
        least: 2,
    },
];

/// What stands for something on an item that does not have it, because there it is the same.
pub(super) const INSTEAD: [(&str, &[&str]); 4] = [
    ("dps", &["pdps", "edps"]),
    ("pseudo.pseudo_total_resistance", &["pseudo.pseudo_total_elemental_resistance"]),
    ("pseudo.pseudo_total_life", &["explicit.stat_3299347043"]),
    ("pseudo.pseudo_total_mana", &["explicit.stat_1050105434"]),
];

/// The letters of the groups in the table, and what they are called on trade.
const GROUPS: [(char, &str); 9] = [
    ('e', "explicit"),
    ('f', "fractured"),
    ('d', "desecrated"),
    ('c', "crafted"),
    ('x', "sanctum"),
    ('i', "implicit"),
    ('s', "skill"),
    ('r', "rune"),
    ('n', "enchant"),
];
const IN_TABLE: [Source; 6] = [Source::Modifier, Source::Relic, Source::Implicit, Source::Skill, Source::Rune, Source::Enchant];

fn source_of(letter: char) -> Source {
    match letter {
        'x' => Source::Relic,
        'i' => Source::Implicit,
        's' => Source::Skill,
        'r' => Source::Rune,
        'n' => Source::Enchant,
        _ => Source::Modifier,
    }
}

struct Table {
    /// The properties, the sums, and then what is in the file.
    all: Vec<Trait>,
    /// For every line of the file: which one it is in `all` when it comes from each of `IN_TABLE`.
    lines: Vec<[Option<usize>; IN_TABLE.len()]>,
    /// Every number on trade, also those that need not be asked for.
    by_id: HashMap<String, usize>,
}

fn table() -> &'static Table {
    static ALL: OnceLock<Table> = OnceLock::new();
    ALL.get_or_init(|| {
        let property = |(id, text, lower_is_better): &(&str, &str, bool)| Trait {
            ids: vec![id.to_string()],
            source: Source::Property,
            text: text.to_string(),
            lower_is_better: *lower_is_better,
            has_value: true,
        };
        let sum = |sum: &Sum| Trait {
            ids: vec![sum.id.to_string()],
            source: Source::Sum,
            text: sum.text.to_string(),
            lower_is_better: false,
            has_value: true,
        };
        let mut table =
            Table { all: PROPERTIES.iter().map(property).chain(SUMS.iter().map(sum)).collect(), lines: Vec::new(), by_id: HashMap::new() };
        for (i, known) in table.all.iter().enumerate() {
            table.by_id.insert(known.ids[0].clone(), i);
        }
        for line in TABLE.lines().filter(|line| !line.starts_with("# ")) {
            let mut fields = line.split('\t');
            let (Some(numbers), Some(less), Some(text)) = (fields.next(), fields.next(), fields.next()) else { continue };
            let text = text.replace("\\n", "\n");
            let mut places = [None; IN_TABLE.len()];
            for (place, source) in places.iter_mut().zip(IN_TABLE) {
                // What has to be asked for, and everything that means the same.
                let (mut ids, mut all) = (Vec::new(), Vec::new());
                for (number, letters) in numbers.split(' ').filter_map(|token| token.rsplit_once(':')) {
                    let id = |group: &str| match number.starts_with(|c: char| c.is_ascii_digit()) {
                        true => format!("{group}.stat_{number}"),
                        false => format!("{group}.{number}"),
                    };
                    let groups = GROUPS.iter().filter(|(letter, _)| letters.contains(*letter) && source_of(*letter) == source);
                    let is_explicit = letters.contains('e');
                    for (letter, group) in groups {
                        // Trade finds the fractured, the desecrated and the crafted ones among the explicit ones.
                        if !(is_explicit && matches!(letter, 'f' | 'd' | 'c')) {
                            ids.push(id(group));
                        }
                        all.push(id(group));
                    }
                }
                if ids.is_empty() {
                    continue;
                }
                let at = table.all.len();
                *place = Some(at);
                table.by_id.extend(all.into_iter().map(|id| (id, at)));
                table.all.push(Trait { ids, source, text: text.clone(), lower_is_better: less == "-", has_value: text.contains('#') });
            }
            table.lines.push(places);
        }
        table
    })
}

/// Everything trade can search for. The place of each is the number in `Measure::Trait`.
pub fn traits() -> &'static [Trait] {
    &table().all
}

/// What trade calls by this id.
pub fn trait_of(id: &str) -> Option<usize> {
    table().by_id.get(id).copied()
}

/// One of the texts of a modifier.
struct Form {
    /// Its line in the table.
    line: usize,
    /// Which of its numbers are the value. Of two, such as the least and the most damage, trade takes the middle.
    value: Vec<usize>,
    is_negative: bool,
    /// The value of a text without one.
    always: i32,
    /// The numbers that are a part of the text. `None` where any number may be.
    fixed: Vec<Option<i32>>,
}

/// The text without its numbers → the modifiers that read like this.
type Forms = HashMap<String, Vec<Form>>;

fn forms(language: usize) -> &'static Forms {
    static FORMS: [OnceLock<Forms>; LANGUAGES] = [const { OnceLock::new() }; LANGUAGES];
    FORMS[language].get_or_init(|| {
        let mut forms = Forms::new();
        let mut line = 0;
        for text in TEXTS[language].lines() {
            let kind = text.chars().next();
            match kind {
                None => line += 1,
                Some('=') => {
                    let Some((value, text)) = text[1..].split_once('\t') else { continue };
                    let (key, numbers) = outline(&text.replace("\\n", " "));
                    let fixed = numbers.into_iter().map(Some).collect();
                    let always = value.parse::<i32>().unwrap_or(1) * 100;
                    forms.entry(key).or_default().push(Form { line, value: Vec::new(), is_negative: false, always, fixed });
                }
                Some(sign) => {
                    let text = text[1..].replace("\\n", " ");
                    let (key, numbers) = outline(&text.replace('#', "0"));
                    let mut fixed: Vec<Option<i32>> = numbers.into_iter().map(Some).collect();
                    let before = |at: usize| outline(&text[..at].replace('#', "0")).1.len();
                    let value: Vec<usize> = text.match_indices('#').map(|(at, _)| before(at)).filter(|i| *i < fixed.len()).collect();
                    value.iter().for_each(|i| fixed[*i] = None);
                    forms.entry(key).or_default().push(Form { line, value, is_negative: sign == '-', always: 0, fixed });
                }
            }
        }
        // "Gain 1 Rage" may be another modifier than any other number of them.
        for forms in forms.values_mut().filter(|forms| forms.len() > 1) {
            forms.sort_by_key(|form| form.fixed.iter().filter(|number| number.is_none()).count());
        }
        forms
    })
}

/// Reads the tables ahead that everybody needs. It takes a few milliseconds.
pub(super) fn preload() {
    table();
    forms(0);
}

/// The number at the beginning of the text in hundredths, and how long it is: `1,043.5` → 104350.
pub(super) fn number(text: &str) -> (i32, usize) {
    let digits = |from: usize| text[from..].bytes().take_while(u8::is_ascii_digit).count();
    let mut end = digits(0);
    let mut whole = text[..end].to_string();
    while text[end..].starts_with(',') && digits(end + 1) == 3 {
        whole += &text[end + 1..end + 4];
        end += 4;
    }
    let mut value = whole.parse::<i32>().unwrap_or(0).saturating_mul(100);
    if text[end..].starts_with('.') {
        let count = digits(end + 1);
        if count > 0 {
            let part = &text[end + 1..end + 1 + count.min(2)];
            value = value.saturating_add(part.parse::<i32>().unwrap_or(0) * if part.len() == 1 { 10 } else { 1 });
            end += 1 + count;
        }
    }
    (value, end)
}

/// The text without what may differ from one item to another, and the numbers it had, in hundredths.
/// `+7% increased` → `#% increased`, 700
fn outline(text: &str) -> (String, Vec<i32>) {
    let mut result = String::with_capacity(text.len());
    let mut numbers = Vec::new();
    for word in text.split_whitespace() {
        if !result.is_empty() {
            result.push(' ');
        }
        let mut rest = word;
        while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
            let (value, length) = number(&rest[start..]);
            let before = rest[..start].strip_suffix(['+', '-']);
            let sign = if before.is_some() && rest[..start].ends_with('-') { -1 } else { 1 };
            result += before.unwrap_or(&rest[..start]);
            result.push('#');
            numbers.push(sign * value);
            rest = &rest[start + length..];
        }
        result += rest;
    }
    (result.to_lowercase(), numbers)
}

/// Finds what this line of an item is on trade, and its value in hundredths.
pub fn read(language: usize, source: Source, text: &str) -> Option<(usize, i32)> {
    let column = IN_TABLE.iter().position(|known| *known == source)?;
    let (key, numbers) = outline(text);
    let fits = |form: &Form| form.fixed.iter().zip(&numbers).all(|(fixed, number)| fixed.is_none_or(|n| n == *number));
    let mut found = forms(language).get(&key)?.iter().filter(|form| fits(form));
    let (form, place) = found.find_map(|form| Some((form, table().lines.get(form.line)?[column]?)))?;
    let value = match form.value.as_slice() {
        [] => form.always,
        all @ ([_] | [_, _] | [_, _, _, _]) => {
            let sum: i32 = all.iter().filter_map(|i| numbers.get(*i)).sum();
            sum / all.len() as i32
        }
        [first, ..] => numbers.get(*first).copied()?,
    };
    Some((place, if form.is_negative { -value } else { value }))
}

/// The same for a modifier of a listing, whose number on trade is known: `stat.explicit.stat_1210760818`.
pub(super) fn read_listed(hash: &str, text: &str) -> Option<(usize, i32)> {
    let place = trait_of(hash.strip_prefix("stat.").unwrap_or(hash))?;
    let known = &table().all[place];
    let value = read(0, known.source, text).filter(|(other, _)| *other == place).map(|(_, value)| value);
    // An unknown text still has a known number.
    Some((place, value.or_else(|| outline(text).1.first().copied()).unwrap_or(100)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn found(source: Source, text: &str) -> (&'static str, &'static str, i32) {
        let (place, value) = read(0, source, text).unwrap_or_else(|| panic!("not found: {text}"));
        let known = &traits()[place];
        (known.ids[0].as_str(), known.text.as_str(), value)
    }

    #[test]
    fn numbers_are_read_as_the_game_writes_them() {
        for (text, value, length) in [
            ("7", 700, 1),
            ("1,043 more", 104_300, 5),
            ("1.2", 120, 3),
            ("3.45%", 345, 4),
            ("8.256", 825, 5),
            // The point belongs to the sentence, and the comma to a list.
            ("5. Then", 500, 1),
            ("89, 12", 8900, 2),
            ("1,04", 100, 1),
        ] {
            assert_eq!(number(text), (value, length), "{text}");
        }
    }

    #[test]
    fn a_modifier_is_found_with_its_value() {
        let life = ("explicit.stat_3299347043", "# to maximum Life", 15200);
        assert_eq!(found(Source::Modifier, "+152 to maximum Life"), life);
        assert_eq!(found(Source::Implicit, "+152 to maximum Life").0, "implicit.stat_3299347043");
        assert_eq!(found(Source::Modifier, "+4.4% to Critical Hit Chance").2, 440);
        // Trade takes the middle of the least and the most damage.
        assert_eq!(found(Source::Modifier, "Adds 9 to 14 Fire Damage").2, 1150);
        // Requirements are worse the higher they are, and what is reduced is a negative increase.
        let requirements = found(Source::Modifier, "20% reduced Attribute Requirements");
        assert_eq!((requirements.1, requirements.2), ("#% increased Attribute Requirements", -2000));
        assert!(traits()[trait_of(requirements.0).unwrap()].lower_is_better);
        // But of these trade says itself that they are reduced.
        let charges = found(Source::Implicit, "14% reduced Charm Charges used");
        assert_eq!((charges.1, charges.2), ("#% reduced Charm Charges used", 1400));
        assert!(!traits()[trait_of(charges.0).unwrap()].lower_is_better);
        assert_eq!(found(Source::Enchant, "Allocates Doomsayer").0, "enchant.stat_2954116742|57190");
        assert_eq!(found(Source::Skill, "Grants Skill: Level 20 Chaos Bolt").2, 2000);
        assert!(read(0, Source::Modifier, "Somebody has seen 5 of these").is_none() && read(0, Source::Sum, "").is_none());
    }

    #[test]
    fn a_modifier_with_several_numbers_on_trade_has_all_of_them() {
        // On a weapon it is a local one, and elsewhere it is not.
        let (place, _) = read(0, Source::Modifier, "25% increased Attack Speed").unwrap();
        let mut ids: Vec<&str> = traits()[place].ids.iter().map(String::as_str).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["explicit.stat_210067635", "explicit.stat_681332047"]);
        // Both of them lead back, and so do the fractured and the desecrated ones.
        for id in ids.into_iter().chain(["fractured.stat_681332047", "desecrated.stat_210067635", "crafted.stat_210067635"]) {
            assert_eq!(trait_of(id), Some(place), "{id}");
        }
    }

    #[test]
    fn a_listed_modifier_is_found_by_its_number() {
        let life = trait_of("explicit.stat_3299347043").unwrap();
        assert_eq!(read_listed("stat.desecrated.stat_3299347043", "+141 to maximum Life"), Some((life, 14100)));
        assert_eq!(read_listed("stat.explicit.stat_3299347043", "a new text with 12 in it"), Some((life, 1200)));
        assert_eq!(read_listed("stat.explicit.stat_1", "+1 to maximum Life"), None);
    }

    /// The sums name numbers of trade by hand.
    #[test]
    fn everything_that_is_summed_up_exists() {
        for sum in SUMS {
            assert!(trait_of(sum.id).is_some());
            let mut seen = HashSet::new();
            for (number, _) in sum.parts {
                assert!(trait_of(&format!("explicit.stat_{number}")).is_some() && seen.insert(number), "{}: {number}", sum.id);
            }
            assert!(sum.needed.iter().all(|number| seen.contains(number)), "{}", sum.id);
        }
        for (id, others) in INSTEAD {
            assert!(trait_of(id).is_some() && others.iter().all(|other| trait_of(other).is_some()), "{id}");
        }
    }

    #[test]
    fn every_language_has_its_texts() {
        for language in 0..LANGUAGES {
            let forms = forms(language);
            assert!(forms.len() > 4000, "{}", forms.len());
            let last = forms.values().flatten().map(|form| form.line).max().unwrap();
            assert!(last < table().lines.len(), "language {language}: {last}");
        }
        for (language, text) in [
            (1, "+152 к максимуму здоровья"),
            (2, "생명력 최대치 +152"),
            (4, "+152 zu maximalem Leben"),
            (5, "+152 a la vida máxima"),
            (8, "+152 de Vida máxima"),
        ] {
            let (place, value) = read(language, Source::Modifier, text).unwrap_or_else(|| panic!("not found: {text}"));
            assert_eq!((traits()[place].ids[0].as_str(), value), ("explicit.stat_3299347043", 15200), "{text}");
        }
    }
}
