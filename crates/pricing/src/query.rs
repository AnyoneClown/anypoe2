//! What to search for.

use super::choice::{Choice, Terms};
use item::gear::{digits, traits, Gear, Preset, Source};
use item::piece::level_of;
use item::{Item, Limits, Measure, Rarity, Role, Target, PROPS};
use serde_json::{json, Map, Value};
use settings::{ListedWithin, ListingStatus, Settings};
use trade::Listing;

/// How much weaker items may be with every further step: how many percent less they may have, and how
/// many of the extras of a tablet they may lack. A step costs one search.
const WIDEN_STEPS: [(i32, usize); 3] = [(0, 0), (15, 0), (30, 0)];
/// The same for a tablet with extras. They change the price less than the value of a key modifier, so
/// they go first.
const WIDEN_EXTRAS: [(i32, usize); 3] = [(0, 1), (0, usize::MAX), (15, usize::MAX)];

/// The most searches one item needs: the strict one, and all the steps. What trade finds too many of may need two more, but
/// it hardly ever needs all the steps.
pub const MOST_STEPS: usize = 1 + WIDEN_STEPS.len();

/// Which of the listings that fit trade is to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// Only the cheapest one of each seller.
    pub one_per_seller: bool,
    /// Only those that cost no more Exalted Orbs than this, by the rates of trade.
    pub up_to: Option<u32>,
}

/// Search conditions: "the same kind of item, and what matters is not worse".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuerySpec {
    pub target: Target,
    /// `None`: it does not matter.
    pub identified: Option<bool>,
    pub corrupted: Option<bool>,
    /// Always in the same order.
    pub limits: Limits,
    /// The modifiers of a tablet that a listing may lack, and how many of them. The price comes from
    /// the others, so those are always needed: trade shows the cheapest first, and the cheapest
    /// tablets are the ones without what everybody wants.
    pub extras: Vec<Measure>,
    pub missing: usize,
    /// Also from sellers who have to be there.
    in_person: bool,
    /// Only for something to wear or to hold.
    wanted: Option<Box<Wanted>>,
}

/// What the player wants of something to wear or to hold, as trade has to be asked.
#[derive(Clone, Debug, Default, Eq)]
struct Wanted {
    /// Everything the item has, in the order in which the player sees it.
    all: Vec<Condition>,
    /// What none of them may be: `mirrored`.
    never: Vec<&'static str>,
    status: Option<&'static str>,
    listed: Option<&'static str>,
    currency: Option<&'static str>,
}

/// Two of them are the same if trade gives the same answer, and that does not depend on what is switched off.
impl PartialEq for Wanted {
    fn eq(&self, other: &Self) -> bool {
        let of = |wanted: &Self| (wanted.status, wanted.listed, wanted.currency);
        let chosen = |wanted: &'_ Self| wanted.all.iter().filter(|condition| condition.is_on).copied().collect::<Vec<_>>();
        of(self) == of(other) && self.never == other.never && chosen(self) == chosen(other)
    }
}

/// One of the things it has. Those that were not chosen are told to the site too: whoever opens it there finds them switched
/// off, and only has to click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Condition {
    place: usize,
    least: Option<i32>,
    most: Option<i32>,
    is_on: bool,
}

impl QuerySpec {
    /// The searches for an item, from the strictest one on. The first finds only items that are not
    /// worse. With a few percent less there are often thousands of far cheaper ones, and trade shows
    /// the cheapest first, so they would set the price.
    pub(super) fn steps(item: &Item, settings: &Settings) -> Vec<Self> {
        let own = compared(item, settings);
        let strict = Self::with_limits(item, own.clone(), settings);
        let mut steps = Vec::new();
        if item.piece().is_some() {
            // One is like another, so there are no weaker ones.
            return strict.or_in_person(settings);
        }
        if settings.widen_search {
            let has_extras = own.iter().any(|(measure, _)| is_extra(item, *measure));
            let weaker = if has_extras { WIDEN_EXTRAS } else { WIDEN_STEPS };
            steps.extend(weaker.map(|(less, missing)| strict.loosened(item, &own, settings.similarity - less, missing)));
        }
        steps.insert(0, strict);
        steps.dedup();
        steps
    }

    /// This search, and then the same one with those who have to be there: some of what is sold only on the trade site cannot
    /// be bought right away from anybody.
    fn or_in_person(self, settings: &Settings) -> Vec<Self> {
        let is_instant = settings.listing_status == ListingStatus::Securable;
        let in_person = is_instant.then(|| Self { in_person: true, ..self.clone() });
        std::iter::once(self).chain(in_person).collect()
    }

    /// Everything that matters must have at least `percent` of the item's own value, except for
    /// `missing` of the extras of a tablet.
    pub fn new(item: &Item, percent: i32, missing: usize, settings: &Settings) -> Self {
        let own = compared(item, settings);
        Self::with_limits(item, Limits::new(), settings).loosened(item, &own, percent, missing)
    }

    /// The same search with limits chosen by hand.
    pub fn with_limits(item: &Item, limits: Limits, settings: &Settings) -> Self {
        if let Some(gear) = item.gear() {
            return Self::of_gear(item, gear, limits, settings);
        }
        let mut target = item.target();
        target.eight_mods &= settings.match_eight_mods;
        Self {
            target,
            // Without this, cheap unidentified items would be compared with ordinary ones.
            identified: (item.rarity != Rarity::Normal && item.piece().is_none()).then_some(!item.unidentified),
            corrupted: settings.match_corrupted.then_some(item.corrupted),
            limits: in_order(limits),
            extras: Vec::new(),
            missing: 0,
            in_person: false,
            wanted: None,
        }
    }

    /// The rules for what is not a modifier are those of Exiled Exchange 2 (MIT, see NOTICE.txt).
    fn of_gear(item: &Item, gear: &Gear, limits: Limits, settings: &Settings) -> Self {
        let (choice, facts) = (Choice::of(gear, &limits, settings), &gear.facts);
        let has = |id: &str| limits.iter().any(|(measure, _)| measure.id() == id);
        let (check, picks) = (&gear.checks[choice.check], choice.picks());
        let rows = check.rows.iter().zip(&picks.rows).map(|(row, picked)| Condition {
            place: row.ways[picked.way].place,
            least: picked.least,
            most: picked.most,
            is_on: picked.is_on,
        });
        let mut all: Vec<Condition> = rows.collect();
        // An older version may have asked for something that is told in another way now.
        let is_told = |place: usize| check.rows.iter().any(|row| row.ways.iter().any(|way| way.place == place));
        let others = limits.iter().filter_map(|(measure, _)| if let Measure::Trait(place) = measure { Some(*place) } else { None });
        for place in others.filter(|place| !matches!(traits()[*place].source, Source::Property | Source::Choice) && !is_told(*place)) {
            let (least, most) = ends(&limits, place);
            all.push(Condition { place, least, most, is_on: true });
        }

        let is_corrupted = facts.corrupted != choice.other_corruption;
        let is_unique = item.rarity == Rarity::Unique;
        // What is done to a magic jewel cannot be done to a corrupted one, so there it matters both ways.
        let is_told_apart = item.rarity == Rarity::Magic && gear.class.category == "jewel";
        let is_sanctified = facts.sanctified && !has("not_sanctified");
        let is_open = !facts.unmodifiable && !is_sanctified;
        let never = [
            ("twice_corrupted", is_corrupted && !facts.twice_corrupted && is_open),
            (
                "fractured_item",
                check.preset != Preset::Pseudo && !is_unique && gear.modifiers.iter().all(|m| m.source != Source::Fractured),
            ),
            // Hardly any unique item is one of these, so there only the chip asks for it.
            ("mirrored", !facts.mirrored && !is_unique || has("not_mirrored")),
            ("sanctified", if facts.sanctified || is_corrupted && !is_told_apart { has("not_sanctified") } else { !is_unique }),
        ];
        let own = item.target();
        let rarity = match () {
            _ if has("only_magic") => "magic",
            _ if has("only_normal") => "normal",
            _ => own.rarity,
        };
        let Terms { status, listed, currency } = choice.terms;
        let never = never.into_iter().filter(|(_, on)| *on).map(|(name, _)| name).collect();
        Self {
            target: Target { base: gear.kind.filter(|_| is_unique || has("exact_type")), rarity, ..own },
            identified: has("unidentified").then_some(false),
            corrupted: (is_open && (!is_corrupted || is_told_apart)).then_some(is_corrupted),
            limits: in_order(limits),
            extras: Vec::new(),
            missing: 0,
            in_person: false,
            wanted: Some(Box::new(Wanted { all, never, status, listed, currency })),
        }
    }

    fn loosened(&self, item: &Item, own: &[(Measure, i32)], percent: i32, missing: usize) -> Self {
        let (extras, mut limits): (Limits, Limits) = own.iter().partition(|(measure, _)| is_extra(item, *measure));
        // Without a key modifier the extras are all there is, so one of them has to stay.
        let has_key = limits.iter().any(|(measure, _)| measure.is_modifier());
        let missing = missing.min(if has_key { extras.len() } else { extras.len().saturating_sub(1) });
        // When none of them is needed, they are no condition at all.
        let is_needed = missing < extras.len();
        if is_needed {
            limits.extend(&extras);
        }
        let may_lack = is_needed && missing > 0;
        Self {
            target: self.target.clone(),
            identified: self.identified,
            corrupted: self.corrupted,
            limits: in_order(limits.into_iter().map(|(measure, value)| (measure, loosen(measure, value, percent))).collect()),
            extras: if may_lack { extras.iter().map(|(measure, _)| *measure).collect() } else { Vec::new() },
            missing: if may_lack { missing } else { 0 },
            in_person: self.in_person,
            wanted: None,
        }
    }

    /// The player has chosen every condition, and nothing here knows more about them than trade does.
    pub fn is_chosen(&self) -> bool {
        self.wanted.is_some()
    }

    /// Whether every listing that fits `other` also fits this wider search.
    pub(super) fn covers(&self, other: &Self) -> bool {
        if self.is_chosen() || other.is_chosen() {
            return self == other;
        }
        let Self { target, identified, corrupted, limits, extras, missing, in_person, wanted: _ } = self;
        if (target, identified, corrupted, in_person) != (&other.target, &other.identified, &other.corrupted, &other.in_person) {
            return false;
        }
        // What the listings may lack here: for sure, and only if they lack it there too.
        let (mut lacking, mut unsure) = (0, 0);
        for (measure, limit) in limits {
            let is_asked = other.limits.iter().any(|(same, stricter)| same == measure && measure.is_within(*stricter, *limit));
            match (is_asked, other.extras.contains(measure)) {
                (true, false) => {}
                _ if !extras.contains(measure) => return false,
                (true, true) => unsure += 1,
                (false, _) => lacking += 1,
            }
        }
        lacking + unsure.min(other.missing) <= *missing
    }

    pub(super) fn matches(&self, listing: &Listing) -> bool {
        if self.is_chosen() {
            return true;
        }
        let mut lacking = 0;
        for (measure, limit) in &self.limits {
            if !listing.value(*measure).is_some_and(|value| measure.is_within(value, *limit)) {
                if !self.extras.contains(measure) {
                    return false;
                }
                lacking += 1;
            }
        }
        lacking <= self.missing
    }

    /// Whether it finds everything there is, so that nothing more can be found.
    pub(super) fn is_unfiltered(&self, settings: &Settings) -> bool {
        let is_piece = self.target.category.is_empty();
        self.limits.is_empty() && !(is_piece && settings.listing_status == ListingStatus::Securable)
    }

    pub fn limit(&self, measure: Measure) -> Option<i32> {
        self.limits.iter().find(|(m, _)| *m == measure).map(|(_, limit)| *limit)
    }

    /// How many modifiers of a tablet a listing has to have.
    pub fn needed_mods(&self) -> usize {
        self.limits.iter().filter(|(measure, _)| measure.is_modifier()).count() - self.missing
    }

    /// Whether trade shows prices in one currency only.
    pub(super) fn has_currency(&self) -> bool {
        self.wanted.as_ref().is_some_and(|wanted| wanted.currency.is_some())
    }

    /// The groups of modifiers a listing must have.
    fn stats(&self) -> Value {
        if let Some(wanted) = &self.wanted {
            return self.stats_of_gear(wanted);
        }
        let mut all = Vec::new();
        let mut groups = Vec::new();
        if self.target.eight_mods {
            all.push(json!({"id": "pseudo.pseudo_number_of_affix_mods", "value": {"min": 8}}));
        }
        let at_least = |count: usize, filters: Vec<Value>| json!({"type": "count", "value": {"min": count}, "filters": filters});
        let mut some = Vec::new();
        for (measure, limit) in &self.limits {
            let stat = match measure {
                // `to_json` asks for the first ones, and the others are never here.
                Measure::Property(_) | Measure::Points => None,
                Measure::Trait(_) | Measure::Far(_) | Measure::Present(_) => None,
                Measure::Uses => {
                    all.push(json!({"id": "pseudo.pseudo_number_of_uses_remaining", "value": {"min": limit}}));
                    None
                }
                Measure::Modifier(_) => measure.stat(),
            };
            let Some(stat) = stat else { continue };
            let filter = |id: &u32| {
                let mut filter = json!({"id": format!("explicit.stat_{id}")});
                if stat.has_value {
                    filter["value"] = if stat.lower_is_better { json!({"max": limit}) } else { json!({"min": limit}) };
                }
                filter
            };
            let filters: Vec<Value> = stat.ids.iter().map(filter).collect();
            if self.extras.contains(measure) {
                some.extend(filters);
            } else if filters.len() > 1 {
                groups.push(at_least(1, filters));
            } else {
                all.extend(filters);
            }
        }
        if !some.is_empty() {
            groups.push(at_least(self.extras.len() - self.missing, some));
        }
        groups.insert(0, json!({"type": "and", "filters": all}));
        Value::Array(groups)
    }

    fn stats_of_gear(&self, wanted: &Wanted) -> Value {
        let (mut all, mut groups, mut unwanted) = (Vec::new(), Vec::new(), Vec::new());
        // Only what is off has to be told.
        let switched = |mut value: Value, is_on: bool| {
            if !is_on {
                value["disabled"] = json!(true);
            }
            value
        };
        for condition in &wanted.all {
            let (known, is_on) = (&traits()[condition.place], condition.is_on);
            let range = range(condition.least, condition.most);
            let filter = |id: &String| switched(json!({"id": id, "value": range}), is_on);
            let filters: Vec<Value> = known.ids.iter().map(filter).collect();
            match (known.source, known.ids[0].as_str()) {
                (Source::Choice, "no_cannon") if is_on => unwanted.push(json!({"id": CANNON})),
                // Exactly one of these three is true, and it has a number.
                (Source::Choice, id) if id.starts_with("pseudo.") => {
                    let one = json!({"min": 1, "max": 1});
                    groups.push(switched(json!({"type": "count", "value": one, "filters": filters}), is_on));
                }
                // They have filters of their own.
                (Source::Property | Source::Choice, _) => {}
                _ if filters.len() > 1 => {
                    groups.push(switched(json!({"type": "count", "value": {"min": 1}, "filters": filters}), is_on));
                }
                _ => all.extend(filters),
            }
        }
        let unrevealed = self.limits.iter().find(|(measure, _)| measure.id() == UNREVEALED);
        all.extend(unrevealed.map(|(_, count)| json!({"id": UNREVEALED, "value": range(Some(*count), None)})));
        // Whoever looks for one element does not want the others in it.
        if let Some(element) = ELEMENTS.iter().find(|(way, _)| self.limits.iter().any(|(measure, _)| measure.id() == *way)) {
            let others = ELEMENTS.iter().filter(|other| *other != element);
            let ids = others.flat_map(|(_, number)| ADDED_BY.map(|source| json!({"id": format!("{source}.stat_{number}")})));
            groups.push(json!({"type": "not", "filters": ids.collect::<Vec<_>>()}));
        }
        if !unwanted.is_empty() {
            groups.push(json!({"type": "not", "filters": unwanted}));
        }
        groups.insert(0, json!({"type": "and", "filters": all}));
        Value::Array(groups)
    }

    /// The filters of trade for the numbers of something to wear or to hold: the group and the name of each.
    fn numbers_of_gear(&self) -> Vec<(&'static str, &'static str, Value)> {
        let mut all: Vec<(&'static str, &'static str, Value)> = Vec::new();
        for (measure, _) in &self.limits {
            let (Measure::Trait(place) | Measure::Far(place) | Measure::Present(place)) = *measure else { continue };
            let known = &traits()[place];
            let (group, name) = match (known.source, known.ids[0].as_str()) {
                (Source::Property, id @ ("ilvl" | "quality")) => ("type_filters", id),
                (Source::Property, id) => ("equipment_filters", id),
                (Source::Choice, "lvl") => ("req_filters", "lvl"),
                (Source::Choice, "unidentified_tier") => ("misc_filters", "unidentified_tier"),
                (Source::Choice, id) if id.starts_with("edps_") => ("equipment_filters", "edps"),
                _ => continue,
            };
            if all.iter().all(|(_, other, _)| *other != name) {
                let (least, most) = ends(&self.limits, place);
                all.push((group, name, range(least, most)));
            }
        }
        all
    }

    pub fn to_json(&self, settings: &Settings, shown: Shown) -> Value {
        let option = |value: &str| json!({"option": value});
        let mut misc = Map::new();
        if let Some(identified) = self.identified {
            misc.insert("identified".into(), option(if identified { "true" } else { "false" }));
        }
        if let Some(corrupted) = self.corrupted {
            misc.insert("corrupted".into(), option(if corrupted { "true" } else { "false" }));
        }
        let wanted = self.wanted.as_deref();
        for name in wanted.iter().flat_map(|wanted| &wanted.never) {
            misc.insert(name.to_string(), option("false"));
        }
        if self.limits.iter().any(|(measure, _)| measure.id() == UNREVEALED) {
            misc.insert("veiled".into(), option("true"));
        }
        let mut trade = Map::new();
        if shown.one_per_seller {
            trade.insert("collapse".into(), option("true"));
        }
        if let Some(most) = shown.up_to {
            trade.insert("price".into(), json!({"max": most}));
        }
        if let Some(currency) = wanted.and_then(|wanted| wanted.currency) {
            trade.insert("price".into(), option(currency));
        }
        let listed = wanted.and_then(|wanted| wanted.listed).unwrap_or(settings.listed_within.id());
        if listed != ListedWithin::Any.id() {
            trade.insert("indexed".into(), option(listed));
        }

        let mut map = Map::new();
        if let Some(tier) = self.target.tier {
            map.insert("map_tier".into(), json!({"min": tier, "max": tier}));
        }
        let (mut equipment, mut kind) = (Map::new(), Map::new());
        // The type or the name says it already.
        let is_told = wanted.is_some() && (self.target.base.is_some() || self.target.unique.is_some());
        if !self.target.category.is_empty() && !is_told {
            kind.insert("category".into(), option(self.target.category));
        }
        if !self.target.rarity.is_empty() {
            kind.insert("rarity".into(), option(self.target.rarity));
        }
        for (measure, limit) in &self.limits {
            match measure {
                Measure::Property(i) => drop(map.insert(PROPS[*i].trade_filter.into(), json!({"min": limit}))),
                Measure::Points => {
                    let level = self.target.base.and_then(|name| level_of(name, *limit));
                    misc.extend(level.map(|level| ("area_level".to_string(), json!({"min": level}))));
                }
                _ => {}
            }
        }
        let mut needed = Map::new();
        for (group, name, range) in self.numbers_of_gear() {
            let group = match group {
                "type_filters" => &mut kind,
                "misc_filters" => &mut misc,
                "req_filters" => &mut needed,
                _ => &mut equipment,
            };
            group.insert(name.into(), range);
        }

        let mut filters = json!({});
        let groups = [
            ("type_filters", kind),
            ("equipment_filters", equipment),
            ("req_filters", needed),
            ("map_filters", map),
            ("misc_filters", misc),
            ("trade_filters", trade),
        ];
        for (name, group) in groups {
            if !group.is_empty() {
                filters[name] = json!({"filters": group});
            }
        }
        let status = if self.in_person { ListingStatus::Available } else { settings.listing_status };
        let status = wanted.and_then(|wanted| wanted.status).unwrap_or(status.id());
        let mut query = json!({
            "status": {"option": status},
            "stats": self.stats(),
            "filters": filters,
        });
        for (key, name) in [("type", self.target.base), ("name", self.target.unique.as_deref())] {
            if let Some(name) = name {
                query[key] = json!(name);
            }
        }
        json!({"query": query, "sort": {"price": "asc"}})
    }
}

const CANNON: &str = "implicit.stat_3663551379";
const UNREVEALED: &str = "pseudo.pseudo_number_of_unrevealed_mods";
/// The ways to look for the damage of one element, and the number of the modifiers that add it.
const ELEMENTS: [(&str, u32); 3] = [("edps_fire", 709508406), ("edps_cold", 1037193709), ("edps_lightning", 3336890334)];
/// Whatever an item can have such a modifier from.
const ADDED_BY: [&str; 6] = ["explicit", "fractured", "enchant", "rune", "desecrated", "crafted"];

/// The least and the most of something that these conditions allow.
fn ends(limits: &[(Measure, i32)], place: usize) -> (Option<i32>, Option<i32>) {
    let limit = |measure: Measure| limits.iter().find(|(known, _)| *known == measure).map(|(_, limit)| *limit);
    let (usual, far) = (limit(Measure::Trait(place)), limit(Measure::Far(place)));
    if Measure::Trait(place).lower_is_better() {
        (far, usual)
    } else {
        (usual, far)
    }
}

/// The same in the numbers of trade.
fn range(least: Option<i32>, most: Option<i32>) -> Value {
    // Written like this no number gets longer than it is.
    let number = |limit: i32| digits(limit).parse::<serde_json::Number>().map_or(Value::Null, Value::Number);
    let ends = [("min", least), ("max", most)];
    Value::Object(ends.into_iter().filter_map(|(name, limit)| Some((name.to_string(), number(limit?)))).collect())
}

/// What counts, with the item's own values.
fn compared(item: &Item, settings: &Settings) -> Limits {
    let mut own = item.measures();
    own.retain(|(measure, value)| match measure {
        Measure::Property(i) => settings.compares(item, *measure) && *value >= settings.notable(&PROPS[*i]),
        _ => settings.compares(item, *measure),
    });
    own
}

/// A tablet without this modifier is only somewhat cheaper.
fn is_extra(item: &Item, measure: Measure) -> bool {
    measure.is_modifier() && item.role(measure) != Role::Key
}

fn in_order(mut limits: Limits) -> Limits {
    // No waystone has less than nothing of a property.
    limits.retain(|(measure, limit)| !measure.is_property() || *limit > 0);
    limits.sort_unstable();
    limits
}

/// The limit for a value: a part of it, or for what is bad about a tablet, a bit more of it. Those
/// of waystones are rounded down, so that similar stones share one search.
fn loosen(measure: Measure, value: i32, percent: i32) -> i32 {
    if percent == 100 || measure.is_flag() {
        return value;
    }
    if let Measure::Property(i) = measure {
        let limit = value * percent / 100;
        return (limit - limit % PROPS[i].step).max(1);
    }
    let slack = value.abs() as f64 * (100 - percent) as f64 / 100.0;
    let limit = if measure.lower_is_better() { value as f64 + slack } else { value as f64 - slack };
    let limit = limit.round() as i32;
    // The item itself always fits.
    if measure.lower_is_better() {
        limit.max(value)
    } else {
        limit.min(value)
    }
}

/// Everything that decides which listings an item is compared with. While this stays the same, the
/// price does not need a new search.
#[derive(Clone, Debug, PartialEq)]
pub struct Conditions {
    steps: Vec<QuerySpec>,
    kind: (ListingStatus, ListedWithin),
    sample: i32,
}

/// What to search for, one after another. Limits chosen by hand are used as they are, but they say nothing about the sellers.
pub(super) fn steps(item: &Item, custom: Option<&[(Measure, i32)]>, settings: &Settings) -> Vec<QuerySpec> {
    match custom {
        Some(limits) if item.piece().is_some() => QuerySpec::with_limits(item, limits.to_vec(), settings).or_in_person(settings),
        Some(limits) => vec![QuerySpec::with_limits(item, limits.to_vec(), settings)],
        // Only the player knows what matters on it, and nothing is searched for until they have told.
        None if item.gear().is_some() => vec![QuerySpec::with_limits(item, Limits::new(), settings)],
        None => QuerySpec::steps(item, settings),
    }
}

impl Conditions {
    /// Those of a price that was outdated already when it was saved: never the ones that are set.
    pub fn unknown() -> Self {
        Self { steps: Vec::new(), kind: Default::default(), sample: 0 }
    }

    pub fn new(item: &Item, custom: Option<&[(Measure, i32)]>, settings: &Settings) -> Self {
        let steps = steps(item, custom, settings);
        let (mut kind, mut sample) = ((settings.listing_status, settings.listed_within), settings.sample);
        // What the player has chosen is always shown from as many sellers, and its own terms come before the settings.
        if let Some(wanted) = &steps[0].wanted {
            sample = 0;
            if wanted.status.is_some() {
                kind.0 = Default::default();
            }
            if wanted.listed.is_some() {
                kind.1 = Default::default();
            }
        }
        Self { steps, kind, sample }
    }

    /// Whether the same is searched for. Who sells it and since when counts only where that was chosen by hand.
    pub fn is_same_search(&self, other: &Self) -> bool {
        self.steps == other.steps
    }
}

#[cfg(test)]
mod tests;
