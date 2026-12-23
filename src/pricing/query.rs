//! What to search for.

use crate::item::{Item, Limits, Measure, Rarity, Role, Target, PROPS};
use crate::settings::{ListedWithin, ListingStatus, Settings};
use crate::trade::Listing;
use serde_json::{json, Map, Value};

/// How much weaker items may be with every further step: how many percent less they may have, and how
/// many of the extras of a tablet they may lack. A step costs one search.
const WIDEN_STEPS: [(i32, usize); 3] = [(0, 0), (15, 0), (30, 0)];
/// The same for a tablet with extras. They change the price less than the value of a key modifier, so
/// they go first.
const WIDEN_EXTRAS: [(i32, usize); 3] = [(0, 1), (0, usize::MAX), (15, usize::MAX)];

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

    /// Whether every listing that fits `other` also fits this wider search.
    pub(super) fn covers(&self, other: &Self) -> bool {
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
            let stat = match measure {
                Measure::Property(_) => None, // `to_json` asks for these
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

    /// `one_per_seller` asks trade to show only the cheapest listing of each seller.
    pub fn to_json(&self, settings: &Settings, one_per_seller: bool) -> Value {
        let option = |value: &str| json!({"option": value});
        let mut misc = Map::new();
        if let Some(identified) = self.identified {
            misc.insert("identified".into(), option(if identified { "true" } else { "false" }));
        }
        if let Some(corrupted) = self.corrupted {
            misc.insert("corrupted".into(), option(if corrupted { "true" } else { "false" }));
        }
        let mut trade = Map::new();
        if one_per_seller {
            trade.insert("collapse".into(), option("true"));
        }
        if settings.listed_within != ListedWithin::Any {
            trade.insert("indexed".into(), option(settings.listed_within.id()));
        }

        let mut map = Map::new();
        if let Some(tier) = self.target.tier {
            map.insert("map_tier".into(), json!({"min": tier, "max": tier}));
        }
        for (measure, min) in &self.limits {
            if let Measure::Property(i) = measure {
                map.insert(PROPS[*i].trade_filter.into(), json!({"min": min}));
            }
        }

        let mut filters = json!({
            "type_filters": {"filters": {"category": {"option": self.target.category}, "rarity": {"option": self.target.rarity}}},
        });
        for (name, group) in [("map_filters", map), ("misc_filters", misc), ("trade_filters", trade)] {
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
    let slack = (value.abs() * (100 - percent)) as f64 / 100.0;
    let limit = if measure.lower_is_better() { value as f64 + slack } else { value as f64 - slack };
    limit.round() as i32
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
        None => QuerySpec::steps(item, settings),
    }
}

impl Conditions {
    pub fn new(item: &Item, custom: Option<&[(Measure, i32)]>, settings: &Settings) -> Self {
        Self { steps: steps(item, custom, settings), kind: (settings.listing_status, settings.listed_within), sample: settings.sample }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{listing, mins, stone, tablet, wanting, IDLE_MODS, MODS};
    use super::*;
    use crate::item::{table, Kind, PROP_COUNT};

    #[test]
    fn query_uses_only_notable_and_enabled_properties() {
        let settings = Settings::default();
        // Item Rarity 12 is too small, and Drop Chance is off by default.
        let spec = QuerySpec::new(&stone([12, 29, 19, 26, 100]), 90, 0, &settings);
        assert_eq!(mins(&spec), [0, 26, 16, 22, 0]);
        assert_eq!(mins(&QuerySpec::new(&stone([12, 29, 19, 26, 100]), 100, 0, &settings)), [0, 29, 19, 26, 0]);
        let q = spec.to_json(&settings, false);
        let map = &q["query"]["filters"]["map_filters"]["filters"];
        assert_eq!(map["map_tier"], json!({"min": 15, "max": 15}));
        assert_eq!(map["map_packsize"], json!({"min": 26}));
        assert_eq!(map["map_rare_monsters"], json!({"min": 16}));
        assert_eq!(map["map_magic_monsters"], json!({"min": 22}));
        assert!(map.get("map_iir").is_none() && map.get("map_bonus").is_none());
        assert_eq!(q["query"]["stats"][0]["filters"], json!([]));
        assert_eq!(q["query"]["status"]["option"], "securable");
        assert_eq!(q["query"]["filters"]["misc_filters"], json!({"filters": {"identified": {"option": "true"}}}));
        assert!(q["query"]["filters"].get("trade_filters").is_none());

        let lower = Settings { ignore_below: [("rarity".to_string(), 10)].into(), ..settings };
        assert_eq!(mins(&QuerySpec::new(&stone([12, 0, 0, 0, 0]), 90, 0, &lower)), [10, 0, 0, 0, 0]);
    }

    #[test]
    fn special_stones_are_searched_separately() {
        let mut w = stone([0; PROP_COUNT]);
        w.mods = Some(8);
        w.unidentified = true;
        w.corrupted = true;
        let settings = Settings { match_corrupted: true, listed_within: ListedWithin::Days3, ..Default::default() };
        let q = QuerySpec::new(&w, 90, 0, &settings).to_json(&settings, true);
        let filters = &q["query"]["filters"];
        assert_eq!(q["query"]["stats"][0]["filters"][0]["value"]["min"], 8);
        assert_eq!(filters["misc_filters"]["filters"], json!({"identified": {"option": "false"}, "corrupted": {"option": "true"}}));
        assert_eq!(filters["trade_filters"]["filters"], json!({"collapse": {"option": "true"}, "indexed": {"option": "3days"}}));
        let off = Settings { match_eight_mods: false, ..Default::default() };
        assert_eq!(QuerySpec::new(&w, 90, 0, &off).to_json(&off, false)["query"]["stats"][0]["filters"], json!([]));
    }

    #[test]
    fn wider_query_covers_narrower_one() {
        let s = Settings::default();
        let wide = QuerySpec::new(&stone([0, 20, 0, 0, 0]), 90, 0, &s);
        let narrow = QuerySpec::new(&stone([40, 30, 0, 0, 0]), 90, 0, &s);
        assert!(wide.covers(&narrow) && !narrow.covers(&wide));
        let other_tier = QuerySpec { target: Target { tier: Some(14), ..narrow.target.clone() }, ..narrow.clone() };
        assert!(!wide.covers(&other_tier));
    }

    #[test]
    fn a_tablet_is_searched_by_its_modifiers() {
        let settings = wanting(&IDLE_MODS);
        let item = tablet(10, &IDLE_MODS);
        let q = QuerySpec::new(&item, 90, 0, &settings).to_json(&settings, false);
        let query = &q["query"];
        assert_eq!((&query["type"], query.get("name")), (&json!("Breach Tablet"), None));
        assert_eq!(
            query["filters"],
            json!({
                "type_filters": {"filters": {"category": {"option": "map.tablet"}, "rarity": {"option": "nonunique"}}},
                "misc_filters": {"filters": {"identified": {"option": "true"}}},
            })
        );
        let find = |id: &str| {
            let groups = query["stats"].as_array().unwrap();
            let mut all = groups.iter().flat_map(|g| g["filters"].as_array().unwrap().iter().map(move |f| (&g["type"], f)));
            all.find(|(_, f)| f["id"] == id).unwrap_or_else(|| panic!("no {id} in {query}"))
        };
        assert_eq!(find("pseudo.pseudo_number_of_uses_remaining").1["value"], json!({"min": 9}));
        assert_eq!(find("explicit.stat_2017682521"), (&json!("and"), &json!({"id": "explicit.stat_2017682521", "value": {"min": 6}})));
        // Less is better here, and "reduced" is a negative number on trade.
        assert_eq!(find("explicit.stat_2282052746").1["value"], json!({"max": -23}));
        // Either of the two numbers this modifier has on trade.
        for id in ["explicit.stat_3042527515", "explicit.stat_1468737867"] {
            assert_eq!(find(id), (&json!("count"), &json!({"id": id, "value": {"min": 2}})));
        }
        let duplicated = QuerySpec::new(&item, 90, 0, &settings).limits.iter().find(|(m, _)| m.is_flag()).unwrap().0;
        assert!(find(&format!("explicit.stat_{}", duplicated.stat().unwrap().ids[0])).1.get("value").is_none());
    }

    #[test]
    fn only_the_extras_of_a_tablet_may_be_missing() {
        let settings = Settings::default();
        // How many modifiers there are in every step, how many of them may be missing, and the first value.
        let steps = |mods: &[&str]| -> Vec<(usize, usize, i32)> {
            let steps = QuerySpec::steps(&tablet(10, mods), &settings);
            let first = |s: &QuerySpec| s.limits.iter().find(|(m, _)| m.is_modifier()).map_or(0, |(_, limit)| *limit);
            steps.iter().map(|s| (s.needed_mods() + s.missing, s.missing, first(s))).collect()
        };
        let [hiveblood, wombgifts, effect, rarity] = MODS;
        let keys = steps(&[hiveblood, wombgifts]);
        assert_eq!(keys.iter().map(|step| (step.0, step.1)).collect::<Vec<_>>(), [(2, 0); 4]);
        let all = steps(&MODS);
        assert_eq!(all.iter().map(|step| (step.0, step.1)).collect::<Vec<_>>(), [(4, 0), (4, 1), (2, 0), (2, 0)]);
        // With one extra the second and the third step are the same.
        assert_eq!(steps(&[hiveblood, wombgifts, effect]).len(), 3);
        // Without a key one of the extras has to stay, or the price would be that of any tablet.
        assert_eq!(steps(&[effect, rarity]), [(2, 0, 20), (2, 1, 18), (2, 1, 15)]);
        assert_eq!(steps(&[effect]), [(1, 0, 20), (1, 0, 18), (1, 0, 15)]);
        // What nobody pays for is not searched for at all.
        assert!(steps(&IDLE_MODS).iter().all(|step| *step == (0, 0, 0)));
        assert_eq!(steps(&[hiveblood, wombgifts, IDLE_MODS[0]]), keys);
    }

    #[test]
    fn the_key_modifiers_are_always_asked_for() {
        let settings = Settings::default();
        let spec = QuerySpec::new(&tablet(10, &MODS), 90, 1, &settings);
        let stats = spec.stats();
        assert_eq!((&stats[1]["type"], &stats[1]["value"]), (&json!("count"), &json!({"min": 1})));
        // The uses and both keys; one of the extras has two numbers on trade.
        assert_eq!((stats[0]["filters"].as_array().unwrap().len(), stats[1]["filters"].as_array().unwrap().len()), (3, 3));
        let listed = |mods: &[&str]| Listing { values: tablet(10, mods).measures(), ..listing("a", 1.0, "exalted") };
        let [hiveblood, wombgifts, effect, rarity] = MODS;
        assert!(spec.matches(&listed(&MODS)) && spec.matches(&listed(&[hiveblood, wombgifts, rarity])));
        assert!(!spec.matches(&listed(&[hiveblood, wombgifts])) && !spec.matches(&listed(&[hiveblood, effect, rarity])));

        // What the player does not care about is not compared, and neither are the uses.
        let mut picky = Settings { tablet_uses: false, ..Settings::default() };
        picky.toggle_modifier(&tablet(10, &MODS), Measure::Modifier(table::read(effect).unwrap().0));
        let spec = QuerySpec::new(&tablet(10, &MODS), 90, 0, &picky);
        assert_eq!((spec.needed_mods(), spec.limit(Measure::Uses)), (3, None));

        // The modifiers of a unique tablet are always the same.
        let unique = Item { rarity: Rarity::Unique, ..tablet(10, &IDLE_MODS) };
        assert_eq!((QuerySpec::new(&unique, 60, 2, &settings).needed_mods(), QuerySpec::steps(&unique, &settings).len()), (4, 4));
    }

    #[test]
    fn a_limit_is_a_bit_worse_than_the_value() {
        let measure = |text: &str| Measure::Modifier(table::read(text).unwrap().0);
        let (shrines, reroll) = (measure(IDLE_MODS[1]), measure(IDLE_MODS[2]));
        for (m, value, percent, limit) in [
            (Measure::Property(1), 29, 100, 29),
            (Measure::Property(1), 29, 90, 26),
            (Measure::Property(1), 27, 90, 24),
            (Measure::Uses, 10, 90, 9),
            (Measure::Uses, 1, 60, 1),
            (shrines, 2, 75, 2),
            (shrines, 2, 60, 1),
            (shrines, 2, 100, 2),
            (reroll, -20, 90, -18),
            // Bad for the player, so a listing may be a bit worse here too.
            (reroll, 10, 60, 14),
            (measure("Breaches in Map have 10% reduced Pack Size"), -10, 60, -14),
            (measure(IDLE_MODS[3]), 1, 60, 1),
        ] {
            assert_eq!(loosen(m, value, percent), limit, "{m:?} {value} {percent}");
        }
    }

    #[test]
    fn unique_and_unidentified_tablets_are_searched_separately() {
        let settings = Settings::default();
        let with = |rarity: Rarity, unidentified: bool| {
            let q = QuerySpec::new(&Item { rarity, unidentified, ..tablet(10, &[]) }, 100, 0, &settings).to_json(&settings, false);
            let filters = &q["query"]["filters"];
            let text = |value: &Value| value["option"].as_str().unwrap_or("").to_string();
            (text(&filters["type_filters"]["filters"]["rarity"]), text(&filters["misc_filters"]["filters"]["identified"]))
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(with(Rarity::Normal, false), pair("normal", ""));
        assert_eq!(with(Rarity::Magic, false), pair("nonunique", "true"));
        assert_eq!(with(Rarity::Rare, true), pair("rare", "false"));
        assert_eq!(with(Rarity::Unique, true), pair("unique", "false"));

        let mut besieged = Item { rarity: Rarity::Unique, ..tablet(5, &[]) };
        let Kind::Tablet(kind) = &mut besieged.kind else { unreachable!() };
        kind.unique = table::unique("Wraeclast Besieged");
        let q = QuerySpec::new(&besieged, 100, 0, &settings).to_json(&settings, false);
        assert_eq!((&q["query"]["name"], &q["query"]["type"]), (&json!("Wraeclast Besieged"), &json!("Breach Tablet")));
    }

    #[test]
    fn a_wider_search_for_tablets_covers_a_narrower_one() {
        let settings = Settings::default();
        let spec = |uses: i32, mods: &[&str], missing: usize| QuerySpec::new(&tablet(uses, mods), 90, missing, &settings);
        let (all, some, keys) = (spec(10, &MODS, 0), spec(10, &MODS, 1), spec(10, &MODS, 2));
        assert!(some.covers(&all) && !all.covers(&some));
        assert!(keys.covers(&some) && keys.covers(&all) && !some.covers(&keys) && !all.covers(&keys));
        // The same modifiers in another order, or fewer of them.
        assert!(spec(10, &[MODS[2], MODS[3]], 0).covers(&all) && !spec(10, &[MODS[2], MODS[3]], 0).covers(&some));
        assert!(spec(10, &[MODS[3], MODS[2]], 1).covers(&some));
        assert!(!spec(10, &[MODS[2], "15% increased Rarity of Items found in Map"], 0).covers(&all));
        assert!(!spec(10, &MODS, 0).covers(&spec(5, &MODS, 0)) && spec(5, &MODS, 0).covers(&all));
    }
}
