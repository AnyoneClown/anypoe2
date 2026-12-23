//! Items, listings and prices for the tests.

use crate::item::{table, Item, Kind, Limits, Measure, ModLine, Rarity, Tablet, Values, Waystone};
use crate::pricing::{estimate, Conditions, PriceResult, QuerySpec};
use crate::settings::Settings;
use crate::trade::{Listing, Rates};
use std::sync::Arc;
use std::time::Instant;

/// What matters on a Breach Tablet: two that are the key together, and two extras.
pub const MODS: [&str; 4] = [
    "50% increased Quantity of Hiveblood found in Map",
    "40% increased Quantity of Wombgifts found in Map",
    "20% increased Effectiveness of Rare Breach Monsters in Map",
    "10% increased Rarity of Items found in Map",
];

/// Nobody pays for these on a Breach Tablet. They are written in every way a modifier can be.
pub const IDLE_MODS: [&str; 4] = [
    "7% increased Pack Size in Map",
    "Map contains 2 additional Shrines",
    "Rerolling Favours at Ritual Altars in Map costs 25% reduced Tribute",
    "Runic Monsters in your Maps are Duplicated",
];

/// The player wants all tablets compared by these modifiers.
pub fn wanting(mods: &[&str]) -> Settings {
    let ids = mods.iter().map(|text| table::stats()[table::read(text).unwrap().0].ids[0]);
    Settings { wanted_mods: ids.collect(), ..Settings::default() }
}

pub fn rates() -> Rates {
    Rates::fixed(&[("divine", 300.0), ("chaos", 11.0)])
}

pub fn listing(seller: &str, amount: f64, currency: &str) -> Listing {
    Listing { seller: seller.into(), amount, currency: currency.into(), indexed: None, instant: true, corrupted: false, values: Vec::new() }
}

/// The answer to a search for this item a moment ago: one listing at this price, or none at all.
pub fn priced(item: &Item, ex: Option<f64>, settings: &Settings) -> (PriceResult, Conditions) {
    let listings: Vec<_> = ex.map(|ex| Arc::new(listing("Seller", ex, "exalted"))).into_iter().collect();
    let result = PriceResult {
        spec: QuerySpec::new(item, 100, 0, settings),
        own: Limits::new(),
        url: String::new(),
        total: Some(listings.len() as u64),
        estimate: estimate(&listings, &[], &Rates::default(), settings, 0),
        stage: 0,
        listings,
        found_at: Instant::now(),
    };
    (result, Conditions::new(item, None, settings))
}

pub fn properties(values: Values) -> Limits {
    values.into_iter().enumerate().map(|(i, value)| (Measure::Property(i), value)).collect()
}

/// The limits of a search for waystones; 0 is no limit.
pub fn mins(spec: &QuerySpec) -> Values {
    std::array::from_fn(|i| spec.limit(Measure::Property(i)).unwrap_or(0))
}

pub fn item(kind: Kind) -> Item {
    Item {
        identity: String::new(),
        name: "X".into(),
        rarity: Rarity::Rare,
        corrupted: false,
        unidentified: false,
        mods: Some(6),
        mod_lines: Vec::new(),
        note: None,
        kind,
    }
}

pub fn stone(values: Values) -> Item {
    item(Kind::Waystone(Waystone { tier: 15, revives: None, values }))
}

/// A rare Breach Tablet with these modifiers.
pub fn tablet(uses: i32, mods: &[&str]) -> Item {
    let base = table::type_named("Breach Tablet").unwrap();
    let line = |text: &&str| ModLine { text: text.to_string(), template: String::new(), stat: table::read(text) };
    let kind = Kind::Tablet(Tablet { base, title: base.name(), unique: None, uses: Some(uses) });
    Item { mod_lines: mods.iter().map(line).collect(), ..item(kind) }
}
