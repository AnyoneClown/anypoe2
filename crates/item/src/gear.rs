//! Things to wear and to hold: rings, boots, crossbows, jewels. Nobody but the player knows which of their many
//! modifiers matter, so everything such an item has is told apart here, and the player chooses what a similar one must
//! have. What they can choose from, and what is chosen from the beginning, is worked out in `check`.

mod bases;
mod check;
mod look;
mod names;
#[cfg(test)]
mod tests;
mod traits;
mod uniques;

pub use check::{Badge, Check, Chip, Extent, Part, Preset, Row, Slack, Tag, Way};
pub use look::{Ink, Look, Told};
pub use names::GearClass;
pub use traits::{trait_of, traits, Digits, Source, Trait};
pub use uniques::{Naming, Unique};

use super::text::{split_label, with_ranges, without_links, without_notes, without_ranges, End, Inside, Line};
use super::{Class, Group, Item, Limits, Measure, ModLine, Rarity, Rules, Target};
use names::Label;
use serde_json::Value;
use traits::{number, INSTEAD};

/// At the end of a line of the copied text: where the modifier comes from.
const MARKS: [(&str, Source); 7] = [
    (" (rune)", Source::Rune),
    (" (added rune)", Source::Rune),
    (" (enchant)", Source::Enchant),
    (" (implicit)", Source::Implicit),
    (" (fractured)", Source::Fractured),
    (" (desecrated)", Source::Desecrated),
    (" (crafted)", Source::Crafted),
];
const RELIC: &str = "sanctum.relic";
/// The most lines one modifier takes.
const MOST_LINES: usize = 4;

/// The place of what trade calls so. For those that are written in the program.
pub(super) fn place_of(id: &str) -> Option<usize> {
    traits::trait_of(id)
}

pub(super) fn preload() {
    traits::preload();
}

/// So much of something, and between what it could have been. In hundredths.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Roll {
    pub value: i32,
    pub least: i32,
    pub most: i32,
}

/// What one line of a modifier gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    /// What it is on trade: its place in `traits`.
    pub place: usize,
    pub roll: Roll,
    /// The game writes a part of one.
    pub has_part: bool,
    /// As the game writes it, without the range of its values.
    pub text: String,
}

/// Whether it is a prefix or a suffix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Affix {
    Prefix,
    Suffix,
}

/// One modifier, or all the runes together.
#[derive(Clone, Debug, PartialEq)]
pub struct Modifier {
    pub source: Source,
    /// It came with the corruption.
    pub is_corruption: bool,
    /// The Vaal have changed this modifier of a unique item.
    pub is_mutated: bool,
    pub affix: Option<Affix>,
    /// In the language of the client: `Fecund`.
    pub name: String,
    /// How good it is; 1 is the best.
    pub tier: Option<i32>,
    pub stats: Vec<Stat>,
}

impl Modifier {
    fn of(source: Source) -> Self {
        Self { source, is_corruption: false, is_mutated: false, affix: None, name: String::new(), tier: None, stats: Vec::new() }
    }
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
    /// The type in English, as trade needs it.
    pub kind: Option<&'static str>,
    /// Only a unique item has it.
    pub unique: Option<Naming>,
    /// Everything it has, in the order of the text.
    pub modifiers: Vec<Modifier>,
    /// What trade does not know, and where it comes from.
    pub unknown: Vec<(Source, String)>,
    pub facts: Facts,
    /// What the player can choose from, the usual way first. There is always one.
    pub checks: Vec<Check>,
    language: usize,
    seen: Seen,
}

/// What the text says about the item besides its modifiers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The numbers above the modifiers, in hundredths. Of the damage it is what one hit deals on average.
    pub quality: i32,
    pub physical: i32,
    pub elemental: i32,
    pub chaos: i32,
    pub speed: i32,
    pub crit: i32,
    pub reload: i32,
    pub armour: i32,
    pub evasion: i32,
    pub shield: i32,
    pub ward: i32,
    pub block: i32,
    pub spirit: i32,
    /// `None` when nothing is said about them.
    pub sockets: Option<i32>,
    pub level: i32,
    /// The level of whoever wants to use it.
    pub needed_level: i32,
    pub corrupted: bool,
    pub twice_corrupted: bool,
    /// Nobody could ever change it.
    pub unmodifiable: bool,
    pub mirrored: bool,
    pub sanctified: bool,
    pub unidentified_tier: i32,
    /// How many modifiers are there that nobody has seen yet.
    pub unrevealed: i32,
}

impl Facts {
    /// Whether anybody can still change it.
    pub fn is_open(&self) -> bool {
        !self.corrupted && !self.mirrored && !self.sanctified
    }
}

/// Where the reading is.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    /// Lines without a header are read as if it was here.
    has_header: bool,
    /// How many percent more the modifier gives than its line says.
    increase: i32,
    /// A hint in brackets that has not ended yet.
    is_hint: bool,
    /// The runes of a section are one modifier.
    has_runes: bool,
}

/// Between the least and the most damage. The Chinese client has a word there, with a space on both sides.
const TO: [char; 3] = ['-', '–', '到'];

/// A whole number in hundredths, and how long it is in the text. Big ones have a separator, and every language has another one.
fn points(text: &str) -> (i32, usize) {
    const SEPARATORS: [char; 7] = [',', '.', '\'', '’', ' ', '\u{a0}', '\u{202f}'];
    let count = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let mut length = count(text);
    let mut value: i32 = text[..length].parse().unwrap_or(0);
    while let Some(rest) = text[length..].strip_prefix(SEPARATORS).filter(|rest| count(rest) == 3) {
        value = value.saturating_mul(1000).saturating_add(rest[..3].parse().unwrap_or(0));
        length = text.len() - rest.len() + 3;
    }
    (value.saturating_mul(100), length)
}

/// `414-1,043 (augmented)` or `27-36 (fire), 9-13 (cold)`: the middle of each range, all of them together.
fn damage(text: &str) -> i32 {
    let (mut sum, mut rest) = (0, text);
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (least, length) = points(&rest[start..]);
        rest = &rest[start + length..];
        let range = rest.trim_start().strip_prefix(TO).map(str::trim_start).filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        sum += match range {
            Some(range) => {
                let (most, length) = points(range);
                rest = &range[length..];
                least.midpoint(most)
            }
            None => least,
        };
    }
    sum
}

/// `28-64`, and maybe what kind of damage it is.
fn is_damage(text: &str) -> bool {
    let range = text.split('(').next().unwrap_or(text).trim();
    let has_word = range.contains(|c: char| c.is_alphabetic() && !TO.contains(&c));
    range.contains(TO) && range.starts_with(|c: char| c.is_ascii_digit()) && !has_word
}

/// The text with so many percent more in the numbers at these places, which are what the modifier gives. What is whole stays
/// whole, unless the modifier has parts of one.
fn increased(text: &str, percent: i32, has_part: bool, places: &[usize]) -> String {
    let (mut result, mut rest) = (String::with_capacity(text.len()), text);
    let mut place = 0;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (value, length) = number(&rest[start..]);
        let more = (value as i64 * (100 + percent) as i64 / 100) as i32;
        result += &rest[..start];
        match places.contains(&place) {
            true => result += &digits(if has_part { more } else { whole(more) }),
            false => result += &rest[start..start + length],
        }
        rest = &rest[start + length..];
        place += 1;
    }
    result + rest
}

/// The first number of a text, in hundredths.
fn first(text: &str) -> i32 {
    text.find(|c: char| c.is_ascii_digit()).map_or(0, |start| number(&text[start..]).0)
}

/// The same if it cannot have a part of one.
fn whole_number(text: &str) -> i32 {
    text.find(|c: char| c.is_ascii_digit()).map_or(0, |start| points(&text[start..]).0)
}

/// Nobody needs a part of a point of damage or of Armour, and the game shows none.
fn whole(value: i32) -> i32 {
    value / 100 * 100
}

impl Gear {
    /// Recognises the class in the header of the text. `None`: this is nothing to wear or to hold.
    pub(super) fn recognise(header: &[&str]) -> Option<Self> {
        let (class, language) = names::class_in(header)?;
        Some(Self {
            class,
            base: String::new(),
            picture: None,
            kind: None,
            unique: None,
            modifiers: Vec::new(),
            unknown: Vec::new(),
            facts: Facts::default(),
            checks: Vec::new(),
            language,
            seen: Seen::default(),
        })
    }

    /// The same with the line that has the name of the type.
    pub(super) fn of_type(&self, line: &str) -> Self {
        let Some(named) = bases::named(self.class.category, self.language, line) else {
            return Self { base: line.into(), picture: None, kind: uniques::type_called(line), ..self.clone() };
        };
        // Rather everything of the class than the price of another type.
        let kind = (!named.is_shared).then_some(named.base.names[0]);
        Self { base: named.name.into(), picture: Some(named.base.picture), kind, ..self.clone() }
    }

    /// "You cannot use this item": then the name comes after this line and not before it.
    pub(super) fn is_unusable(&self, line: &str) -> bool {
        line == names::written(Label::Unusable, self.language)
    }

    /// The usual way to look at it. The others are for whoever wants to craft with it.
    pub fn check(&self) -> &Check {
        &self.checks[0]
    }

    /// What it has of something that was chosen on another item, by the name trade has for that: its row in the usual
    /// check, and which of the ways to look at that.
    pub fn like(&self, key: &str) -> Option<(usize, usize)> {
        let rows = &self.check().rows;
        let place = |key: &str| {
            let way = |row: &Row| row.ways.iter().position(|way| traits()[way.place].ids[0] == key);
            rows.iter().enumerate().find_map(|(i, row)| Some((i, way(row)?)))
        };
        place(key).or_else(|| INSTEAD.iter().find(|(known, _)| *known == key)?.1.iter().find_map(|key| place(key)))
    }

    /// What trade calls a unique item, if that is known.
    pub fn unique_name(&self) -> Option<&str> {
        match self.unique.as_ref()? {
            Naming::Known(unique) => Some(unique.name()),
            Naming::New(name) => Some(name),
            Naming::Unknown => None,
        }
    }

    /// It has nothing in common with the others of its class, so everything of the class would be no answer.
    pub fn has_only_type(&self) -> bool {
        self.kind == Some(check::CANNON)
    }

    /// What an older version has searched for on this item, with the names that its rows have now.
    pub fn renamed(&self, limits: Limits) -> Limits {
        let has_row = |id: &str| self.check().rows.iter().any(|row| row.ways.iter().any(|way| traits()[way.place].ids[0] == id));
        let newer = |measure: Measure| {
            let (old, new) = traits::RENAMED.iter().find(|(old, _)| *old == measure.id())?;
            trait_of(new).filter(|_| has_row(new) && !has_row(old)).map(Measure::Trait)
        };
        let mut limits: Limits = limits.into_iter().map(|(measure, limit)| (newer(measure).unwrap_or(measure), limit)).collect();
        limits.sort_unstable();
        limits.dedup_by_key(|(measure, _)| *measure);
        limits
    }

    fn note(&mut self, label: Label, value: &str) {
        let facts = &mut self.facts;
        let known = match label {
            Label::Quality => return facts.quality = first(value),
            Label::Physical => return facts.physical = damage(value),
            Label::Elemental | Label::Fire | Label::Cold | Label::Lightning => return facts.elemental += damage(value),
            Label::Sockets => return facts.sockets = Some(value.split_whitespace().count() as i32), // `S S S`
            // `Level 79, 89 (unmet) Str, 89 Dex`: whatever language it is, the level comes first and has nothing after it.
            Label::Requires => {
                let level = value.split(',').next().unwrap_or(value).trim_end();
                let level =
                    level.strip_suffix([')', '）']).and_then(|level| level.rsplit_once(['(', '（'])).map_or(level, |(level, _)| level);
                let is_level = level.trim_end().ends_with(|c: char| c.is_ascii_digit());
                return facts.needed_level = if is_level { first(level) / 100 } else { 0 };
            }
            Label::Level => return facts.level = first(value) / 100,
            Label::Armour => return facts.armour = whole_number(value),
            Label::Evasion => return facts.evasion = whole_number(value),
            Label::Shield => return facts.shield = whole_number(value),
            Label::Ward => return facts.ward = whole_number(value),
            Label::Speed => &mut facts.speed,
            Label::Crit => &mut facts.crit,
            Label::Reload => &mut facts.reload,
            Label::Block => &mut facts.block,
            Label::Spirit => &mut facts.spirit,
            _ => return,
        };
        *known = first(value);
    }

    /// Works out what the player can choose from once everything has been read.
    pub(super) fn finish(&mut self, rarity: Rarity, corrupted: bool, unidentified: bool) {
        self.facts.corrupted |= corrupted;
        if rarity == Rarity::Unique {
            self.unique.get_or_insert(Naming::Unknown);
        }
        self.checks = check::checks(self, rarity, unidentified);
    }

    /// What such an item on trade is told apart by in the table. Its modifiers are in its look.
    pub(super) fn listed(item: &Value) -> Limits {
        let measure = |id: &str| Measure::Trait(place_of(id).expect("it is in the table"));
        let level = item["ilvl"].as_i64().filter(|level| *level > 0).map(|level| (measure("ilvl"), level as i32 * 100));
        let is_quality = |property: &&Value| {
            let name = property["name"].as_str().map(|name| format!("{}: ", without_links(name)));
            name.is_some_and(|name| matches!(names::read(&name, 0), Some((Label::Quality, _))))
        };
        let quality = array(&item["properties"]).find(is_quality).and_then(|property| property["values"][0][0].as_str());
        level.into_iter().chain(quality.map(|text| (measure("quality"), first(text)))).collect()
    }

    /// The modifier the next line belongs to.
    fn current(&mut self, source: Source, is_marked: bool) -> &mut Modifier {
        let has_header = self.seen.has_header;
        // The runes stand below each other without a header, and are read together.
        let is_new = match source {
            _ if has_header => false,
            Source::Rune => !std::mem::replace(&mut self.seen.has_runes, true),
            _ => true,
        };
        if is_new || self.modifiers.is_empty() {
            self.modifiers.push(Modifier::of(source));
        }
        let modifier = self.modifiers.last_mut().expect("there is one now");
        if is_marked && modifier.stats.is_empty() {
            modifier.source = source;
        }
        modifier
    }
}

fn array(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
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
        let of_row = |row: &Row| {
            let way = &row.ways[row.way];
            (Measure::Trait(way.place), way.extent.map_or(100, |extent| extent.shown()))
        };
        self.checks.first().into_iter().flat_map(|check| check.rows.iter().map(of_row)).collect()
    }

    fn header(&mut self, line: &str) {
        // What it is about comes after the dash, and its name is in quotation marks. Some languages write what was done to it
        // behind the name.
        let words = line.split('—').next().unwrap_or(line);
        let (kind, name) = names::without_name(words);
        let kind = kind.to_lowercase();
        let is = |label: Label| kind.contains(&names::written(label, self.language).to_lowercase());
        let (is_corruption, is_relic) = (is(Label::Corruption), self.class.category == RELIC);
        let source = match () {
            _ if is_corruption || is(Label::Enchant) => Source::Enchant,
            _ if is(Label::Implicit) => Source::Implicit,
            _ if is_relic => Source::Relic,
            _ if is(Label::Fractured) => Source::Fractured,
            _ if is(Label::Desecrated) => Source::Desecrated,
            _ if is(Label::Crafted) => Source::Crafted,
            _ => Source::Modifier,
        };
        let affix = if is(Label::Prefix) { Some(Affix::Prefix) } else { is(Label::Suffix).then_some(Affix::Suffix) };
        let tier = kind.split_once(['(', '（']).map(|(_, tier)| first(tier) / 100);
        let tier = tier.filter(|tier| *tier > 0);
        let is_mutated = is(Label::Mutated);
        self.modifiers.push(Modifier { source, is_corruption, is_mutated, affix, name: name.to_string(), tier, stats: Vec::new() });
        self.seen.has_header = true;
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
        self.seen.has_header &= inside != Inside::Nothing;
        if inside == Inside::Nothing {
            if let Some((label, value)) = names::read(line, self.language) {
                // `Quality (Life Modifiers): +20%`: a catalyst has made only some of its modifiers better.
                let is_catalyst = label == Label::Quality && line.split(':').next().is_some_and(|label| label.contains(['(', '（']));
                if !is_catalyst {
                    self.note(label, value);
                }
                return Line::Known;
            }
            let is = |label: Label| line == names::written(label, self.language);
            let facts = &mut self.facts;
            facts.twice_corrupted |= is(Label::TwiceCorrupted);
            facts.unmodifiable |= is(Label::Unmodifiable);
            facts.mirrored |= is(Label::Mirrored);
            facts.sanctified |= is(Label::Sanctified);
            // `Unidentified (Tier 3)`
            if let Some((_, tier)) = line.split_once(['(', '（']).filter(|(word, _)| super::parser::is_unidentified(word)) {
                facts.unidentified_tier = first(tier) / 100;
            }
            // The only damage without a label of its own.
            let is_weapon = self.class.category.starts_with("weapon.");
            if let Some((_, value)) = split_label(line).filter(|(_, value)| is_weapon && is_damage(value)) {
                self.facts.chaos += damage(value);
                return Line::Known;
            }
        }
        if [Label::HiddenPrefix, Label::HiddenSuffix].iter().any(|label| line == names::written(*label, self.language)) {
            self.facts.unrevealed += 1;
            return Line::Known;
        }
        let strip = |line: &str| {
            let mark = MARKS.iter().find(|(mark, _)| line.ends_with(mark));
            (line.strip_suffix(mark.map_or("", |(mark, _)| *mark)).unwrap_or(line).to_string(), mark.map(|(_, source)| *source))
        };
        let (own, mark) = strip(line);
        let of_header = self.modifiers.last().map(|modifier| modifier.source).filter(|_| self.seen.has_header);
        // Without the headers a modifier can still be recognised by its text.
        let usual = if self.class.category == RELIC { Source::Relic } else { Source::Modifier };
        let source = mark.or(of_header).unwrap_or(usual);
        // What a charm or a flask does by itself is told before its level, and it is no modifier on trade.
        let is_effect = self.class.category.starts_with("flask.") && self.facts.level == 0;
        if is_effect && inside == Inside::Nothing && mark.is_none() {
            return Line::Unknown;
        }
        // Behind such a line there is a dash and that its value never changes.
        let increase = if inside == Inside::Nothing || line.contains(" — ") { 0 } else { self.seen.increase };
        let more = rest.iter().take_while(|line| !line.starts_with('{')).take(MOST_LINES - 1).count();
        for count in (0..=more).rev() {
            let lines: Vec<String> = std::iter::once(own.clone()).chain(rest[..count].iter().map(|line| strip(line).0)).collect();
            let joined = |change: &dyn Fn(&str) -> String| lines.iter().map(|line| change(line)).collect::<Vec<_>>().join("\n");
            let text = joined(&without_ranges);
            let is_skill = inside == Inside::Nothing;
            let known = |text: &str| {
                let skill = || traits::read(self.language, Source::Skill, text).filter(|_| is_skill);
                traits::read(self.language, source, text).or_else(skill)
            };
            // Some values are words, and the game tells between which of them they are: `Legacy of Gold(Amethyst-Topaz)`.
            let known = |text: &str| known(text).or_else(|| known(&without_notes(text)?));
            let Some(found) = known(&text) else { continue };
            let is_partial = joined(&|line| line.to_string()).split(char::is_whitespace).any(has_part);
            let better = |text: &str| {
                let better = increased(text, increase, is_partial, found.2);
                known(&better).filter(|(place, ..)| *place == found.0).map(|(_, value, _)| (value, better))
            };
            let (value, text) = better(&text).filter(|_| increase != 0).unwrap_or((found.1, text));
            let end = |end: End| better(&joined(&|line| with_ranges(line, end))).map_or(value, |(value, _)| value);
            let (one, other) = (end(End::First), end(End::Last));
            let (least, most) = (one.min(other).min(value), one.max(other).max(value));
            let place = found.0;
            let source = if traits()[place].source == Source::Skill { Source::Skill } else { source };
            let text = without_notes(&text).filter(|text| known(text).is_some()).unwrap_or(text).replace('\n', " ");
            let stat = Stat { place, roll: Roll { value, least, most }, has_part: is_partial, text: text.clone() };
            self.current(source, mark.is_some()).stats.push(stat);
            return Line::Modifier { text, stat: None, lines: count + 1 };
        }
        if inside == Inside::Nothing && mark.is_none() {
            return Line::Unknown;
        }
        let text = without_ranges(&own);
        self.unknown.push((source, text.clone()));
        Line::Modifier { text, stat: None, lines: 1 }
    }

    fn set_unique_name(&mut self, name: &str, line: &str) {
        let naming = uniques::named(self.language, name, line);
        if let Naming::Known(unique) = naming {
            self.kind = unique.type_of(self.language, line, self.kind);
            self.picture = unique.picture.or(self.picture);
        }
        // Nothing stands around the type of an identified one.
        self.base = line.into();
        self.unique = Some(naming);
    }

    fn target(&self, _: &Item) -> Target {
        let unique = match &self.unique {
            Some(Naming::Known(unique)) => Some(unique.name().into()),
            Some(Naming::New(name)) => Some(name.clone().into()),
            Some(Naming::Unknown) | None => None,
        };
        let rarity = match (&self.unique, &unique) {
            (None, _) => "nonunique",
            (Some(_), None) => "unique",
            // The name says it already.
            (Some(_), Some(_)) => "",
        };
        let base = self.kind.filter(|_| self.unique.is_some());
        Target { category: self.class.category, tier: None, base, unique, rarity, eight_mods: false }
    }
}

/// `5.9(5-5.9)%`, but not the point at the end of a sentence.
fn has_part(word: &str) -> bool {
    let mut parts = word.split('.');
    let mut before = parts.next().unwrap_or_default();
    parts.any(|after| {
        let is_part = before.ends_with(|c: char| c.is_ascii_digit()) && after.starts_with(|c: char| c.is_ascii_digit());
        before = after;
        is_part
    })
}
