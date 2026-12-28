//! What is searched for, and which search is wider than another.

use super::super::choice::Picked;
use super::super::testing::{listing, mins, stone, tablet, wanting, IDLE_MODS, MODS};
use super::*;
use item::{table, Kind, PROP_COUNT};
use settings::PriceTarget;

#[test]
fn query_uses_only_notable_and_enabled_properties() {
    let settings = Settings::default();
    // Item Rarity 12 is too small, and Drop Chance is off by default.
    let spec = QuerySpec::new(&stone([12, 29, 19, 26, 100]), 90, 0, &settings);
    assert_eq!(mins(&spec), [0, 26, 16, 22, 0]);
    assert_eq!(mins(&QuerySpec::new(&stone([12, 29, 19, 26, 100]), 100, 0, &settings)), [0, 29, 19, 26, 0]);
    let q = spec.to_json(&settings, Shown::default());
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
    let q = QuerySpec::new(&w, 90, 0, &settings).to_json(&settings, Shown { one_per_seller: true, up_to: Some(7) });
    let filters = &q["query"]["filters"];
    assert_eq!(q["query"]["stats"][0]["filters"][0]["value"]["min"], 8);
    assert_eq!(filters["misc_filters"]["filters"], json!({"identified": {"option": "false"}, "corrupted": {"option": "true"}}));
    assert_eq!(
        filters["trade_filters"]["filters"],
        json!({"collapse": {"option": "true"}, "price": {"max": 7}, "indexed": {"option": "3days"}})
    );
    let off = Settings { match_eight_mods: false, ..Default::default() };
    assert_eq!(QuerySpec::new(&w, 90, 0, &off).to_json(&off, Shown::default())["query"]["stats"][0]["filters"], json!([]));
}

/// Its rarity is all that is known about it.
#[test]
fn unidentified_waystones_are_compared_with_those_of_their_rarity() {
    let rarity = |rarity: Rarity, unidentified: bool| {
        let item = Item { rarity, unidentified, ..stone([0; PROP_COUNT]) };
        QuerySpec::steps(&item, &Settings::default()).remove(0).target.rarity
    };
    assert_eq!([Rarity::Normal, Rarity::Magic, Rarity::Rare].map(|r| rarity(r, true)), ["normal", "magic", "rare"]);
    assert_eq!([Rarity::Normal, Rarity::Magic, Rarity::Rare].map(|r| rarity(r, false)), ["normal", "nonunique", "nonunique"]);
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
    let q = QuerySpec::new(&item, 90, 0, &settings).to_json(&settings, Shown::default());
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
        let q = QuerySpec::new(&Item { rarity, unidentified, ..tablet(10, &[]) }, 100, 0, &settings).to_json(&settings, Shown::default());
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
    let q = QuerySpec::new(&besieged, 100, 0, &settings).to_json(&settings, Shown::default());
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

#[test]
fn whatever_changes_the_search_changes_the_conditions() {
    let (item, usual) = (stone([42, 20, 0, 0, 0]), Settings::default());
    let changed = |change: fn(&mut Settings)| {
        let mut settings = usual.clone();
        change(&mut settings);
        Conditions::new(&item, None, &settings) != Conditions::new(&item, None, &usual)
    };
    assert!(changed(|s| s.sample = 9) && changed(|s| s.similarity = 70) && changed(|s| s.widen_search = false));
    assert!(changed(|s| s.listing_status = ListingStatus::Any) && changed(|s| s.listed_within = ListedWithin::Hour1));
    // These only shape the price that is worked out.
    assert!(!changed(|s| s.undercut = 5) && !changed(|s| s.skip_bait = false) && !changed(|s| s.price_target = PriceTarget::Quick));
}

/// Items as the game copies them, and what Exiled Exchange 2 asks trade about each, by their names.
const ITEMS: &str = include_str!("../../../item/tests/gear_items.txt");
const QUERIES: &str = include_str!("../../tests/gear_queries.txt");
/// The same for unique items.
const UNIQUES: &str = include_str!("../../../item/tests/unique_items.txt");
const UNIQUE_QUERIES: &str = include_str!("../../tests/unique_queries.txt");

fn parts(file: &'static str) -> Vec<(&'static str, &'static str)> {
    let parts = file.split("=== ").skip(1).map(|part| part.split_once('\n').unwrap());
    parts.map(|(name, text)| (name.trim(), text)).collect()
}

fn item_of(file: &'static str, name: &str) -> Item {
    let text = parts(file).into_iter().find(|(known, _)| *known == name).unwrap_or_else(|| panic!("{name}")).1;
    item::parse(text).unwrap()
}

fn gear_item(name: &str) -> Item {
    item_of(ITEMS, name)
}

/// What is asked for when the player clicks Search at once.
fn at_once(item: &Item, check: usize, settings: &Settings) -> Value {
    let gear = item.gear().unwrap();
    let choice = Choice { check, ..Choice::usual(gear, settings) };
    QuerySpec::with_limits(item, choice.limits(gear), settings).to_json(settings, Shown { one_per_seller: true, up_to: None })
}

/// A modifier that is asked for: its numbers on trade, any of which will do, the limits and whether it is switched off.
type Filter = (Vec<String>, String, bool);

/// Every one of them, and the other groups as they are.
fn asked(query: &Value) -> (Vec<Filter>, Vec<String>) {
    let (mut all, mut others) = (Vec::new(), Vec::new());
    let id = |filter: &Value| filter["id"].as_str().unwrap().to_string();
    let limits = |filter: &Value| if filter["value"].is_null() { "{}".into() } else { filter["value"].to_string() };
    for group in query["query"]["stats"].as_array().unwrap() {
        let filters = group["filters"].as_array().unwrap();
        if group["type"] == "and" {
            all.extend(filters.iter().map(|filter| (vec![id(filter)], limits(filter), filter["disabled"] == true)));
        } else if group["type"] == "count" && group["value"]["max"].is_null() {
            all.push((filters.iter().map(id).collect(), limits(&filters[0]), group["disabled"] == true));
        } else {
            let ids: Vec<String> = filters.iter().map(|filter| format!("{} {}", id(filter), limits(filter))).collect();
            others.push(format!("{} {} {}", group["type"], group["disabled"] == true, ids.join(", ")));
        }
    }
    (all, others)
}

/// The filters of the numbers and of everything else, one in a line.
fn filters(query: &Value) -> Vec<String> {
    let groups = query["query"]["filters"].as_object().unwrap();
    let of_group = |(group, all): (&String, &Value)| -> Vec<String> {
        all["filters"].as_object().unwrap().iter().map(|(name, value)| format!("{group}.{name} {value}")).collect()
    };
    let mut all: Vec<String> = groups.iter().flat_map(of_group).collect();
    let query = &query["query"];
    all.extend([format!("type {} {}", query["name"], query["type"]), format!("status {}", query["status"]["option"])]);
    all.sort();
    all
}

fn compare(items: &'static str, queries: &'static str) {
    let settings = Settings::default();
    let mut wrong = Vec::new();
    for (title, expected) in parts(queries) {
        let (name, preset) = title.split_once(", ").unwrap();
        let item = item_of(items, name);
        let check = item.gear().unwrap().checks.iter().position(|check| format!("{:?}", check.preset) == preset).unwrap();
        let (own, expected): (Value, Value) = (at_once(&item, check, &settings), serde_json::from_str(expected.trim()).unwrap());
        if filters(&own) != filters(&expected) {
            wrong.push(format!("{title}\n   {:?}\n   {:?}", filters(&own), filters(&expected)));
        }
        let ((own, own_groups), (expected, expected_groups)) = (asked(&own), asked(&expected));
        if own_groups != expected_groups {
            wrong.push(format!("{title}\n   {own_groups:?}\n   {expected_groups:?}"));
        }
        // Where trade has two numbers for the same words, this asks for either.
        let is_same = |(ids, limits, off): &(Vec<String>, String, bool), other: &(Vec<String>, String, bool)| {
            ids.contains(&other.0[0]) && *limits == other.1 && *off == other.2
        };
        for other in expected.iter().filter(|other| !own.iter().any(|one| is_same(one, other))) {
            wrong.push(format!("{title}: {other:?} is missing in {own:?}"));
        }
        if own.len() != expected.len() {
            wrong.push(format!("{title}: {} instead of {}", own.len(), expected.len()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn trade_is_asked_like_by_exiled_exchange() {
    compare(ITEMS, QUERIES);
}

#[test]
fn a_unique_item_is_asked_for_by_its_name() {
    compare(UNIQUES, UNIQUE_QUERIES);
}

/// What has no name yet is only like others that have none either, unless the player wants it otherwise.
#[test]
fn an_unidentified_unique_item_is_compared_with_others_like_it() {
    let item = item_of(UNIQUES, "Unidentified");
    let identified = |query: &Value| query["query"]["filters"]["misc_filters"]["filters"]["identified"].clone();
    assert_eq!(identified(&asked_with(&item, |_| {})), json!({"option": "false"}));
    let any = asked_with(&item, |choice| choice.picks_mut().chips.iter_mut().for_each(|chip| chip.is_on = false));
    assert_eq!((identified(&any), &any["query"]["type"]), (Value::Null, &json!("Wrapped Sandals")));
}

/// Neither the class nor its habits are asked for, and what was wanted on a rare item of the class changes nothing here.
#[test]
fn nothing_is_taken_over_from_rare_items_to_unique_ones() {
    let (ring, own) = (gear_item("Ring"), item_of(UNIQUES, "Ring"));
    let mut settings = Settings::default();
    let before = (at_once(&ring, 0, &settings), at_once(&own, 0, &settings));
    let mana = Choice::usual(own.gear().unwrap(), &settings).limits(own.gear().unwrap());
    settings.remember_choice(&own, &mana);
    assert!(settings.choices.is_empty(), "{:?}", settings.choices);
    settings.remember_choice(&ring, &[]);
    assert!(!settings.choices.is_empty());
    assert!(at_once(&ring, 0, &settings) != before.0 && at_once(&own, 0, &settings) == before.1);
}

/// The query for this item with these changes to what is usual.
fn asked_with(item: &Item, change: impl FnOnce(&mut Choice)) -> Value {
    let (gear, settings) = (item.gear().unwrap(), Settings::default());
    let mut choice = Choice::usual(gear, &settings);
    change(&mut choice);
    QuerySpec::with_limits(item, choice.limits(gear), &settings).to_json(&settings, Shown::default())
}

#[test]
fn one_element_is_searched_for_without_the_others() {
    let item = gear_item("RareItem");
    let row = item.gear().unwrap().check().rows.iter().position(|row| row.text.starts_with("Elemental DPS")).unwrap();
    let query = asked_with(&item, |choice| {
        let rows = &item.gear().unwrap().check().rows;
        choice.picks_mut().rows[row] = Picked { is_on: true, ..Picked::usual(&rows[row], 1, 10) };
    });
    assert_eq!(query["query"]["filters"]["equipment_filters"]["filters"]["edps"], json!({"min": 34}));
    let group = query["query"]["stats"].as_array().unwrap().iter().find(|group| group["type"] == "not").unwrap();
    let ids: Vec<&str> = group["filters"].as_array().unwrap().iter().map(|filter| filter["id"].as_str().unwrap()).collect();
    assert_eq!((ids.len(), ids[0], ids[6]), (12, "explicit.stat_1037193709", "explicit.stat_3336890334"));
}

#[test]
fn the_label_of_the_corruption_can_be_turned_over() {
    let misc =
        |name: &str, change: fn(&mut Choice)| asked_with(&gear_item(name), change)["query"]["filters"]["misc_filters"]["filters"].clone();
    let turn = |choice: &mut Choice| choice.other_corruption = true;
    let no = json!({"option": "false"});
    // A corrupted one may be anything, as long as it was not done twice.
    assert_eq!(misc("Boots", turn), json!({"twice_corrupted": no, "mirrored": no}));
    assert_eq!(misc("CorruptedBoots", |_| {}), json!({"twice_corrupted": no, "mirrored": no}));
    assert_eq!(misc("CorruptedBoots", turn), json!({"corrupted": no, "mirrored": no, "sanctified": no}));
    let jewel = misc("MagicJewel", turn);
    assert_eq!((&jewel["corrupted"], &jewel["sanctified"]), (&json!({"option": "true"}), &no));
}

#[test]
fn both_ends_and_none_of_them_can_be_asked_for() {
    let item = gear_item("Ring");
    let rows = &item.gear().unwrap().check().rows;
    let at = |part: &str| rows.iter().position(|row| row.text.contains(part)).unwrap();
    let query = asked_with(&item, |choice| {
        let rows = &mut choice.picks_mut().rows;
        rows.iter_mut().for_each(|row| row.is_on = false);
        rows[at("Strength")] = Picked { is_on: true, way: 0, least: Some(2_000), most: Some(4_050) };
        rows[at("Life")] = Picked { is_on: true, way: 0, least: None, most: None };
        rows[at("Chaos")] = Picked { is_on: true, way: 0, least: None, most: Some(1_000) };
    });
    let (all, _) = asked(&query);
    let on: Vec<(&str, &str)> = all.iter().filter(|(.., off)| !off).map(|(ids, limits, _)| (ids[0].as_str(), limits.as_str())).collect();
    let expected = [
        ("pseudo.pseudo_total_chaos_resistance", r#"{"max":10}"#),
        ("pseudo.pseudo_total_strength", r#"{"max":40.5,"min":20}"#),
        ("pseudo.pseudo_total_life", "{}"),
    ];
    assert_eq!(on, expected);
}

#[test]
fn the_terms_of_one_search_come_before_the_settings() {
    let item = gear_item("Ring");
    let settings = Settings { listed_within: ListedWithin::Week1, ..Settings::default() };
    let gear = item.gear().unwrap();
    let query = |terms: Terms| {
        let choice = Choice { terms, ..Choice::usual(gear, &settings) };
        let query = QuerySpec::with_limits(&item, choice.limits(gear), &settings).to_json(&settings, Shown::default());
        (query["query"]["status"]["option"].clone(), query["query"]["filters"]["trade_filters"].clone())
    };
    assert_eq!(query(Terms::default()), (json!("securable"), json!({"filters": {"indexed": {"option": "1week"}}})));
    let terms = Terms { status: Some("online"), listed: Some("any"), currency: Some("divine") };
    assert_eq!(query(terms), (json!("online"), json!({"filters": {"price": {"option": "divine"}}})));
}

/// Version 0.13 asked for the modifiers one by one, and the list may still have such a search.
#[test]
fn an_older_search_still_asks_for_the_same() {
    let item = gear_item("Ring");
    let limits: Limits = [("explicit.stat_3372524247", 2_700), ("pseudo.pseudo_total_life", 13_000)]
        .into_iter()
        .map(|(key, limit)| (Measure::from_key(key).unwrap(), limit))
        .collect();
    let settings = Settings::default();
    let (all, _) = asked(&QuerySpec::with_limits(&item, limits, &settings).to_json(&settings, Shown::default()));
    let on: Vec<(&str, &str)> = all.iter().filter(|(.., off)| !off).map(|(ids, limits, _)| (ids[0].as_str(), limits.as_str())).collect();
    assert_eq!(on, [("pseudo.pseudo_total_life", r#"{"min":130}"#), ("explicit.stat_3372524247", r#"{"min":27}"#)]);
}

#[test]
fn a_chosen_search_is_answered_only_by_the_same_one() {
    let (item, settings) = (gear_item("Ring"), Settings::default());
    let spec = |limits: Limits| QuerySpec::with_limits(&item, limits, &settings);
    let own = item.measures();
    let (one, two) = (spec(vec![own[0]]), spec(vec![own[0], own[1]]));
    assert!(one.covers(&one) && !one.covers(&two) && !two.covers(&one));
    assert!(one.is_chosen() && spec(Limits::new()).is_chosen(), "also without anything in particular");
    assert!(one.matches(&listing("Ann", 1.0, "exalted")), "trade has found it, so it has what was asked for");
}

/// The player has chosen every condition themselves, and sees twenty sellers whatever the settings say about the price.
#[test]
fn only_the_settings_that_a_chosen_search_follows_change_its_conditions() {
    let usual = Settings::default();
    let names =
        parts(ITEMS).into_iter().map(|(name, _)| gear_item(name)).chain(parts(UNIQUES).into_iter().map(|(name, _)| item_of(UNIQUES, name)));
    for item in names {
        let gear = item.gear().unwrap();
        // Whether another setting makes a price found with these terms old.
        let changed = |terms: Terms, change: fn(&mut Settings)| {
            let chosen = Choice { terms, ..Choice::usual(gear, &usual) }.limits(gear);
            let mut settings = usual.clone();
            change(&mut settings);
            Conditions::new(&item, Some(&chosen), &settings) != Conditions::new(&item, Some(&chosen), &usual)
        };
        let (none, status) = (Terms::default(), |s: &mut Settings| s.listing_status = ListingStatus::Any);
        let listed = |s: &mut Settings| s.listed_within = ListedWithin::Hour1;
        assert!(!changed(none, |s| s.sample = 9), "{}", item.name);
        assert!(!changed(none, |s| s.similarity = 70) && !changed(none, |s| s.widen_search = false), "{}", item.name);
        assert!(!changed(none, |s| (s.match_corrupted, s.match_eight_mods) = (!s.match_corrupted, !s.match_eight_mods)), "{}", item.name);
        assert!(changed(none, status) && changed(none, listed), "{}", item.name);
        // What was chosen for this search alone comes before the settings.
        let own = Terms { status: Some("securable"), listed: Some("any"), currency: None };
        assert!(!changed(own, status) && !changed(own, listed), "{}", item.name);
        assert!(changed(Terms { listed: None, ..own }, listed) && changed(Terms { status: None, ..own }, status), "{}", item.name);
    }
}
