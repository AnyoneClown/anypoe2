//! What is worked out for one item: from its text to its price.

use super::data::{proxies, rates, stone, tablet, Fair};
use super::gauge::measure;
use pricing::{price_now, Conditions, Engine};
use serde_json::{json, Value};
use settings::Settings;
use trade::{parse_listings, Rates};

pub fn run() {
    let settings = Settings { league: "Standard".into(), ..Settings::default() };
    let (one_stone, one_tablet) = (stone(1), tablet(2));
    measure("reading a waystone", || item::parse(&one_stone));
    measure("reading a tablet", || item::parse(&one_tablet));
    let json = include_str!("../../crates/trade/tests/tablet_listings.json");
    let json: Value = serde_json::from_str(json).unwrap();
    measure("listings of 8 tablets from their JSON", || parse_listings(&json));

    // The hourly history of the exchange: many leagues and many things that are not currencies.
    let markets: Vec<Value> = (0..9000)
        .map(|i| {
            let (a, b) = (format!("Metadata/Items/Currency/Currency{}", i % 700), "Metadata/Items/Currency/CurrencyAddModToRare");
            json!({"league": format!("League {}", i % 5), "market_id": format!("{a}|{b}"), "market_pair": [a, b], "volume_traded": {a.clone(): i, b: 7},
                "lowest_stock": {a.clone(): 1, b: 2}, "highest_stock": {a.clone(): 1, b: 2}, "lowest_ratio": {a.clone(): 1, b: 2}})
        })
        .collect();
    let feed = json!({"next_change_id": 1, "markets": markets}).to_string();
    measure(&format!("an hour of the exchange, {:.1} MB", feed.len() as f64 / 1e6), || Rates::parse(&feed, "League 1").unwrap());

    let (mut engine, rates) = (Engine::default(), rates());
    let item = item::parse(&one_stone).unwrap();
    price_now(&mut engine, &mut Fair, &item, None, &settings, &rates).unwrap();
    measure("a price from listings that are known already", || engine.price(&item, None, &settings, Some(&rates)).unwrap());

    // Done again for every item when the settings change, and for every request.
    for (name, text) in [("a waystone", one_stone), ("a tablet", one_tablet)] {
        let item = item::parse(&text).unwrap();
        measure(&format!("the conditions of {name}"), || Conditions::new(&item, None, &settings));
    }
    measure("a copy of the settings", || settings.clone());
    let list = proxies().join("\n");
    measure("reading a list of 100 proxies", || net::read_sources(&list));
}
