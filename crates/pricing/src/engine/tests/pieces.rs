//! What is sold only on the trade site and found by its name alone.

use super::*;

const REFLECTION: &str = "Item Class: Map Fragments\nRarity: Normal\nRaven's Reflection\n--------\nStack Size: 3/10\n";

/// Nobody sells such things right away: trade has them only from sellers who have to be there. It remembers how it was
/// asked.
#[derive(Default)]
struct InPerson(Vec<serde_json::Value>);

impl trade::Market for InPerson {
    fn leagues(&mut self) -> trade::Call<Vec<String>> {
        Box::new(|| Ok(Vec::new()))
    }
    fn search(&mut self, _: &str, query: &serde_json::Value) -> Result<trade::Call<SearchResult>, Instant> {
        self.0.push(query["query"].clone());
        let count = if query["query"]["status"]["option"] == "securable" { 0 } else { 6 };
        let ids = (0..count).map(|n: usize| n.to_string()).collect();
        Ok(Box::new(move || Ok(SearchResult { id: "id".into(), ids, total: count as u64 })))
    }
    fn fetch(&mut self, _: &str, ids: &[String]) -> Result<trade::Call<Vec<Listing>>, Instant> {
        let listings = ids.iter().map(|id| Listing { instant: false, ..listing(&format!("s{id}"), 10.0, "chaos") }).collect();
        Ok(Box::new(|| Ok(listings)))
    }
    fn rates(&mut self, _: &str) -> trade::Call<Rates> {
        Box::new(|| Ok(rates()))
    }
}

fn found(text: &str, settings: &Settings) -> (PriceResult, Vec<serde_json::Value>) {
    let mut market = InPerson::default();
    let item = item::parse(text).unwrap();
    let result = price_now(&mut Engine::default(), &mut market, &item, None, settings, &rates()).unwrap();
    (result, market.0)
}

#[test]
fn what_nobody_sells_right_away_is_found_too() {
    let (result, asked) = found(REFLECTION, &Settings::default());
    let status = |query: &serde_json::Value| query["status"]["option"].as_str().unwrap().to_string();
    assert_eq!(asked.iter().map(status).collect::<Vec<_>>(), ["securable", "available"]);
    assert_eq!((result.estimate.comparables.len(), result.estimate.from_weaker), (6, false));
    // Its name is all that is asked for, wherever trade counts it to.
    assert_eq!(
        (&asked[0]["type"], &asked[0]["filters"]["type_filters"]["filters"]),
        (&"Raven's Reflection".into(), &serde_json::json!({"rarity": {"option": "nonunique"}}))
    );
    assert!(result.url.contains("available"), "{}", result.url);
    // Whoever has chosen other sellers gets those, with one search.
    let online = Settings { listing_status: settings::ListingStatus::Online, ..Settings::default() };
    assert_eq!(found(REFLECTION, &online).1.iter().map(status).collect::<Vec<_>>(), ["online"]);
}

/// The sellers ask for one, however many they have, and so does the note of the player.
#[test]
fn a_stack_is_worth_as_many_times_what_one_is() {
    let settings = Settings::default();
    let (mut result, _) = found(REFLECTION, &settings);
    let texts = |result: &PriceResult| {
        let one = result.one(&rates(), &settings).unwrap();
        (result.estimate.price.as_ref().unwrap().text(), one.text(), one.note())
    };
    let all = ("30".to_string(), "10".to_string(), "~b/o 10 chaos".to_string());
    assert_eq!((texts(&result), result.count), (all.clone(), 3));
    result.estimate_again(&rates(), &settings);
    assert_eq!(texts(&result), all, "it is not multiplied twice");
    let single = REFLECTION.replace("3/10", "1/10");
    assert_eq!(found(&single, &settings).0.estimate.price.unwrap().text(), "10");
}

#[test]
fn a_trial_is_searched_for_by_the_level_that_gives_as_much() {
    let barya = "Item Class: Trial Coins\nRarity: Normal\nDjinn Barya\n--------\nArea Level: 79\nNumber of Trials: 4\n";
    let (_, asked) = found(barya, &Settings::default());
    assert_eq!(asked[0]["filters"]["misc_filters"]["filters"]["area_level"], serde_json::json!({"min": 75}));
}

/// Whoever wants fewer points does not want to see fewer sellers.
#[test]
fn limits_chosen_by_hand_do_not_hide_those_who_sell_in_person() {
    let barya = "Item Class: Trial Coins\nRarity: Normal\nDjinn Barya\n--------\nArea Level: 79\nNumber of Trials: 4\n";
    let item = item::parse(barya).unwrap();
    let asked = |points: Option<i32>, settings: &Settings| {
        let (limits, mut market) = (points.map(|points| (Measure::Points, points)), InPerson::default());
        let limits: Limits = limits.into_iter().collect();
        let result = price_now(&mut Engine::default(), &mut market, &item, Some(&limits), settings, &rates()).unwrap();
        let of = |query: &serde_json::Value| {
            let level = query["filters"]["misc_filters"]["filters"]["area_level"]["min"].as_i64();
            (query["status"]["option"].as_str().unwrap().to_string(), level)
        };
        (market.0.iter().map(of).collect::<Vec<_>>(), result.spec.limits)
    };
    let usual = Settings::default();
    let both = |level: Option<i64>| vec![("securable".to_string(), level), ("available".to_string(), level)];
    assert_eq!(asked(Some(3), &usual), (both(Some(60)), vec![(Measure::Points, 3)]));
    assert_eq!(asked(None, &usual), (both(None), Vec::new()));
    let online = Settings { listing_status: settings::ListingStatus::Online, ..usual };
    assert_eq!(asked(Some(3), &online).0, [("online".to_string(), Some(60))]);
}
