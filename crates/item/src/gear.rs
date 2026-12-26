//! Things to wear and to hold: rings, boots, crossbows, jewels. Nobody but the player knows which of their many
//! modifiers matter, so everything such an item has is told apart here, and the player chooses what a similar one must
//! have.

mod bases;
mod names;
#[cfg(test)]
mod tests;
mod traits;

pub use names::GearClass;
pub use traits::{traits, Source, Trait};

use super::text::{split_label, without_links, without_ranges, Inside, Line};
use super::{Class, Group, Item, Limits, Measure, ModLine, Rules, Target};
use names::Label;
use serde_json::Value;
use traits::{number, Sum, INSTEAD, PROPERTIES, SUMS};

/// At the end of a line of the copied text: where the modifier comes from.
const MARKS: [(&str, Source); 7] = [
    (" (rune)", Source::Rune),
    (" (added rune)", Source::Rune),
    (" (enchant)", Source::Enchant),
    (" (implicit)", Source::Implicit),
    (" (fractured)", Source::Modifier),
    (" (desecrated)", Source::Modifier),
    (" (crafted)", Source::Modifier),
];
const RELIC: &str = "sanctum.relic";
/// The most lines one modifier takes.
const MOST_LINES: usize = 4;
/// Everything has at least this quality once somebody wants to use it, in hundredths, and trade counts with it.
const USUAL_QUALITY: i32 = 2000;
/// What gets better with it.
const BETTER: [&str; 6] = ["dps", "pdps", "ar", "ev", "es", "ward"];

/// The place of what trade calls so. For those that are written in the program.
pub(super) fn place_of(id: &str) -> Option<usize> {
    traits::trait_of(id)
}

pub(super) fn preload() {
    traits::preload();
}

/// Something the item has.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    /// What it is on trade. `None`: trade does not know it.
    pub what: Option<Measure>,
    /// In hundredths.
    pub value: i32,
    /// As the game writes it, without the range of its values.
    pub text: String,
    /// How good the modifier is; 1 is the best.
    pub tier: Option<i32>,
    pub source: Source,
    /// In percent: the value is not that of the item, but what it has with this much quality.
    pub at_quality: Option<i32>,
}

impl Own {
    fn new((place, value): (usize, i32), text: String) -> Self {
        Self { what: Some(Measure::Trait(place)), value, text, tier: None, source: traits()[place].source, at_quality: None }
    }

    /// With the text of trade, in English.
    fn told((place, value): (usize, i32)) -> Self {
        let value_in = if value < 0 { "+#" } else { "#" };
        let text = &traits()[place].text;
        let text = if text.contains(value_in) { text.replacen(value_in, &digits(value), 1) } else { text.replacen('#', &digits(value), 1) };
        Self::new((place, value), text)
    }

    /// Two modifiers that do the same count together, on trade too.
    fn join(&mut self, other: Self) {
        self.value += other.value;
        self.text = match (lone_number(&self.text), lone_number(&other.text)) {
            (Some((from, to)), Some(_)) => format!("{}{}{}", &self.text[..from], digits(self.value.abs()), &self.text[to..]),
            _ if self.text == other.text => std::mem::take(&mut self.text),
            _ => format!("{} + {}", self.text, other.text),
        };
        self.tier = self.tier.filter(|tier| other.tier == Some(*tier));
    }
}

/// Where the only number of this text is.
fn lone_number(text: &str) -> Option<(usize, usize)> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let end = start + number(&text[start..]).1;
    (!text[end..].contains(|c: char| c.is_ascii_digit())).then_some((start, end))
}

/// A value in hundredths as people write it: 345 → `3.45`, 15200 → `152`.
pub fn digits(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let (whole, part) = (value.unsigned_abs() / 100, value.unsigned_abs() % 100);
    match part {
        0 => format!("{sign}{whole}"),
        _ if part % 10 == 0 => format!("{sign}{whole}.{}", part / 10),
        _ => format!("{sign}{whole}.{part:02}"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gear {
    pub class: &'static GearClass,
    /// The name of the type in the language of the client.
    pub base: String,
    /// What the picture of its type is called. `None` for a type that is too new.
    pub picture: Option<&'static str>,
    /// Everything it has, in the order in which it is shown.
    pub own: Vec<Own>,
    language: usize,
    seen: Seen,
}

/// What the lines read so far have told.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    /// The numbers above the modifiers, in hundredths. Of the damage it is what one hit deals on average.
    quality: i32,
    physical: i32,
    elemental: i32,
    chaos: i32,
    speed: i32,
    others: Vec<(&'static str, i32)>,
    /// Whose modifier comes next, and how good it is.
    header: Option<(Source, Option<i32>)>,
    /// How many percent more it gives than its line says.
    increase: i32,
    /// A hint in brackets that has not ended yet.
    is_hint: bool,
}

/// `414-1,043 (augmented)` or `27-36 (fire), 9-13 (cold)`: the middle of each range, all of them together.
fn damage(text: &str) -> i32 {
    let (mut sum, mut rest) = (0, text);
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (least, length) = number(&rest[start..]);
        rest = &rest[start + length..];
        let range = rest.strip_prefix(['-', '–']).filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        sum += match range {
            Some(range) => {
                let (most, length) = number(range);
                rest = &range[length..];
                (least + most) / 2
            }
            None => least,
        };
    }
    sum
}

/// `28-64`, and maybe what kind of damage it is.
fn is_damage(text: &str) -> bool {
    let range = text.split('(').next().unwrap_or(text).trim();
    range.contains(['-', '–']) && range.starts_with(|c: char| c.is_ascii_digit()) && !range.contains(char::is_alphabetic)
}

/// The text with so many percent more in each of its numbers. What is whole stays whole.
fn increased(text: &str, percent: i32) -> String {
    let (mut result, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (value, length) = number(&rest[start..]);
        let more = times(value, 100 + percent);
        result += &rest[..start];
        result += &digits(if value % 100 == 0 { whole(more) } else { more });
        rest = &rest[start + length..];
    }
    result + rest
}

/// The first number of a text, in hundredths.
fn first(text: &str) -> i32 {
    text.find(|c: char| c.is_ascii_digit()).map_or(0, |start| number(&text[start..]).0)
}

/// Nobody needs a part of a point of damage or of Armour, and the game shows none.
fn whole(value: i32) -> i32 {
    value / 100 * 100
}

/// So many hundredths of something, that many hundredths of times.
fn times(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64 + 50) / 100).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

impl Gear {
    /// Recognises the class in the header of the text. `None`: this is nothing to wear or to hold.
    pub(super) fn recognise(header: &[&str]) -> Option<Self> {
        let (class, language) = names::class_in(header)?;
        Some(Self { class, base: String::new(), picture: None, own: Vec::new(), language, seen: Seen::default() })
    }

    /// The same with the line that has the name of the type.
    pub(super) fn of_type(&self, line: &str) -> Self {
        Self { base: line.into(), picture: bases::picture(self.class.category, self.language, line), ..self.clone() }
    }

    /// "You cannot use this item": then the name comes after this line and not before it.
    pub(super) fn is_unusable(&self, line: &str) -> bool {
        line == names::written(Label::Unusable, self.language)
    }

    /// What it has of something that was chosen on another item, by the name trade has for that. A sum of a single part
    /// is not told apart, and then the part stands for it.
    pub fn like(&self, key: &str) -> Option<&Own> {
        let own = |key: &str| self.own.iter().find(|own| own.what.is_some_and(|what| what.key() == key));
        own(key).or_else(|| INSTEAD.iter().find(|(known, _)| *known == key)?.1.iter().find_map(|key| own(key)))
    }

    fn note(&mut self, label: Label, value: &str) {
        let seen = &mut self.seen;
        let id = match label {
            Label::Quality => return seen.quality = first(value),
            Label::Physical => return seen.physical = damage(value),
            Label::Elemental | Label::Fire | Label::Cold | Label::Lightning => return seen.elemental += damage(value),
            Label::Speed => {
                seen.speed = first(value);
                "aps"
            }
            Label::Sockets => {
                // `S S S`
                let count = value.split_whitespace().count() as i32;
                return seen.others.push(("total_augment_sockets", count * 100));
            }
            Label::Level => "ilvl",
            Label::Crit => "crit",
            Label::Reload => "reload_time",
            Label::Armour => "ar",
            Label::Evasion => "ev",
            Label::Shield => "es",
            Label::Ward => "ward",
            Label::Block => "block",
            Label::Spirit => "spirit",
            Label::Class | Label::Unusable | Label::Implicit | Label::Enchant | Label::Corruption => return,
        };
        seen.others.push((id, first(value)));
    }

    /// Puts together what the lines have told. `is_fixed`: nobody can improve its quality any more.
    pub(super) fn finish(&mut self, is_fixed: bool) {
        let mut modifiers: Vec<Own> = Vec::new();
        for own in std::mem::take(&mut self.own) {
            match modifiers.iter_mut().find(|known| known.what.is_some() && known.what == own.what) {
                Some(known) => known.join(own),
                None => modifiers.push(own),
            }
        }
        modifiers.sort_by_key(|own| own.source as u8);

        let seen = &self.seen;
        let best = if is_fixed { seen.quality } else { seen.quality.max(USUAL_QUALITY) };
        let at_best = |value: i32| (value as i64 * (10_000 + best) as i64 / (10_000 + seen.quality) as i64) as i32;
        let physical = whole(times(at_best(seen.physical), seen.speed));
        let elemental = whole(times(seen.elemental, seen.speed));
        let mut values = vec![("pdps", physical), ("edps", elemental)];
        // Nobody searches for the damage of Chaos alone, so it is only a part of all of it.
        if seen.chaos > 0 || physical > 0 && elemental > 0 {
            values.push(("dps", whole(times(at_best(seen.physical) + seen.elemental + seen.chaos, seen.speed))));
        }
        values.extend(seen.others.iter().map(|(id, value)| match *id {
            // The Spirit of a sceptre gets better too, but trade counts only what it has now.
            "ar" | "ev" | "es" | "ward" => (*id, whole(at_best(*value))),
            _ => (*id, *value),
        }));
        values.push(("quality", seen.quality));
        let mut properties = properties(&values);
        if best != seen.quality {
            let is_better = |own: &&mut Own| BETTER.iter().any(|id| own.what == place_of(id).map(Measure::Trait));
            properties.iter_mut().filter(is_better).for_each(|own| own.at_quality = Some(best / 100));
        }
        // What is hardly ever looked for comes last.
        let rest = properties.iter().position(is_minor).unwrap_or(properties.len());
        let last = properties.split_off(rest);
        let sums = sums(&modifiers);
        self.own = [properties, sums, modifiers, last].concat();
    }

    /// What such an item on trade is compared by.
    pub(super) fn listed(item: &Value) -> Limits {
        let mut values: Vec<(&'static str, i32)> = Vec::new();
        for (id, ..) in PROPERTIES {
            if let Some(value) = item["extended"][id].as_f64() {
                values.push((id, whole((value * 100.0).round() as i32)));
            }
        }
        for property in array(&item["properties"]) {
            let (Some(name), Some(value)) = (property["name"].as_str(), property["values"][0][0].as_str()) else { continue };
            let id = match names::read(&format!("{}: ", without_links(name)), 0) {
                Some((Label::Crit, _)) => "crit",
                Some((Label::Speed, _)) => "aps",
                Some((Label::Reload, _)) => "reload_time",
                Some((Label::Block, _)) => "block",
                Some((Label::Spirit, _)) => "spirit",
                Some((Label::Quality, _)) => "quality",
                _ => continue,
            };
            values.push((id, first(value)));
        }
        let count = |count: usize| count as i32 * 100;
        values.push(("ilvl", item["ilvl"].as_u64().map_or(0, |level| count(level as usize))));
        values.push(("total_augment_sockets", count(array(&item["sockets"]).count())));

        let mut modifiers: Vec<Own> = Vec::new();
        for (source, modifier) in modifiers_of(item) {
            let text = text_of(modifier);
            let found = match modifier["hash"].as_str() {
                Some(hash) => traits::read_listed(hash, &text),
                None => traits::read(0, source, &text),
            };
            let Some(own) = found.map(|found| Own::new(found, text)) else { continue };
            match modifiers.iter_mut().find(|known| known.what == own.what) {
                Some(known) => known.value += own.value,
                None => modifiers.push(own),
            }
        }
        let all = properties(&values).into_iter().chain(sums(&modifiers)).chain(modifiers);
        all.filter_map(|own| Some((own.what?, own.value))).collect()
    }

    /// The modifiers of such an item on trade, as the game would write them.
    pub(super) fn lines(item: &Value) -> Vec<String> {
        let mark = |source: Source| match source {
            Source::Implicit => " (implicit)",
            Source::Rune => " (rune)",
            Source::Enchant => " (enchant)",
            _ => "",
        };
        modifiers_of(item).map(|(source, modifier)| format!("{}{}", text_of(modifier).replace('\n', " "), mark(source))).collect()
    }
}

fn array(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn modifiers_of(item: &Value) -> impl Iterator<Item = (Source, &Value)> {
    const KEYS: [(&str, Source); 8] = [
        ("implicitMods", Source::Implicit),
        ("grantedSkills", Source::Skill),
        ("explicitMods", Source::Modifier),
        ("fracturedMods", Source::Modifier),
        ("desecratedMods", Source::Modifier),
        ("craftedMods", Source::Modifier),
        ("runeMods", Source::Rune),
        ("enchantMods", Source::Enchant),
    ];
    KEYS.into_iter().flat_map(|(key, source)| array(&item[key]).map(move |modifier| (source, modifier)))
}

/// Trade tells it with its number or only in words, and a skill like a property.
fn text_of(modifier: &Value) -> String {
    if let (Some(name), Some(value)) = (modifier["name"].as_str(), modifier["values"][0][0].as_str()) {
        return without_links(&format!("{name}: {value}"));
    }
    without_links(modifier["description"].as_str().or(modifier.as_str()).unwrap_or_default())
}

fn is_minor(own: &Own) -> bool {
    own.what.and_then(Measure::of_gear).is_some_and(Trait::is_minor)
}

/// Those of the values that are there, in the order of the table.
fn properties(values: &[(&'static str, i32)]) -> Vec<Own> {
    let value = |id: &str| values.iter().find(|(known, value)| *known == id && *value > 0).map(|(_, value)| *value);
    PROPERTIES.iter().filter_map(|(id, ..)| Some(Own::told((place_of(id)?, value(id)?)))).collect()
}

/// What these modifiers give together.
fn sums(modifiers: &[Own]) -> Vec<Own> {
    let numbers = |own: &Own| -> Vec<u32> {
        let ids = own.what.and_then(Measure::of_gear).map_or(&[][..], |known| &known.ids);
        ids.iter().filter_map(|id| id.rsplit_once('_')?.1.parse().ok()).collect()
    };
    let known: Vec<(Vec<u32>, i32)> = modifiers.iter().map(|own| (numbers(own), own.value)).collect();
    let sum = |sum: &Sum| {
        let part = |(numbers, value): &(Vec<u32>, i32)| {
            let (number, count) = sum.parts.iter().find(|(number, _)| numbers.contains(number))?;
            Some((*number, value * count))
        };
        let parts: Vec<(u32, i32)> = known.iter().filter_map(part).collect();
        let has_needed = sum.needed.is_empty() || parts.iter().any(|(number, _)| sum.needed.contains(number));
        let total = parts.iter().map(|(_, value)| value).sum();
        (parts.len() >= sum.least && has_needed).then(|| Own::told((place_of(sum.id).expect("it is in the table"), total)))
    };
    SUMS.iter().filter_map(sum).collect()
}

impl Rules for Gear {
    fn class(&self) -> Class {
        Class::Gear
    }

    fn has_own_modifiers(&self) -> bool {
        true
    }

    fn group(&self) -> Group {
        Group::Gear(self.class.name())
    }

    fn measures(&self, _: &[ModLine]) -> Limits {
        self.own.iter().filter_map(|own| Some((own.what?, own.value))).collect()
    }

    fn header(&mut self, line: &str) {
        // The name of a modifier is in quotation marks, and what it is about comes after the dash.
        let kind = line.split(['"', '—']).next().unwrap_or(line);
        let is = |label: Label| kind.contains(names::written(label, self.language));
        let source = if is(Label::Corruption) || is(Label::Enchant) {
            Source::Enchant
        } else if is(Label::Implicit) {
            Source::Implicit
        } else {
            Source::Modifier
        };
        let words = line.split('—').next().unwrap_or(line);
        let tier = words.rsplit('"').next().and_then(|rest| rest.split_once(['(', '（'])).map(|(_, tier)| first(tier) / 100);
        self.seen.header = Some((source, tier.filter(|tier| *tier > 0)));
        // `— Life — 20% Increased`: a catalyst. The line of the modifier does not count it, but trade does.
        let last = line.rsplit('—').next().filter(|last| words.len() < line.len() && last.contains('%'));
        self.seen.increase = last.map_or(0, first) / 100;
    }

    fn read(&mut self, line: &str, rest: &[&str], inside: Inside) -> Line {
        // `(Leeched Life is recovered over time)`
        self.seen.is_hint |= line.starts_with(['(', '（']);
        if self.seen.is_hint {
            self.seen.is_hint = !line.ends_with([')', '）']);
            return Line::Known;
        }
        if inside == Inside::Nothing {
            if let Some((label, value)) = names::read(line, self.language) {
                self.note(label, value);
                return Line::Known;
            }
            // The only damage without a label of its own.
            let is_weapon = self.class.category.starts_with("weapon.");
            if let Some((_, value)) = split_label(line).filter(|(_, value)| is_weapon && is_damage(value)) {
                self.seen.chaos += damage(value);
                return Line::Known;
            }
        }
        let strip = |line: &str| {
            let mark = MARKS.iter().find(|(mark, _)| line.ends_with(mark));
            (line.strip_suffix(mark.map_or("", |(mark, _)| *mark)).unwrap_or(line).to_string(), mark.map(|(_, source)| *source))
        };
        let (own, mark) = strip(line);
        let (source, tier) = match (mark, self.seen.header.filter(|_| inside != Inside::Nothing)) {
            (Some(mark), header) => (mark, header.and_then(|(_, tier)| tier)),
            (None, Some(header)) => header,
            // Without the headers a modifier can still be recognised by its text.
            (None, None) => (Source::Modifier, None),
        };
        // What a charm or a flask does by itself is told before its level, and it is no modifier on trade.
        let is_effect = self.class.category.starts_with("flask.") && !self.seen.others.iter().any(|(id, _)| *id == "ilvl");
        if is_effect && inside == Inside::Nothing && mark.is_none() {
            return Line::Unknown;
        }
        // Behind such a line there is a dash and that its value never changes.
        let increase = if inside == Inside::Nothing || line.contains(" — ") { 0 } else { self.seen.increase };
        let more = rest.iter().take_while(|line| !line.starts_with('{')).take(MOST_LINES - 1).count();
        let source = if source == Source::Modifier && self.class.category == RELIC { Source::Relic } else { source };
        for count in (0..=more).rev() {
            let lines = std::iter::once(own.clone()).chain(rest[..count].iter().map(|line| strip(line).0));
            let text = lines.map(|line| without_ranges(&line)).collect::<Vec<_>>().join("\n");
            let skill = || traits::read(self.language, Source::Skill, &text).filter(|_| inside == Inside::Nothing);
            if let Some(found) = traits::read(self.language, source, &text).or_else(skill) {
                let better = (increase != 0).then(|| increased(&text, increase));
                let read_again = |text: String| Some((traits::read(self.language, source, &text)?, text));
                // A number that is a part of the modifier never gets more, and then this is not the same one any more.
                let better = better.and_then(read_again).filter(|((place, _), _)| *place == found.0);
                let (found, text) = better.unwrap_or((found, text));
                self.own.push(Own { tier, ..Own::new(found, text.replace('\n', " ")) });
                return Line::Modifier { text, stat: None, lines: count + 1 };
            }
        }
        if inside == Inside::Nothing && mark.is_none() {
            return Line::Unknown;
        }
        let text = without_ranges(&own);
        self.own.push(Own { what: None, value: 0, text: text.clone(), tier, source, at_quality: None });
        Line::Modifier { text, stat: None, lines: 1 }
    }

    fn target(&self, _: &Item) -> Target {
        Target { category: self.class.category, tier: None, base: None, unique: None, rarity: "nonunique", eight_mods: false }
    }
}
