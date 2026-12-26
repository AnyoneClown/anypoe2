//! Listings and prices for the tests of every crate, and the items they are for.

pub use item::testing::*;

use crate::query::steps;
use crate::{estimate, Conditions, Found, PriceResult, QuerySpec, Stack};
use item::{table, Item, Measure, Values, PROPS, PROP_COUNT};
use serde_json::Value;
use settings::Settings;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;
use trade::{unix_now, Call, Goods, Listing, Market, Rates, SearchResult, TradeError, MOST_COUNTED};

/// The player wants all tablets compared by these modifiers.
pub fn wanting(mods: &[&str]) -> Settings {
    let ids = mods.iter().map(|text| table::stats()[table::read(text).unwrap().0].ids[0]);
    Settings { wanted_mods: ids.collect(), ..Settings::default() }
}

pub fn rates() -> Rates {
    Rates::fixed(&[("divine", 300.0), ("chaos", 11.0)])
}

pub fn listing(seller: &str, amount: f64, currency: &str) -> Listing {
    Listing {
        seller: seller.into(),
        amount,
        currency: currency.into(),
        indexed: None,
        instant: true,
        corrupted: false,
        values: Vec::new(),
        lines: Vec::new(),
    }
}

/// The answer to a search for this item a moment ago: one listing at this price, or none at all.
pub fn priced(item: &Item, ex: Option<f64>, settings: &Settings) -> (PriceResult, Conditions) {
    let listing = |ex| Listing { values: item.measures(), ..listing("Seller", ex, "exalted") };
    found(item, ex.map(listing), &Rates::default(), settings, 0)
}

/// A stack after so many others like it were exchanged for so many Exalted Orbs in the last hour.
pub fn exchanged(item: &Item, given: f64, got: f64, settings: &Settings) -> (PriceResult, Conditions) {
    let good = item.good().unwrap();
    let traded = Goods::fixed(&[(good.place, given, got)]).get(good.place).copied().unwrap_or_default();
    let result =
        PriceResult::exchanged(item, Stack { count: good.count, traded, hours: 1, ..Stack::default() }, &rates(), settings, unix_now());
    (result, Conditions::new(item, None, settings))
}

/// The answer to a search for what the player has chosen themselves.
pub fn quoted(
    item: &Item,
    chosen: &[(Measure, i32)],
    listings: impl IntoIterator<Item = Listing>,
    rates: &Rates,
    settings: &Settings,
) -> (PriceResult, Conditions) {
    let listings: Vec<_> = listings.into_iter().map(Arc::new).collect();
    let found = Found { total: Some(listings.len() as u64), listings, stage: 0, found_at: unix_now() };
    (PriceResult::restored(item, Some(chosen), found, rates, settings), Conditions::new(item, Some(chosen), settings))
}

/// The same with these listings. `stage` is the number of the search that has found them: every one after
/// the first, which is 0, lets in weaker items.
pub fn found(
    item: &Item,
    listings: impl IntoIterator<Item = Listing>,
    rates: &Rates,
    settings: &Settings,
    stage: usize,
) -> (PriceResult, Conditions) {
    let (listings, steps) = (listings.into_iter().map(Arc::new).collect::<Vec<_>>(), steps(item, None, settings));
    let own = steps[0].limits.clone();
    let result = PriceResult {
        spec: steps[stage.min(steps.len() - 1)].clone(),
        url: String::new(),
        total: Some(listings.len() as u64),
        estimate: estimate(&listings, &own, rates, settings, stage, unix_now()),
        own,
        stage,
        listings,
        stack: None,
        found_at: unix_now(),
    };
    (result, Conditions::new(item, None, settings))
}

/// The limits of a search for waystones; 0 is no limit.
pub fn mins(spec: &QuerySpec) -> Values {
    std::array::from_fn(|i| spec.limit(Measure::Property(i)).unwrap_or(0))
}

/// A market with known listings, which understands a search as trade does. It knows nothing about tiers and
/// the names of tablets.
#[derive(Default)]
pub struct World {
    pub listings: Vec<Listing>,
    /// How many requests there have been.
    pub searches: usize,
    pub fetches: usize,
    /// The next fetch is refused, as if trade had forgotten the search.
    pub forget: bool,
}

impl Market for World {
    fn leagues(&mut self) -> Call<Vec<String>> {
        Box::new(|| Ok(Vec::new()))
    }

    fn search(&mut self, _: &str, query: &Value) -> Result<Call<SearchResult>, Instant> {
        self.searches += 1;
        assert_eq!(query["sort"]["price"], "asc", "the first listings have to be the cheapest");
        let filters = &query["query"]["filters"];
        let within = |range: &Value, value: i32| {
            range["min"].as_i64().is_none_or(|min| value as i64 >= min) && range["max"].as_i64().is_none_or(|max| value as i64 <= max)
        };
        let fits_map = |l: &Listing| {
            let filter = |i: usize| &filters["map_filters"]["filters"][PROPS[i].trade_filter];
            (0..PROP_COUNT).all(|i| within(filter(i), l.value(Measure::Property(i)).unwrap_or(0)))
        };
        // What trade does with the groups of modifiers.
        let has = |l: &Listing, filter: &Value| {
            let id = filter["id"].as_str().unwrap();
            let measure = match id.strip_prefix("explicit.stat_") {
                Some(id) => Measure::Modifier(table::stats().iter().position(|s| s.ids.contains(&id.parse().unwrap())).unwrap()),
                None => Measure::Uses,
            };
            l.value(measure).is_some_and(|value| within(&filter["value"], value))
        };
        let groups = query["query"]["stats"].as_array().unwrap();
        let fits_group = |l: &Listing, group: &Value| {
            let filters = group["filters"].as_array().unwrap();
            let count = filters.iter().filter(|f| has(l, f)).count();
            count >= if group["type"] == "and" { filters.len() } else { group["value"]["min"].as_u64().unwrap() as usize }
        };
        let one_per_seller = filters["trade_filters"]["filters"]["collapse"]["option"] == "true";
        let fits = |n: &usize| fits_map(&self.listings[*n]) && groups.iter().all(|group| fits_group(&self.listings[*n], group));
        // Trade has rates of its own.
        let price = |n: usize| match &self.listings[n] {
            l if l.currency == "chaos" => l.amount * 0.97 * rates().get("chaos").unwrap_or(0.0),
            l => l.amount * rates().get(&l.currency).unwrap_or(0.0),
        };
        let most = filters["trade_filters"]["filters"]["price"]["max"].as_f64().unwrap_or(f64::MAX);
        let mut found: Vec<usize> = (0..self.listings.len()).filter(|&n| fits(&n) && price(n) <= most).collect();
        // Trade looks at no more than these, whatever they cost.
        found.truncate(MOST_COUNTED as usize);
        found.sort_by(|a, b| price(*a).total_cmp(&price(*b)));
        if one_per_seller {
            let mut sellers = HashSet::new();
            found.retain(|&n| sellers.insert(self.listings[n].seller.clone()));
        }
        let total = found.len() as u64;
        let result = SearchResult { id: "id".into(), ids: found.iter().take(100).map(usize::to_string).collect(), total };
        Ok(Box::new(|| Ok(result)))
    }

    fn fetch(&mut self, _: &str, ids: &[String]) -> Result<Call<Vec<Listing>>, Instant> {
        assert!(ids.len() <= 10);
        self.fetches += 1;
        if std::mem::take(&mut self.forget) {
            return Ok(Box::new(|| Err(TradeError::Rejected("trade answered 404".into()))));
        }
        let listings = ids.iter().map(|id| self.listings[id.parse::<usize>().unwrap()].clone()).collect();
        Ok(Box::new(|| Ok(listings)))
    }

    fn rates(&mut self, _: &str) -> Call<Rates> {
        Box::new(|| Ok(rates()))
    }
}
