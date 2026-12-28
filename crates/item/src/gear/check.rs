//! What a similar item can be told by: everything this one has in rows, and what is chosen from the beginning. The rules
//! are those of the price check of Exiled Exchange 2 (MIT, see NOTICE.txt), so that both show and find the same.
//!
//! Most of what a modifier gives is told in another way than the item does: life and resistances are added up, whatever
//! they come from, and what makes the weapon or the armour better is in its numbers. Whoever wants to craft with the item
//! has a check of their own, with every modifier as it is.

use super::traits::{self, Digits, Makes, Source, Sum, SUMS};
use super::uniques::Naming;
use super::{digits, Affix, Gear, Modifier, RELIC};
use crate::Rarity;

/// Which of the checks it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// What the item is good for, whatever it comes from.
    Pseudo,
    /// The type and the modifiers one by one, for crafting.
    Base,
    /// The only one there is for what has no modifiers that could be added up.
    Exact,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub preset: Preset,
    pub rows: Vec<Row>,
    pub chips: Vec<Chip>,
    /// Only the same type is searched for, unless the player wants it otherwise.
    pub is_exact: bool,
}

/// Where a row comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Property,
    Pseudo,
    Explicit,
    Fractured,
    Desecrated,
    Crafted,
    /// From the temple of the Vaal.
    Incursion,
    /// The same on a unique item, whose own modifier was changed there.
    Mutated,
    Relic,
    Implicit,
    Skill,
    Rune,
    Enchant,
    Corrupted,
    /// One of several things it can say.
    Variant,
    /// What a similar one must not have.
    Not,
    /// Room for a modifier says it itself.
    Empty,
}

/// How far below its own value a similar item may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slack {
    /// As far as the settings say.
    Usual,
    /// Hardly at all: whoever crafts looks at every point.
    Tight,
    /// It is as good as it can be already.
    None,
}

/// The most percent less with `Slack::Tight`.
const TIGHT: i32 = 2;

impl Slack {
    pub fn percent(self, usual: i32) -> i32 {
        match self {
            Self::Usual => usual,
            Self::Tight => usual.min(TIGHT),
            Self::None => 0,
        }
    }
}

/// So much of something, and between what it could have been.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    value: f64,
    least: f64,
    most: f64,
    digits: Digits,
    less_is_better: bool,
    /// The game says how much less it is, and trade counts that as below zero.
    pub is_reversed: bool,
    /// On a unique item a part of what is possible counts, because everything else is the same on all of them.
    of_range: bool,
    /// More of it is something else, and neither better nor worse.
    is_exact: bool,
}

/// How many digits after the point count.
fn places(value: f64, digits: Digits) -> i32 {
    match digits {
        Digits::Whole => 0,
        Digits::Two => 2,
        Digits::Few => match value.abs() {
            10.0.. => 0,
            2.3.. => 1,
            _ => 2,
        },
    }
}

/// In hundredths. No sum of such numbers is exact in a computer, so what is hardly anything does not count.
fn rounded(value: f64, like: f64, digits: Digits, round: fn(f64) -> f64) -> i32 {
    let scale = 10f64.powi(places(like, digits));
    (round(value * scale) / scale * 100.0).round() as i32
}

fn down(value: f64) -> f64 {
    (value + 1e-6).floor()
}

fn up(value: f64) -> f64 {
    (value - 1e-6).ceil()
}

impl Extent {
    /// Its own value in hundredths, as the game shows it.
    pub fn shown(&self) -> i32 {
        rounded(self.value, self.value, self.digits, |value| (value + 1e-6 * value.signum()).trunc())
    }

    /// The least and the most a similar one may have, in hundredths, when both matter. The lowest value the same modifier
    /// can have is good enough, however little that is less.
    pub fn around(&self, percent: i32) -> (i32, i32) {
        let Self { value, digits, .. } = *self;
        // Of what is told so exactly, a part of what is possible counts, and not a part of all of it.
        let whole = if digits == Digits::Two || self.of_range { self.most - self.least } else { value.abs() };
        let slack = whole * percent as f64 / 100.0;
        let (least, most) = (rounded(self.least, self.least, digits, down), rounded(self.most, self.most, digits, up));
        (rounded(value - slack, value, digits, down).max(least), rounded(value + slack, value, digits, up).min(most))
    }

    /// The same as far as it matters: hardly anything is worse the more of it there is.
    pub fn limits(&self, percent: i32) -> (Option<i32>, Option<i32>) {
        let (least, most) = self.around(percent);
        if self.is_exact {
            (Some(self.shown()), Some(self.shown()))
        } else if self.less_is_better {
            (None, Some(most))
        } else {
            (Some(least), None)
        }
    }

    /// The smallest step between two values, in hundredths.
    pub fn step(&self) -> i32 {
        if self.digits == Digits::Whole {
            100
        } else {
            1
        }
    }
}

/// One of the ways to search for the same thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// Empty when there is only one.
    pub name: &'static str,
    /// What it is on trade: its place in `traits`.
    pub place: usize,
    /// `None`: an item either has it or does not.
    pub extent: Option<Extent>,
}

/// How much a tier says about a modifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Best,
    Good,
    Plain,
}

/// A line of a modifier that a row is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// Its place in `Gear::modifiers`.
    pub modifier: usize,
    /// The place of the line in it.
    pub stat: usize,
    /// How much of the row it gives, in hundredths, if that can be told.
    pub gives: Option<i32>,
}

/// Something a similar item can have too.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// With its own value.
    pub text: String,
    pub tag: Tag,
    /// There is always one.
    pub ways: Vec<Way>,
    /// Which of them is usual.
    pub way: usize,
    pub slack: Slack,
    /// It is chosen from the beginning.
    pub is_on: bool,
    /// Why hardly anybody should choose it. Then it is only shown when the player asks for it.
    pub hidden: Option<&'static str>,
    /// In percent: the value is what the item has with this much quality.
    pub quality: Option<i32>,
    pub parts: Vec<Part>,
    pub badges: Vec<(i32, Badge)>,
}

/// What every item has, in a line of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub place: usize,
    pub name: &'static str,
    /// In hundredths.
    pub value: Option<i32>,
    pub is_on: bool,
    /// It counts when it is off: "Mirrored" becomes "Not Mirrored".
    pub counts_off: bool,
}

const LOW_ELEMENTAL: &str = "Elemental damage is not the main source of DPS";
const LOW_PHYSICAL: &str = "Physical damage is not the main source of DPS";
const ONE_ELEMENT: &str = "Filtering by exact Elemental Resistance unreasonably increases the price";
const ALL_ELEMENTS: &str = "Only adds small value compared to total res, unless high roll";
const RUNE_CHAOS: &str = "Chaos Resistance that comes only from a rune has no value";
const ANOINTMENT: &str = "The buyer will likely change what it allocates";
const FOR_CRAFTING: &str = "Select only if you price it as a base item for crafting";
const ROOM: &str = "Select only if it has 5 modifiers, or 6 and one of them is crafted";
const LOW_LEVEL: &str = "The item level is too low for the best modifiers";
const LOW_SKILL: &str = "Granted skills below the highest level rarely add value";
const NO_CANNON: &str = "This is not a Trarthan Cannon";
const SMALLEST: &str = "It has far less of this attribute than of the others";
const SAME: &str = "It is the same on every one of them";
const RUNES: &str = "The buyer can replace the runes";

pub(super) const CANNON: &str = "Trarthan Cannon";
const UNREVEALED: &str = "pseudo.pseudo_number_of_unrevealed_mods";
const INCURSION: [&str; 11] = [
    "Guatelitzi's",
    "Xopec's",
    "Topotante's",
    "Tacati's",
    "Matatl's",
    "of Matatl",
    "Citaqualotl's",
    "of Citaqualotl",
    "of Tacati",
    "of Guatelitzi",
    "of Puhuarte",
];
/// What players look at the physical damage of, and not only at all of it.
const PHYSICAL: [&str; 12] = [
    "weapon.oneaxe",
    "weapon.twoaxe",
    "weapon.onesword",
    "weapon.twosword",
    "weapon.onemace",
    "weapon.twomace",
    "weapon.bow",
    "weapon.warstaff",
    "weapon.crossbow",
    "weapon.spear",
    "weapon.flail",
    "weapon.trap",
];

/// These unique items have more sockets than others of their class.
const MANY_SOCKETS: [(&str, i32); 8] = [
    ("Atziri's Splendour", 6),
    ("Runeseeker's Call", 5),
    ("Greymake", 4),
    ("Morior Invictus", 4),
    ("The Bringer of Rain", 4),
    ("Serle's Grit", 3),
    ("Darkness Enthroned", 2),
    ("Mahuxotl's Machination", 2),
];
/// What is in their sockets makes these what they are.
const WITH_RUNES: [&str; 2] = ["Morior Invictus", "Darkness Enthroned"];
const JEWEL_SOCKET: &str = "Destroys all Augment Sockets on the item to create a Jewel Socket";
/// Nothing on it can be added up.
const NO_SUMS: &str = "Split Personality";
/// With so few rows that say something, each of them matters.
const FEW: usize = 3;

/// How many sockets such an item usually has.
fn usual_sockets(gear: &Gear) -> i32 {
    if let Some((_, sockets)) = MANY_SOCKETS.iter().find(|(name, _)| gear.unique_name() == Some(name)) {
        return *sockets;
    }
    match (gear.kind, gear.class.category) {
        (Some("Grasping Ring" | "Corona Amulet" | "Stalking Belt"), _) => 1,
        (
            _,
            "armour.chest" | "weapon.twoaxe" | "weapon.twomace" | "weapon.twosword" | "weapon.crossbow" | "weapon.bow" | "weapon.warstaff"
            | "weapon.staff" | "weapon.talisman" | "weapon.trap",
        ) => 2,
        (_, "armour.quiver" | "weapon.rod") => 0,
        (_, category) if category.starts_with("armour.") || category.starts_with("weapon.") => 1,
        _ => 0,
    }
}

/// From this level on an item can have every modifier.
fn best_level(category: &str) -> i32 {
    match category {
        "weapon.wand" | "weapon.staff" => 81,
        RELIC => 80,
        "jewel" => 1,
        _ => 82,
    }
}

/// The same thing from one or several modifiers.
struct Known {
    place: usize,
    source: Source,
    is_corruption: bool,
    /// The places of the modifiers and of the lines in them.
    parts: Vec<(usize, usize)>,
}

/// The numbers of something, still exact.
#[derive(Clone, Copy, Default)]
struct Range {
    value: f64,
    least: f64,
    most: f64,
}

impl Range {
    fn of(value: f64) -> Self {
        Self { value, least: value, most: value }
    }

    fn with(self, other: Self, join: impl Fn(f64, f64) -> f64) -> Self {
        Self { value: join(self.value, other.value), least: join(self.least, other.least), most: join(self.most, other.most) }
    }

    fn plus(self, other: Self) -> Self {
        self.with(other, |a, b| a + b)
    }

    fn times(self, other: Self) -> Self {
        self.with(other, |a, b| a * b)
    }

    fn map(self, change: impl Fn(f64) -> f64) -> Self {
        Self { value: change(self.value), least: change(self.least), most: change(self.most) }
    }
}

struct Builder<'a> {
    gear: &'a Gear,
    rarity: Rarity,
    category: &'static str,
    /// Everything it has that no row tells yet.
    left: Vec<Known>,
    rows: Vec<Row>,
}

pub(super) fn checks(gear: &Gear, rarity: Rarity, unidentified: bool) -> Vec<Check> {
    let category = gear.class.category;
    let is_unique = rarity == Rarity::Unique;
    let is_plain = matches!(category, "flask.life" | "flask.mana" | RELIC) && !is_unique;
    let build = |preset: Preset| Check {
        preset,
        rows: rows(gear, rarity, preset),
        chips: chips(gear, rarity, preset, unidentified),
        // A unique one is always searched for by its name or its type.
        is_exact: !is_unique && (preset != Preset::Pseudo || matches!(category, "flask.charm" | RELIC) || gear.has_only_type()),
    };
    if unidentified || rarity == Rarity::Normal || is_plain {
        return vec![build(Preset::Exact)];
    }
    let facts = &gear.facts;
    // Somebody has finished it already, or nobody can.
    let is_finished = is_unique || facts.quality == 2000 || !facts.is_open();
    let is_wanted = is_fractured(gear)
        || category == "jewel" && rarity == Rarity::Magic
        || facts.level >= best_level(category) - 15
        || facts.sockets.unwrap_or(0) > usual_sockets(gear) && usual_sockets(gear) > 0
        || facts.quality > 2000;
    let crafting = (!is_finished && is_wanted).then(|| build(Preset::Base));
    [build(Preset::Pseudo)].into_iter().chain(crafting).collect()
}

/// How many of its sockets hold something that nobody can take out or replace.
fn bound_sockets(gear: &Gear) -> i32 {
    let stats = gear.modifiers.iter().filter(|modifier| modifier.source == Source::Rune).flat_map(|modifier| &modifier.stats);
    stats.filter(|stat| traits::is_one_of(stat.place, &traits::BOUND)).count() as i32
}

fn is_fractured(gear: &Gear) -> bool {
    gear.modifiers.iter().any(|modifier| modifier.source == Source::Fractured)
}

fn place(id: &str) -> usize {
    traits::trait_of(id).expect("it is in the table")
}

// ---------- the chips ----------

fn chips(gear: &Gear, rarity: Rarity, preset: Preset, unidentified: bool) -> Vec<Chip> {
    let (facts, category) = (&gear.facts, gear.class.category);
    let is_exact = preset != Preset::Pseudo;
    let mut chips = Vec::new();
    let mut add = |id: &str, name: &'static str, value: Option<i32>, is_on: bool| {
        chips.push(Chip { place: place(id), name, value: value.map(|value| value * 100), is_on, counts_off: false });
    };
    let is_always_magic = category.starts_with("flask.");
    if rarity == Rarity::Magic && (category == "jewel" || is_exact && !is_always_magic) {
        add("only_magic", "Magic", None, true);
    }
    if rarity == Rarity::Normal {
        add("only_normal", "Normal", None, true);
    }
    let best = best_level(category);
    let is_unique = rarity == Rarity::Unique;
    if facts.level > 0 && best > 1 && !is_unique {
        let is_on = is_exact && !category.starts_with("flask.") || facts.unrevealed > 0;
        add("ilvl", "Item Level:", Some(facts.level.min(best)), is_on);
    }
    if rarity == Rarity::Rare && !is_exact && (1..=75).contains(&facts.needed_level) && (1..=75).contains(&facts.level) {
        add("lvl", "Req. Level:", Some(facts.needed_level), false);
    }
    // Whoever buys it can still fill the empty ones.
    let usual = usual_sockets(gear);
    let sockets = if !facts.corrupted { facts.sockets.unwrap_or(0).max(usual) } else { facts.sockets.unwrap_or(0) } - bound_sockets(gear);
    if usual > 0 && sockets > 0 {
        add("rune_sockets", "Sockets:", Some(sockets), facts.sockets.unwrap_or(0) > usual || facts.corrupted);
    }
    let quality = facts.quality / 100;
    let is_useful = category.starts_with("flask.") || usual > 0 && !category.starts_with("accessory.");
    match category {
        "flask.life" | "flask.mana" if quality >= 20 => add("quality", "Quality:", Some(quality), quality > 20),
        _ if quality > 20 && is_useful => add("quality", "Quality:", Some(quality), rarity != Rarity::Rare),
        "flask.charm" if quality > 0 => add("quality", "Quality:", Some(quality), quality >= 10),
        _ => {}
    }
    if facts.unidentified_tier > 0 {
        add("unidentified_tier", "Unidentified Tier:", Some(facts.unidentified_tier), facts.unidentified_tier >= 5);
    }
    // Among unique ones only another that nobody has identified is like it, whatever its tier.
    if unidentified && (is_unique || facts.unidentified_tier == 0) {
        add("unidentified", "Unidentified", None, is_unique);
    }
    if facts.unrevealed > 0 {
        add(UNREVEALED, "Unrevealed:", Some(facts.unrevealed), is_unique);
    }
    for (is_there, id, name) in [(facts.mirrored, "not_mirrored", "Mirrored"), (facts.sanctified, "not_sanctified", "Sanctified")] {
        if is_there {
            chips.push(Chip { place: place(id), name, value: None, is_on: true, counts_off: true });
        }
    }
    chips
}

// ---------- the rows ----------

/// Everything the modifiers give, each thing once.
fn known(gear: &Gear) -> Vec<Known> {
    let mut all: Vec<Known> = Vec::new();
    let key = |place: usize| traits::traits()[place].line.unwrap_or(usize::MAX - place);
    for (i, modifier) in gear.modifiers.iter().enumerate() {
        for (j, stat) in modifier.stats.iter().enumerate() {
            let source = traits::traits()[stat.place].source;
            let source = if source == Source::Skill { source } else { modifier.source };
            let is_same = |known: &&mut Known| {
                key(known.place) == key(stat.place) && (known.source == source || known.source.is_affix() && source.is_affix())
            };
            match all.iter_mut().find(is_same) {
                Some(known) => {
                    if known.parts.iter().all(|(modifier, _)| *modifier != i) {
                        known.parts.push((i, j));
                    }
                    if source == Source::Fractured && known.source != source {
                        known.source = source;
                        known.place = traits::from_source(known.place, source).unwrap_or(known.place);
                    }
                }
                None => all.push(Known { place: stat.place, source, is_corruption: modifier.is_corruption, parts: vec![(i, j)] }),
            }
        }
    }
    all
}

fn rows(gear: &Gear, rarity: Rarity, preset: Preset) -> Vec<Row> {
    let mut builder = Builder { gear, rarity, category: gear.class.category, left: known(gear), rows: Vec::new() };
    match preset {
        Preset::Pseudo => builder.pseudo(),
        Preset::Base | Preset::Exact => builder.exact(),
    }
    if rarity == Rarity::Unique {
        builder.keep_what_differs();
    }
    builder.rows
}

/// The number of a text that stands for its value: `Adds 5 to 9`, and 3 to 4 more of the same → `Adds 8 to 13`.
fn added(texts: &[&str]) -> Option<String> {
    let split = |text: &str| -> (Vec<String>, Vec<i32>) {
        let (mut words, mut numbers, mut rest) = (Vec::new(), Vec::new(), text);
        while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
            let (value, length) = traits::number(&rest[start..]);
            words.push(rest[..start].to_string());
            numbers.push(value);
            rest = &rest[start + length..];
        }
        words.push(rest.to_string());
        (words, numbers)
    };
    let (words, mut sum) = split(texts.first()?);
    for text in &texts[1..] {
        let (others, numbers) = split(text);
        if others != words {
            return None;
        }
        sum.iter_mut().zip(numbers).for_each(|(sum, number)| *sum += number);
    }
    let numbers = sum.into_iter().map(digits).chain([String::new()]);
    Some(words.into_iter().zip(numbers).map(|(word, number)| word + &number).collect())
}

/// Without the plus that the game writes before most numbers.
fn without_plus(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        let is_sign = letter == '+' && letters.peek().is_some_and(|next| next.is_ascii_digit() || *next == '#');
        if !is_sign {
            result.push(letter);
        }
    }
    result
}

impl Builder<'_> {
    fn modifier(&self, (modifier, _): (usize, usize)) -> &Modifier {
        &self.gear.modifiers[modifier]
    }

    /// All of what these parts give, and whether the game tells it with a part of one.
    fn total(&self, parts: &[(usize, usize)], times: impl Fn(usize) -> i32) -> (Range, bool) {
        let stats = parts.iter().map(|(modifier, stat)| &self.gear.modifiers[*modifier].stats[*stat]);
        let add = |(sum, has_part): (Range, bool), stat: &super::Stat| {
            let times = times(stat.place) as f64 / 100.0;
            let own = Range { value: stat.roll.value as f64, least: stat.roll.least as f64, most: stat.roll.most as f64 };
            (sum.plus(own.map(|value| value * times)), has_part || stat.has_part)
        };
        stats.fold((Range::default(), false), add)
    }

    fn badges(&self, tag: Tag, parts: &[(usize, usize)]) -> Vec<(i32, Badge)> {
        let is_told = matches!(tag, Tag::Explicit | Tag::Desecrated | Tag::Fractured | Tag::Crafted | Tag::Pseudo | Tag::Property);
        let badge = |tier: i32| match tier {
            1 if is_told && self.category != "jewel" => Some((tier, Badge::Best)),
            2 if is_told && self.category != "jewel" => Some((tier, Badge::Good)),
            2.. if !is_told || self.category == "jewel" => Some((tier, Badge::Plain)),
            _ => None,
        };
        let mut all: Vec<(i32, Badge)> = parts.iter().filter_map(|part| badge(self.modifier(*part).tier?)).collect();
        all.sort_by_key(|(tier, _)| *tier);
        all
    }

    fn row(&self, tag: Tag, text: String, place: usize, extent: Option<Extent>, parts: Vec<Part>) -> Row {
        let places: Vec<(usize, usize)> = parts.iter().map(|part| (part.modifier, part.stat)).collect();
        Row {
            text,
            tag,
            ways: vec![Way { name: "", place, extent }],
            way: 0,
            slack: Slack::Usual,
            is_on: false,
            hidden: None,
            quality: None,
            badges: self.badges(tag, &places),
            parts,
        }
    }

    /// Nobody can make a magic item better any more, so it is only as good as it is.
    fn is_fixed(&self) -> bool {
        self.rarity == Rarity::Magic && !self.gear.facts.is_open()
    }

    /// What can hardly be better is not looked for with less of it.
    fn slack(&self, place: usize, parts: &[(usize, usize)], extent: &Extent, usual: Slack) -> Slack {
        if self.is_fixed() || traits::is_one_of(place, &traits::CHARM_SLOT) {
            return Slack::None;
        }
        let is_best = |part: &(usize, usize)| {
            let modifier = self.modifier(*part);
            modifier.tier == Some(1) && modifier.source == Source::Fractured
        };
        let is_perfect = if extent.less_is_better { extent.value <= extent.least } else { extent.value >= extent.most };
        let is_final = self.rarity == Rarity::Unique || self.rarity == Rarity::Magic && self.category == "jewel";
        let counts = is_final || parts.iter().any(is_best);
        if counts && is_perfect {
            Slack::None
        } else {
            usual
        }
    }

    /// A modifier as the game writes it.
    fn as_written(&self, known: &Known, usual: Slack) -> Row {
        let trait_ = &traits::traits()[known.place];
        let is_choice = trait_.ids[0].contains('|');
        let modifiers = || known.parts.iter().map(|part| self.modifier(*part));
        let tag = match known.source {
            Source::Enchant if known.is_corruption => Tag::Corrupted,
            Source::Enchant => Tag::Enchant,
            _ if is_choice || self.is_variant(known) => Tag::Variant,
            Source::Fractured => Tag::Fractured,
            Source::Desecrated => Tag::Desecrated,
            Source::Crafted => Tag::Crafted,
            Source::Relic => Tag::Relic,
            Source::Implicit => Tag::Implicit,
            Source::Skill => Tag::Skill,
            Source::Rune => Tag::Rune,
            _ if modifiers().any(|modifier| modifier.is_mutated) => Tag::Mutated,
            _ if modifiers().any(|modifier| INCURSION.contains(&modifier.name.as_str())) => Tag::Incursion,
            _ => Tag::Explicit,
        };
        let texts: Vec<&str> =
            known.parts.iter().map(|(modifier, stat)| self.gear.modifiers[*modifier].stats[*stat].text.as_str()).collect();
        let is_same = texts.iter().all(|text| *text == texts[0]) && !trait_.has_value;
        let text = if is_same { Some(texts[0].to_string()) } else { added(&texts) };
        let text = without_plus(&text.unwrap_or_else(|| texts.join(" + ")));
        let (range, has_part) = self.total(&known.parts, |_| 1);
        let extent = trait_.has_value.then(|| {
            // "20% reduced": the game says it with a number that is above zero.
            let is_digit = |c: char| c.is_ascii_digit();
            // But the hyphen of "Non-Damaging" is no minus.
            let has_minus = text.split('-').skip(1).any(|rest| rest.starts_with(is_digit));
            let is_reversed = range.value < 0.0 && !has_minus && text.contains(is_digit);
            let digits = if has_part && trait_.digits == Digits::Whole { Digits::Few } else { trait_.digits };
            Extent { is_exact: trait_.is_exact, ..extent(range, digits, trait_.lower_is_better, is_reversed) }
        });
        let gives = |(modifier, stat): &(usize, usize)| Part {
            modifier: *modifier,
            stat: *stat,
            gives: extent.map(|_| self.gear.modifiers[*modifier].stats[*stat].roll.value),
        };
        let mut row = self.row(tag, text, known.place, extent, known.parts.iter().map(gives).collect());
        row.slack = extent.map_or(usual, |extent| self.slack(known.place, &known.parts, &extent, usual));
        row.is_on = is_choice;
        row
    }

    // ---------- the usual check ----------

    fn pseudo(&mut self) {
        // What was done to a modifier does not matter to whoever wears it.
        for known in &mut self.left {
            if matches!(known.source, Source::Fractured | Source::Desecrated | Source::Crafted) {
                if let Some(place) = traits::from_source(known.place, Source::Modifier) {
                    (known.place, known.source) = (place, Source::Modifier);
                }
            }
        }
        let is_unique = self.rarity == Rarity::Unique;
        match self.category {
            // Its own modifiers say how good it is, and the numbers above them come from its type and its runes too.
            _ if is_unique => {}
            "armour.quiver" => {}
            category if category.starts_with("armour.") => self.defences(),
            category if category.starts_with("weapon.") => self.damage(),
            _ => {}
        }
        // What others have put into their sockets would count in the sums.
        if !is_unique || usual_sockets(self.gear) == 0 && self.gear.unique_name() != Some(NO_SUMS) {
            self.sums();
        }
        let mut left = std::mem::take(&mut self.left);
        if self.gear.facts.is_open() {
            let is_special = |source: Source| matches!(source, Source::Fractured | Source::Desecrated | Source::Crafted);
            left.retain(|known| !is_special(known.source));
            // They are told once more as what they are, but only those lines that this was done to.
            let mut again = known(self.gear);
            again.retain(|known| is_special(known.source));
            for known in &mut again {
                known.parts.retain(|(modifier, _)| self.gear.modifiers[*modifier].source == known.source);
            }
            left.extend(again.into_iter().filter(|known| !known.parts.is_empty()));
        }
        let rows: Vec<Row> = left.iter().map(|known| self.as_written(known, Slack::Usual)).collect();
        self.rows.extend(rows);
        // Until they are seen, nobody knows what matters on it.
        if self.gear.facts.unrevealed > 0 {
            self.rows.iter_mut().for_each(|row| row.is_on = false);
        }
        if let Some(room) = self.room(Some(ROOM)) {
            self.rows.push(room);
        }
        let is_open = self.gear.facts.is_open();
        let is_anointed = is_open && matches!(self.category, "accessory.amulet" | "accessory.ring");
        for row in &mut self.rows {
            let known = &traits::traits()[row.ways[0].place];
            match row.tag {
                Tag::Fractured | Tag::Desecrated | Tag::Crafted if traits::from_source(row.ways[0].place, Source::Modifier).is_some() => {
                    row.hidden = Some(FOR_CRAFTING);
                }
                Tag::Skill => {
                    let is_best = row.ways[0].extent.is_none_or(|extent| extent.value >= 19.0);
                    (row.is_on, row.hidden) = (is_best, (!is_best).then_some(LOW_SKILL));
                }
                Tag::Enchant if row.is_on && is_anointed && !known.is_dear => {
                    (row.is_on, row.hidden) = (false, Some(ANOINTMENT));
                }
                _ => {}
            }
        }
        let is_low = self.gear.facts.level > 0 && self.gear.facts.level < best_level(self.category) - 3;
        if self.rarity == Rarity::Magic && is_open && is_low {
            let mut row = self.row(Tag::Pseudo, "Rarity: Magic".into(), place("only_magic"), None, Vec::new());
            row.hidden = Some(LOW_LEVEL);
            self.rows.push(row);
        }
        if !is_unique {
            self.no_cannon(Some(NO_CANNON));
        }
    }

    /// Of some unique items every one has other modifiers, and only a few that are always there.
    fn is_variant(&self, known: &Known) -> bool {
        let Some(Naming::Known(unique)) = &self.gear.unique else { return false };
        let can_be = match known.source {
            Source::Modifier => true,
            Source::Implicit => self.gear.kind.is_some_and(|kind| kind.starts_with("Runemastered")),
            _ => false,
        };
        can_be && unique.fixed().is_some_and(|fixed| !traits::is_one_of(known.place, fixed))
    }

    /// Whatever is the same on all unique items of the name says nothing about this one.
    fn keep_what_differs(&mut self) {
        let has_runes = self.gear.unique_name().is_some_and(|name| WITH_RUNES.contains(&name));
        for row in &mut self.rows {
            row.ways.iter_mut().filter_map(|way| way.extent.as_mut()).for_each(|extent| extent.of_range = true);
            let way = &row.ways[0];
            let differs = way.extent.is_some_and(|extent| extent.least < extent.most);
            let is_enchanted = row.parts.iter().any(|part| self.gear.modifiers[part.modifier].source == Source::Enchant);
            let why = match row.tag {
                // Hardly any jewel has one, so there it says something.
                Tag::Implicit if self.category == "jewel" => continue,
                Tag::Implicit | Tag::Explicit if !differs => SAME,
                Tag::Pseudo if !differs && !is_enchanted => SAME,
                Tag::Rune if !has_runes && traits::traits()[way.place].text != JEWEL_SOCKET => RUNES,
                _ => continue,
            };
            // What says nothing is not asked for either.
            (row.is_on, row.hidden) = (false, row.hidden.or(Some(why)));
        }
        if self.rows.iter().filter(|row| row.hidden.is_none()).count() <= FEW {
            self.rows.iter_mut().filter(|row| row.hidden.is_none()).for_each(|row| row.is_on = true);
        }
    }

    /// Every crossbow is found together with the cannons, which are something else.
    fn no_cannon(&mut self, hidden: Option<&'static str>) {
        if self.category == "weapon.crossbow" && self.gear.kind != Some(CANNON) {
            let mut row = self.row(Tag::Not, "Cannot load or fire Ammunition".into(), place("no_cannon"), None, Vec::new());
            (row.is_on, row.hidden) = (true, hidden);
            self.rows.push(row);
        }
    }

    /// Room for another modifier, if there is some.
    fn room(&self, hidden: Option<&'static str>) -> Option<Row> {
        let usual = match self.rarity {
            Rarity::Magic => 1,
            Rarity::Rare if matches!(self.category, "jewel" | RELIC) => 2,
            Rarity::Rare => 3,
            _ => return None,
        };
        if !self.gear.facts.is_open() {
            return None;
        }
        let more = |number: u32| {
            let stats = self.gear.modifiers.iter().flat_map(|modifier| &modifier.stats);
            let more = stats.filter(|stat| traits::is_one_of(stat.place, &[number])).map(|stat| stat.roll.value / 100);
            (usual + more.sum::<i32>()).max(0)
        };
        let most = [more(traits::MORE_PREFIXES), more(traits::MORE_SUFFIXES)];
        let count = |affix: Affix| {
            let is_one = |modifier: &&Modifier| modifier.source.is_affix() && modifier.affix == Some(affix);
            self.gear.modifiers.iter().filter(is_one).count() as i32
        };
        let own = [count(Affix::Prefix), count(Affix::Suffix)];
        let (total, most_total) = (own[0] + own[1], most[0] + most[1]);
        if total == 0 || total == most_total {
            return None;
        }
        let left = [("Any", "affix", most_total - total), ("Prefix", "prefix", most[0] - own[0]), ("Suffix", "suffix", most[1] - own[1])];
        let way = |(name, kind, count): (&'static str, &str, i32)| Way {
            name,
            place: place(&format!("pseudo.pseudo_number_of_empty_{kind}_mods")),
            extent: Some(extent(Range::of(count as f64), Digits::Whole, false, false)),
        };
        // Where one kind is full, the other one tells more.
        let usual = match () {
            _ if own[1] == most[1] => "Prefix",
            _ if own[0] == most[0] => "Suffix",
            _ => "Any",
        };
        let ways: Vec<Way> = left.into_iter().filter(|(.., count)| *count > 0).map(way).collect();
        let at = ways.iter().position(|way| way.name == usual)?;
        let count = ways[at].extent.map_or(0, |extent| extent.shown());
        let row = self.row(Tag::Empty, format!("{} Empty Modifier", digits(count)), ways[at].place, None, Vec::new());
        Some(Row { ways, way: at, slack: Slack::None, hidden, ..row })
    }

    // ---------- the numbers above the modifiers ----------

    /// All the modifiers that change something in the same way.
    fn makers(&self, numbers: &[u32]) -> Vec<(usize, usize)> {
        self.left.iter().filter(|known| traits::is_one_of(known.place, numbers)).flat_map(|known| known.parts.iter().copied()).collect()
    }

    /// What a number is, and what it could be if its modifiers were as bad or as good as they can be.
    fn made(&self, total: i32, makes: &Makes, quality: Option<i32>, is_time: bool) -> (Range, Vec<Part>) {
        let (flat, more) = (self.makers(makes.flat), self.makers(makes.more));
        let (added, _) = self.total(&flat, |_| 1);
        let percent = self.total(&more, |_| 1).0.map(|value| 1.0 + value / 100.0);
        let own = quality.map_or(1.0, |_| 1.0 + self.gear.facts.quality as f64 / 10_000.0);
        let best = quality.map_or(1.0, |quality| 1.0 + quality as f64 / 100.0);
        let total = total as f64 / 100.0;
        // The quicker something is, the less time it takes.
        let base = if is_time { total * percent.value } else { total / own / percent.value - added.value };
        let range = match is_time {
            true => percent.map(|percent| base / percent),
            false => added.map(|added| base + added).times(percent).map(|value| value * best),
        };
        let gives = |part: &(usize, usize)| {
            let value = self.gear.modifiers[part.0].stats[part.1].roll.value;
            match (makes.flat.is_empty(), makes.more.is_empty()) {
                (false, true) => Some(value),
                (true, false) => Some((base * value as f64 / 100.0).round() as i32),
                _ => None,
            }
        };
        let parts = more.iter().chain(&flat).map(|part| Part { modifier: part.0, stat: part.1, gives: gives(part) }).collect();
        (range, parts)
    }

    fn property(&mut self, id: &str, range: Range, parts: Vec<Part>, is_on: bool) -> &mut Row {
        let place = place(id);
        let known = &traits::traits()[place];
        let extent = extent(range, known.digits, known.lower_is_better, false);
        let text = known.text.replacen('#', &digits(extent.shown()), 1);
        let mut row = self.row(Tag::Property, text, place, Some(extent), parts);
        row.is_on = is_on;
        if self.is_fixed() {
            row.slack = Slack::None;
        }
        self.rows.push(row);
        self.rows.last_mut().expect("it was put there just now")
    }

    /// The quality it is compared with: whoever buys it uses the usual one at least, as long as it can be changed.
    fn quality(&self) -> i32 {
        let own = self.gear.facts.quality / 100;
        if self.gear.facts.is_open() {
            own.max(20)
        } else {
            own
        }
    }

    /// These modifiers are told by the numbers they have made.
    fn drop_makers(&mut self, all: &[&Makes]) {
        let is_told = |known: &Known| {
            all.iter().any(|makes| traits::is_one_of(known.place, makes.flat) || traits::is_one_of(known.place, makes.more))
        };
        self.left.retain(|known| !is_told(known));
    }

    fn defences(&mut self) {
        let facts = self.gear.facts.clone();
        let quality = self.quality();
        let shown = facts.is_open().then_some(quality);
        for (id, total, makes) in
            [("ar", facts.armour, &traits::ARMOUR), ("ev", facts.evasion, &traits::EVASION), ("es", facts.shield, &traits::ENERGY_SHIELD)]
        {
            if total > 0 {
                let (range, parts) = self.made(total, makes, Some(quality), false);
                self.property(id, range, parts, true).quality = shown;
            }
        }
        for (id, total, makes) in [("block", facts.block, &traits::BLOCK), ("ward", facts.ward, &traits::WARD)] {
            if total > 0 {
                let (range, parts) = self.made(total, makes, None, false);
                self.property(id, range, parts, false);
            }
        }
        if facts.armour + facts.evasion + facts.shield + facts.ward + facts.block > 0 {
            self.drop_makers(&[&traits::ARMOUR, &traits::EVASION, &traits::ENERGY_SHIELD, &traits::WARD, &traits::BLOCK]);
        }
    }

    fn damage(&mut self) {
        let facts = self.gear.facts.clone();
        let quality = self.quality();
        let shown = facts.is_open().then_some(quality);
        let (speed, speed_parts) = self.made(facts.speed, &traits::ATTACK_SPEED, None, false);
        let (hit, mut physical_parts) = self.made(facts.physical, &traits::PHYSICAL, Some(quality), false);
        let elements = [&traits::LIGHTNING_DAMAGE, &traits::COLD_DAMAGE, &traits::FIRE_DAMAGE];
        let numbers: Vec<u32> = elements.iter().flat_map(|makes| makes.flat).copied().collect();
        let of_elements = |builder: &Self, numbers: &[u32], total: i32| {
            let parts = builder.makers(numbers);
            let (own, _) = builder.total(&parts, |_| 1);
            let part = |part: &(usize, usize)| Part {
                modifier: part.0,
                stat: part.1,
                gives: Some(builder.gear.modifiers[part.0].stats[part.1].roll.value),
            };
            let base = total as f64 / 100.0 - own.value;
            (own.map(|value| value + base).times(speed), parts.iter().map(part).collect::<Vec<_>>())
        };
        let physical = hit.times(speed);
        let (elemental, elemental_parts) = of_elements(self, &numbers, facts.elemental);
        // Trade counts it too, although nobody looks for it alone.
        let chaos = Range::of(facts.chaos as f64 / 100.0).times(speed);
        let all = physical.plus(elemental).plus(chaos);
        if facts.elemental + facts.chaos > 0 {
            let parts = elemental_parts.iter().chain(&physical_parts).map(|part| Part { gives: None, ..*part }).collect();
            self.property("dps", all, parts, true).quality = shown;
        }
        if facts.elemental > 0 {
            let is_low = elemental.value / all.value < 0.15;
            // Which element it is can only be told by the modifiers.
            let ways: Vec<Way> = [("Fire", "edps_fire", 2), ("Cold", "edps_cold", 1), ("Lightning", "edps_lightning", 0)]
                .into_iter()
                .filter_map(|(name, id, element)| {
                    let numbers = elements[element].flat;
                    let total = self.total(&self.makers(numbers), |_| 1).0.value;
                    let extent = extent(of_elements(self, numbers, (total * 100.0) as i32).0, Digits::Whole, false, false);
                    (total > 0.0).then(|| Way { name, place: place(id), extent: Some(extent) })
                })
                .collect();
            let row = self.property("edps", elemental, elemental_parts, !is_low);
            row.hidden = is_low.then_some(LOW_ELEMENTAL);
            if !ways.is_empty() {
                row.ways[0].name = "Any";
                row.ways.extend(ways);
            }
        }
        if facts.physical > 0 {
            let is_low = physical.value / all.value < 0.67;
            let is_on = !is_low && PHYSICAL.contains(&self.category);
            physical_parts.iter_mut().for_each(|part| part.gives = None);
            let row = self.property("pdps", physical, physical_parts, is_on);
            (row.quality, row.hidden) = (shown, is_low.then_some(LOW_PHYSICAL));
        }
        if facts.speed > 0 {
            self.property("aps", speed, speed_parts, false);
        }
        if facts.crit > 0 {
            let (range, parts) = self.made(facts.crit, &traits::CRIT_CHANCE, None, false);
            self.property("crit", range, parts, false);
        }
        if facts.reload > 0 {
            let (range, parts) = self.made(facts.reload, &traits::ATTACK_SPEED, None, true);
            self.property("reload_time", range, parts, false);
        }
        if facts.spirit > 0 {
            let (range, parts) = self.made(facts.spirit, &traits::SPIRIT, None, false);
            self.property("spirit", range, parts, true);
        }
        if facts.speed + facts.crit + facts.elemental + facts.physical + facts.spirit > 0 {
            let only_flat = Makes { flat: traits::CRIT_CHANCE.flat, more: &[] };
            let makes = [&traits::PHYSICAL, &traits::ATTACK_SPEED, &only_flat, elements[0], elements[1], elements[2], &traits::SPIRIT];
            self.drop_makers(&makes);
        }
    }

    // ---------- the sums ----------

    fn sums(&mut self) {
        let times =
            |sum: &Sum, place: usize| sum.parts.iter().find(|(number, _)| traits::is_one_of(place, &[*number])).map(|(_, times)| *times);
        let mut found: Vec<Row> = Vec::new();
        for sum in &SUMS {
            let of_sum = |known: &&Known| times(sum, known.place).is_some();
            let parts: Vec<(usize, usize)> = self.left.iter().filter(of_sum).flat_map(|known| known.parts.iter().copied()).collect();
            let is_there = |number: u32| {
                parts.iter().any(|(modifier, stat)| traits::is_one_of(self.gear.modifiers[*modifier].stats[*stat].place, &[number]))
            };
            if parts.is_empty() || sum.needed.is_some_and(|needed| !is_there(needed)) {
                continue;
            }
            let (range, has_part) = self.total(&parts, |place| times(sum, place).unwrap_or(0));
            found.push(self.sum(sum, range, has_part, &parts));
        }
        self.left.retain(|known| SUMS.iter().all(|sum| times(sum, known.place).is_none()));

        let id = |row: &Row| traits::traits()[row.ways[0].place].ids[0].as_str();
        let value = |row: &Row| row.ways[0].extent.map_or(0.0, |extent| extent.value);
        // Of the single resistances only the highest one says something, and hardly that.
        let highest = |found: &[Row], ids: &[&str; 3]| {
            let mut all: Vec<(f64, usize)> =
                found.iter().enumerate().filter(|(_, row)| ids.contains(&id(row))).map(|(i, row)| (value(row), i)).collect();
            all.sort_by(|a, b| b.0.total_cmp(&a.0));
            all
        };
        let elements = highest(&found, &traits::ONE_ELEMENT);
        let best = elements.first().filter(|best| elements.get(1).is_none_or(|next| next.0 != best.0)).map(|(_, i)| *i);
        if let Some(best) = best {
            found[best].hidden = Some(ONE_ELEMENT);
        }
        let mut gone: Vec<usize> = elements.iter().map(|(_, i)| *i).filter(|i| Some(*i) != best).collect();

        let attributes = highest(&found, &traits::ONE_ATTRIBUTE);
        if let [first, second, third] = attributes[..] {
            let to_all = found.iter().position(|row| id(row) == traits::ALL_ATTRIBUTES);
            if to_all.is_some() && first.0 == third.0 {
                gone.extend([first.1, second.1, third.1]);
            } else {
                gone.extend(to_all);
                if third.0 / first.0 < 0.3 {
                    found[third.1].hidden = Some(SMALLEST);
                    if second.0 == third.0 {
                        found[second.1].hidden = Some(SMALLEST);
                    }
                }
            }
        }

        if let Some(all) = found.iter().position(|row| id(row) == traits::ALL_ELEMENTS) {
            match self.to_all_elements(&found[all]) {
                Some(row) => found[all] = row,
                None => gone.push(all),
            }
        }
        gone.sort_unstable();
        for i in gone.into_iter().rev() {
            found.remove(i);
        }
        self.rows.extend(found);
    }

    fn sum(&self, sum: &Sum, range: Range, has_part: bool, parts: &[(usize, usize)]) -> Row {
        let place = place(sum.id);
        let extent = extent(range, if has_part { Digits::Few } else { Digits::Whole }, false, false);
        let text = without_plus(&traits::traits()[place].text).replacen('#', &digits(extent.shown()), 1);
        let times = |place: usize| sum.parts.iter().find(|(number, _)| traits::is_one_of(place, &[*number])).map_or(0, |(_, times)| *times);
        let part = |(modifier, stat): &(usize, usize)| {
            let own = &self.gear.modifiers[*modifier].stats[*stat];
            Part { modifier: *modifier, stat: *stat, gives: Some(own.roll.value * times(own.place)) }
        };
        let mut row = self.row(Tag::Pseudo, text, place, Some(extent), parts.iter().map(part).collect());
        row.slack = self.slack(place, parts, &extent, Slack::Usual);
        let only = |source: Source| parts.len() == 1 && self.modifier(parts[0]).source == source;
        row.is_on = match sum.id {
            traits::CHAOS_RESISTANCE if only(Source::Rune) => {
                row.hidden = Some(RUNE_CHAOS);
                false
            }
            // Every item of its type has it.
            traits::MOVEMENT_SPEED if only(Source::Implicit) => false,
            _ => sum.is_on,
        };
        row
    }

    /// As much as there is of each of the three elements. `None`: one of them is missing.
    fn to_all_elements(&self, row: &Row) -> Option<Row> {
        let parts: Vec<(usize, usize)> = row.parts.iter().map(|part| (part.modifier, part.stat)).collect();
        let of = |id: &str| {
            let sum = SUMS.iter().find(|sum| sum.id == id).expect("it is in the table");
            let is_in = |place: usize| sum.parts.iter().any(|(number, _)| traits::is_one_of(place, &[*number]));
            self.total(&parts, |place| is_in(place) as i32).0
        };
        let least = traits::ONE_ELEMENT.map(of).into_iter().min_by(|a, b| a.value.total_cmp(&b.value))?;
        let extent = extent(least, Digits::Whole, false, false);
        let text = without_plus(&traits::traits()[row.ways[0].place].text).replacen('#', &digits(extent.shown()), 1);
        let ways = vec![Way { extent: Some(extent), ..row.ways[0].clone() }];
        (least.value != 0.0).then(|| Row { text, ways, is_on: false, hidden: Some(ALL_ELEMENTS), ..row.clone() })
    }

    // ---------- for whoever crafts ----------

    fn exact(&mut self) {
        let has_fractured = is_fractured(self.gear);
        // What is written on every one of its type says nothing about a fractured one, and runes can be replaced.
        let is_unique = self.rarity == Rarity::Unique;
        self.left.retain(|known| match known.source {
            // The others are only there once it is identified.
            source if is_unique => source == Source::Implicit,
            Source::Rune => false,
            Source::Implicit => !has_fractured,
            Source::Modifier => matches!(self.rarity, Rarity::Magic | Rarity::Rare),
            _ => true,
        });
        let slack = if self.category == RELIC { Slack::None } else { Slack::Tight };
        let is_all = matches!(self.category, "flask.charm" | RELIC);
        for known in std::mem::take(&mut self.left) {
            let mut row = self.as_written(&known, slack);
            let is_good = row.parts.iter().any(|part| self.gear.modifiers[part.modifier].tier.is_some_and(|tier| tier <= 2));
            row.is_on = match row.tag {
                _ if is_all => true,
                Tag::Explicit if has_fractured => false,
                Tag::Explicit => is_good,
                Tag::Desecrated | Tag::Crafted => false,
                _ => true,
            };
            self.rows.push(row);
        }
        if let Some(mut room) = self.room(None) {
            room.is_on = true;
            self.rows.push(room);
        }
        if !is_unique {
            self.no_cannon(None);
        }
    }
}

fn extent(range: Range, digits: Digits, less_is_better: bool, is_reversed: bool) -> Extent {
    let (of_range, is_exact) = (false, false);
    Extent { value: range.value, least: range.least, most: range.most, digits, less_is_better, is_reversed, of_range, is_exact }
}

#[cfg(test)]
mod tests;
