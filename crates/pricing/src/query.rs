//! What to search for.

use item::gear::{digits, Source};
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
}

impl QuerySpec {
    /// The searches for an item, from the strictest one on. The first finds only items that are not
    /// worse. With a few percent less there are often thousands of far cheaper ones, and trade shows
    /// the cheapest first, so they would set the price.
    pub(super) fn steps(item: &Item, settings: &Settings) -> Vec<Self> {
        let own = compared(item, settings);
        let strict = Self::with_limits(item, own.clone(), settings);
        let mut steps = Vec::new();
        if settings.widen_search {
            let has_extras = own.iter().any(|(measure, _)| is_extra(item, *measure));
            let weaker = if has_extras { WIDEN_EXTRAS } else { WIDEN_STEPS };
            steps.extend(weaker.map(|(less, missing)| strict.loosened(item, &own, settings.similarity - less, missing)));
        }
        steps.insert(0, strict);
        steps.dedup();
        steps
    }

    /// Everything that matters must have at least `percent` of the item's own value, except for
    /// `missing` of the extras of a tablet.
    pub fn new(item: &Item, percent: i32, missing: usize, settings: &Settings) -> Self {
        let own = compared(item, settings);
        Self::with_limits(item, Limits::new(), settings).loosened(item, &own, percent, missing)
    }

    /// The same search with limits chosen by hand.
    pub fn with_limits(item: &Item, limits: Limits, settings: &Settings) -> Self {
        let mut target = item.target();
        target.eight_mods &= settings.match_eight_mods;
        Self {
            target,
            // Without this, cheap unidentified items would be compared with ordinary ones.
            identified: (item.rarity != Rarity::Normal).then_some(!item.unidentified),
            corrupted: settings.match_corrupted.then_some(item.corrupted),
            limits: in_order(limits),
            extras: Vec::new(),
            missing: 0,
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
        }
    }

    /// The player has chosen every condition, and nothing here knows more about them than trade does.
    pub fn is_chosen(&self) -> bool {
        self.limits.iter().any(|(measure, _)| measure.of_gear().is_some())
    }

    /// Whether every listing that fits `other` also fits this wider search.
    pub(super) fn covers(&self, other: &Self) -> bool {
        if self.is_chosen() || other.is_chosen() {
            return self == other;
        }
        let Self { target, identified, corrupted, limits, extras, missing } = self;
        if (target, identified, corrupted) != (&other.target, &other.identified, &other.corrupted) {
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

    pub(super) fn is_unfiltered(&self) -> bool {
        self.limits.is_empty()
    }

    pub fn limit(&self, measure: Measure) -> Option<i32> {
        self.limits.iter().find(|(m, _)| *m == measure).map(|(_, limit)| *limit)
    }

    /// How many modifiers of a tablet a listing has to have.
    pub fn needed_mods(&self) -> usize {
        self.limits.iter().filter(|(measure, _)| measure.is_modifier()).count() - self.missing
    }

    /// The groups of modifiers a listing must have.
    fn stats(&self) -> Value {
        let mut all = Vec::new();
        let mut groups = Vec::new();
        if self.target.eight_mods {
            all.push(json!({"id": "pseudo.pseudo_number_of_affix_mods", "value": {"min": 8}}));
        }
        let at_least = |count: usize, filters: Vec<Value>| json!({"type": "count", "value": {"min": count}, "filters": filters});
        let mut some = Vec::new();
        for (measure, limit) in &self.limits {
            if let Some(known) = measure.of_gear().filter(|known| known.source != Source::Property) {
                let filter = |id: &String| match known.has_value {
                    true => json!({"id": id, "value": at_limit(*measure, *limit)}),
                    false => json!({"id": id}),
                };
                let filters: Vec<Value> = known.ids.iter().map(filter).collect();
                if filters.len() > 1 {
                    groups.push(at_least(1, filters));
                } else {
                    all.extend(filters);
                }
                continue;
            }
            let stat = match measure {
                Measure::Property(_) | Measure::Trait(_) => None, // `to_json` asks for these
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

    pub fn to_json(&self, settings: &Settings, shown: Shown) -> Value {
        let option = |value: &str| json!({"option": value});
        let mut misc = Map::new();
        if let Some(identified) = self.identified {
            misc.insert("identified".into(), option(if identified { "true" } else { "false" }));
        }
        if let Some(corrupted) = self.corrupted {
            misc.insert("corrupted".into(), option(if corrupted { "true" } else { "false" }));
        }
        let mut trade = Map::new();
        if shown.one_per_seller {
            trade.insert("collapse".into(), option("true"));
        }
        if let Some(most) = shown.up_to {
            trade.insert("price".into(), json!({"max": most}));
        }
        if settings.listed_within != ListedWithin::Any {
            trade.insert("indexed".into(), option(settings.listed_within.id()));
        }

        let mut map = Map::new();
        if let Some(tier) = self.target.tier {
            map.insert("map_tier".into(), json!({"min": tier, "max": tier}));
        }
        let (mut equipment, mut kind) = (Map::new(), Map::new());
        kind.insert("category".into(), option(self.target.category));
        kind.insert("rarity".into(), option(self.target.rarity));
        for (measure, limit) in &self.limits {
            if let Measure::Property(i) = measure {
                map.insert(PROPS[*i].trade_filter.into(), json!({"min": limit}));
            }
            if let Some(known) = measure.of_gear().filter(|known| known.source == Source::Property) {
                let id = known.ids[0].as_str();
                let group = if matches!(id, "ilvl" | "quality") { &mut kind } else { &mut equipment };
                group.insert(id.into(), at_limit(*measure, *limit));
            }
        }

        let mut filters = json!({"type_filters": {"filters": kind}});
        for (name, group) in [("equipment_filters", equipment), ("map_filters", map), ("misc_filters", misc), ("trade_filters", trade)] {
            if !group.is_empty() {
                filters[name] = json!({"filters": group});
            }
        }
        let mut query = json!({
            "status": {"option": settings.listing_status.id()},
            "stats": self.stats(),
            "filters": filters,
        });
        for (key, name) in [("type", self.target.base), ("name", self.target.unique)] {
            if let Some(name) = name {
                query[key] = json!(name);
            }
        }
        json!({"query": query, "sort": {"price": "asc"}})
    }
}

/// The least that is still good enough, or the most, in the numbers of trade.
fn at_limit(measure: Measure, limit: i32) -> Value {
    // Written like this no number gets longer than it is.
    let number: Value = digits(limit).parse::<serde_json::Number>().map_or(Value::Null, Value::Number);
    if measure.lower_is_better() {
        json!({"max": number})
    } else {
        json!({"min": number})
    }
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
    // What is whole stays whole: nobody has 136.8 Life. And of what there is much, nobody looks for a part of one.
    let is_whole = measure.of_gear().is_some() && (value % 100 == 0 || value.abs() >= 2_000);
    let step = if is_whole { 100.0 } else { 1.0 };
    let limit = ((limit / step).round() * step) as i32;
    // The item itself always fits.
    if measure.lower_is_better() {
        limit.max(value)
    } else {
        limit.min(value)
    }
}

/// What a similar item has to have of something this one has so much of, unless the player wants it otherwise. `similarity`
/// is the one of the settings.
pub fn usual_limit(measure: Measure, value: i32, similarity: i32) -> i32 {
    let is_threshold = measure.of_gear().is_some_and(|known| known.is_threshold());
    loosen(measure, value, if is_threshold { 100 } else { similarity })
}

/// Everything that decides which listings an item is compared with. While this stays the same, the
/// price does not need a new search.
#[derive(Clone, Debug, PartialEq)]
pub struct Conditions {
    steps: Vec<QuerySpec>,
    kind: (ListingStatus, ListedWithin),
    sample: i32,
}

/// What to search for, one after another. Limits chosen by hand are used as they are.
pub(super) fn steps(item: &Item, custom: Option<&[(Measure, i32)]>, settings: &Settings) -> Vec<QuerySpec> {
    match custom {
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
        Self { steps: steps(item, custom, settings), kind: (settings.listing_status, settings.listed_within), sample: settings.sample }
    }
}

#[cfg(test)]
mod tests;
