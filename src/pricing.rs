//! Перетворює waystone на пошук, а знайдені лоти — на рекомендовану ціну.

use crate::parser::{Rarity, Values, Waystone, PROPS, PROP_COUNT};
use crate::settings::Settings;
use crate::trade::{Listing, Rates, SearchResult, TradeClient, TradeError, Waiter};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Стільки різних продавців вважаємо достатньою вибіркою.
pub const ENOUGH: usize = 5;
/// Скільки від значень каменя вимагати на кожному кроці. Кожен крок — ще один пошук.
const STAGES: [f64; 3] = [0.9, 0.75, 0.6];
const CACHE_TIME: Duration = Duration::from_secs(600);
const HOUR: Duration = Duration::from_secs(3600);

/// Умови пошуку: «такий самий tier, а помітні властивості не гірші».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuerySpec {
    pub tier: i32,
    pub normal_only: bool,
    pub unidentified: bool,
    pub eight_mods: bool,
    /// 0 — властивість не обмежена.
    pub mins: Values,
}

impl QuerySpec {
    pub fn new(stone: &Waystone, factor: f64, settings: &Settings) -> Self {
        let mut mins = [0; PROP_COUNT];
        for (i, prop) in PROPS.iter().enumerate() {
            let value = stone.values[i];
            if settings.is_on(prop.key) && value >= prop.notable {
                mins[i] = (value as f64 * factor / prop.step as f64).floor() as i32 * prop.step;
            }
        }
        Self {
            tier: stone.tier,
            normal_only: stone.rarity == Rarity::Normal,
            unidentified: stone.unidentified,
            eight_mods: stone.mods.is_some_and(|m| m >= 8),
            mins,
        }
    }

    /// Чи кожен лот, що підходить під `other`, підходить і під цей ширший запит.
    fn covers(&self, other: &Self) -> bool {
        (self.tier, self.normal_only, self.unidentified, self.eight_mods)
            == (other.tier, other.normal_only, other.unidentified, other.eight_mods)
            && self.mins.iter().zip(&other.mins).all(|(a, b)| a <= b)
    }

    fn matches(&self, listing: &Listing) -> bool {
        self.mins.iter().zip(&listing.values).all(|(min, v)| v >= min)
    }

    fn is_unfiltered(&self) -> bool {
        self.mins.iter().all(|m| *m == 0)
    }

    pub fn to_json(&self, listing_status: &str) -> Value {
        let mut map = Map::new();
        map.insert("map_tier".into(), json!({"min": self.tier, "max": self.tier}));
        for (prop, min) in PROPS.iter().zip(self.mins).filter(|(_, min)| *min > 0) {
            map.insert(prop.trade_filter.into(), json!({"min": min}));
        }
        let stats = if self.eight_mods {
            json!([{"id": "pseudo.pseudo_number_of_affix_mods", "value": {"min": 8}}])
        } else {
            json!([])
        };
        let rarity = if self.normal_only { "normal" } else { "nonunique" };
        let mut filters = json!({
            "type_filters": {"filters": {"category": {"option": "map.waystone"}, "rarity": {"option": rarity}}},
            "map_filters": {"filters": map},
        });
        if self.unidentified {
            filters["misc_filters"] = json!({"filters": {"identified": {"option": "false"}}});
        }
        json!({
            "query": {
                "status": {"option": listing_status},
                "stats": [{"type": "and", "filters": stats}],
                "filters": filters,
            },
            "sort": {"price": "asc"},
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    None,
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug)]
pub struct Comparable {
    pub listing: Listing,
    pub ex: f64,
    /// Підозріло дешевий лот, який не врахували в ціні.
    pub outlier: bool,
}

#[derive(Clone, Debug)]
pub struct Price {
    /// Рекомендована ціна для виставлення: ціле число і валюта.
    pub amount: u32,
    pub currency: String,
    /// Те саме в exalted, для сортування.
    pub ex: f64,
    /// Найдешевший і найдорожчий із врахованих лотів, у exalted.
    pub low: f64,
    pub high: f64,
}

#[derive(Clone, Debug)]
pub struct PriceResult {
    pub spec: QuerySpec,
    pub search_id: String,
    /// Скільки всього таких лотів; `None`, якщо відповідь узято з ширшого пошуку.
    pub total: Option<u64>,
    pub comparables: Vec<Comparable>,
    pub price: Option<Price>,
    pub confidence: Confidence,
}

/// `stage` — номер кроку в `STAGES`: 0 — майже такі самі камені, далі дедалі слабші.
pub fn estimate(listings: &[Listing], rates: &Rates, own_account: &str, stage: usize) -> (Vec<Comparable>, Option<Price>, Confidence) {
    let mut comps: Vec<Comparable> = listings
        .iter()
        .filter(|l| l.amount > 0.0 && !is_own(&l.seller, own_account))
        .filter_map(|l| Some(Comparable { ex: l.amount * rates.get(&l.currency)?, listing: l.clone(), outlier: false }))
        .collect();
    comps.sort_by(|a, b| a.ex.total_cmp(&b.ex));
    let mut sellers = HashSet::new();
    comps.retain(|c| sellers.insert(c.listing.seller.clone())); // від продавця — лише найдешевший лот

    // Один-два лоти, після яких ціна стрибає більш ніж удвічі, — зазвичай помилка або приманка.
    let skip = [2, 1].into_iter().find(|&i| comps.len() >= i + 4 && comps[i].ex > comps[i - 1].ex * 2.0).unwrap_or(0);
    comps[..skip].iter_mut().for_each(|c| c.outlier = true);

    let used: Vec<&Comparable> = comps[skip..].iter().take(ENOUGH).collect();
    let (Some(first), Some(last)) = (used.first(), used.last()) else {
        return (comps, None, Confidence::None);
    };
    let (low, high) = (first.ex, last.ex);
    let middle = median(used.iter().map(|c| c.ex).collect());
    let common = used
        .iter()
        .map(|c| c.listing.currency.as_str())
        .max_by_key(|cur| used.iter().filter(|c| c.listing.currency == *cur).count())
        .unwrap_or("exalted");
    let (amount, currency) = round_price(middle, common, rates);

    let spread = high / low;
    let confidence = if used.len() < ENOUGH || stage >= 2 || spread > 4.0 {
        Confidence::Low
    } else if stage == 0 && spread <= 1.75 {
        Confidence::High
    } else {
        Confidence::Medium
    };
    let price = Price { amount, ex: amount as f64 * rates.get(&currency).unwrap_or(1.0), currency, low, high };
    (comps, Some(price), confidence)
}

/// Ціна в грі — ціле число, тож беремо валюту, в якій округлення не спотворить суму.
fn round_price(ex: f64, preferred: &str, rates: &Rates) -> (u32, String) {
    for currency in [preferred, "divine", "chaos"] {
        let Some(rate) = rates.get(currency) else { continue };
        let units = ex / rate;
        let rounded = units.round();
        if rounded >= 1.0 && (rounded - units).abs() / units <= 0.1 {
            return (rounded as u32, currency.to_string());
        }
    }
    (ex.round().max(1.0) as u32, "exalted".to_string())
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 { values[mid] } else { (values[mid - 1] + values[mid]) / 2.0 }
}

/// `own` може бути як `Name#1234`, так і просто `Name`.
fn is_own(seller: &str, own: &str) -> bool {
    let own = own.trim().to_lowercase();
    let seller = seller.to_lowercase();
    !own.is_empty() && (seller == own || seller.split('#').next() == Some(own.as_str()))
}

struct Cached {
    spec: QuerySpec,
    search: SearchResult,
    listings: Vec<Listing>,
    fetched: usize,
    at: Instant,
}

#[derive(Default)]
pub struct Engine {
    pub client: TradeClient,
    cache: Vec<Cached>,
    /// Ліга і тип лотів, для яких зібрано кеш.
    context: (String, String),
    rates: Option<(String, Instant, Rates)>,
}

impl Engine {
    pub fn rates(&mut self, league: &str) -> Result<Rates, TradeError> {
        if let Some((l, at, rates)) = &self.rates {
            if l == league && at.elapsed() < HOUR {
                return Ok(rates.clone());
            }
        }
        let rates = self.client.rates(league)?;
        self.rates = Some((league.to_string(), Instant::now(), rates.clone()));
        Ok(rates)
    }

    pub fn price(&mut self, stone: &Waystone, settings: &Settings, waiter: &dyn Waiter) -> Result<PriceResult, TradeError> {
        let rates = self.rates(&settings.league)?;
        let context = (settings.league.clone(), settings.listing_status.clone());
        if self.context != context {
            self.cache.clear();
            self.context = context;
        }
        self.cache.retain(|c| c.at.elapsed() < CACHE_TIME);

        let mut best: Option<PriceResult> = None;
        let mut previous: Option<QuerySpec> = None;
        for (stage, factor) in STAGES.into_iter().enumerate() {
            let spec = QuerySpec::new(stone, factor, settings);
            if previous.as_ref() == Some(&spec) {
                continue;
            }
            let result = self.run(&spec, stage, settings, &rates, waiter)?;
            if best.as_ref().is_none_or(|b| result.comparables.len() > b.comparables.len()) {
                best = Some(result);
            }
            if spec.is_unfiltered() || best.as_ref().is_some_and(|b| b.comparables.len() >= ENOUGH) {
                break;
            }
            previous = Some(spec);
        }
        Ok(best.expect("STAGES не порожній"))
    }

    fn run(&mut self, spec: &QuerySpec, stage: usize, settings: &Settings, rates: &Rates, waiter: &dyn Waiter) -> Result<PriceResult, TradeError> {
        let finish = |listings: &[Listing], search: &SearchResult, total: Option<u64>| {
            let (comparables, price, confidence) = estimate(listings, rates, &settings.account, stage);
            PriceResult { spec: spec.clone(), search_id: search.id.clone(), total, comparables, price, confidence }
        };

        let index = match self.cache.iter().position(|c| c.spec == *spec) {
            Some(i) => i,
            None => {
                // Лоти йдуть від найдешевшого, тож якщо серед уже завантажених із ширшого
                // пошуку досить підхожих, це і є найдешевші підхожі. Новий пошук не потрібен.
                for c in self.cache.iter().filter(|c| c.spec.covers(spec)) {
                    let suitable: Vec<Listing> = c.listings.iter().filter(|l| spec.matches(l)).cloned().collect();
                    let result = finish(&suitable, &c.search, None);
                    if result.comparables.len() >= ENOUGH {
                        return Ok(result);
                    }
                }
                let search = self.client.search(&settings.league, &spec.to_json(&settings.listing_status), waiter)?;
                self.cache.push(Cached { spec: spec.clone(), search, listings: Vec::new(), fetched: 0, at: Instant::now() });
                self.cache.len() - 1
            }
        };

        let cached = &mut self.cache[index];
        loop {
            let result = finish(&cached.listings, &cached.search, Some(cached.search.total));
            let left = &cached.search.ids[cached.fetched..];
            if result.comparables.len() >= ENOUGH || left.is_empty() || cached.fetched >= 30 {
                return Ok(result);
            }
            let page = left[..left.len().min(10)].to_vec();
            cached.listings.extend(self.client.fetch(&cached.search.id, &page, waiter)?);
            cached.fetched += page.len();
        }
    }
}

pub fn short_currency(currency: &str) -> &str {
    match currency {
        "exalted" => "ex",
        "divine" => "div",
        "chaos" => "chaos",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates() -> Rates {
        Rates::fixed(&[("divine", 300.0), ("chaos", 11.0)])
    }

    fn listing(seller: &str, amount: f64, currency: &str) -> Listing {
        Listing { seller: seller.into(), amount, currency: currency.into(), indexed: None, values: [0; PROP_COUNT] }
    }

    fn ex_prices(prices: &[f64]) -> Vec<Listing> {
        prices.iter().enumerate().map(|(i, p)| listing(&format!("s{i}"), *p, "exalted")).collect()
    }

    fn stone(values: Values) -> Waystone {
        Waystone {
            raw: String::new(),
            name: "X".into(),
            rarity: Rarity::Rare,
            tier: 15,
            revives: None,
            corrupted: false,
            unidentified: false,
            mods: Some(6),
            note: None,
            values,
        }
    }

    #[test]
    fn suggests_the_middle_of_five_cheapest() {
        let (_, price, confidence) = estimate(&ex_prices(&[10.0, 11.0, 12.0, 13.0, 14.0, 90.0]), &rates(), "", 0);
        let price = price.unwrap();
        assert_eq!((price.amount, price.currency.as_str()), (12, "exalted"));
        assert_eq!((price.low, price.high), (10.0, 14.0));
        assert_eq!(confidence, Confidence::High);
    }

    #[test]
    fn bait_price_is_marked_and_ignored() {
        let (comps, price, _) = estimate(&ex_prices(&[1.0, 20.0, 20.0, 22.0, 25.0, 25.0]), &rates(), "", 0);
        assert!(comps[0].outlier && !comps[1].outlier);
        assert_eq!(price.unwrap().amount, 22);
        // Дві приманки поспіль.
        let (comps, price, _) = estimate(&ex_prices(&[1.0, 1.0, 20.0, 20.0, 22.0, 25.0, 25.0]), &rates(), "", 0);
        assert_eq!(comps.iter().filter(|c| c.outlier).count(), 2);
        assert_eq!(price.unwrap().amount, 22);
    }

    #[test]
    fn gradually_rising_or_scarce_prices_are_not_bait() {
        for prices in [&[10.0, 15.0, 20.0, 25.0, 30.0][..], &[1.0, 2.0, 2.0, 3.0, 3.0], &[1.0, 20.0, 20.0]] {
            assert!(estimate(&ex_prices(prices), &rates(), "", 0).0.iter().all(|c| !c.outlier), "{prices:?}");
        }
    }

    #[test]
    fn one_seller_counts_once_and_own_listings_never() {
        let mut l = ex_prices(&[5.0, 6.0]);
        l.push(listing("s0", 5.0, "exalted"));
        l.push(listing("Me#1234", 1.0, "exalted"));
        assert_eq!(estimate(&l, &rates(), "me", 0).0.len(), 2);
        assert_eq!(estimate(&l, &rates(), "Me#1234", 0).0.len(), 2);
        assert_eq!(estimate(&l, &rates(), "", 0).0.len(), 3);
    }

    #[test]
    fn currencies_are_compared_by_value() {
        let l = vec![listing("a", 1.0, "divine"), listing("b", 30.0, "chaos"), listing("c", 200.0, "exalted"), listing("d", 5.0, "невідома")];
        let order: Vec<String> = estimate(&l, &rates(), "", 0).0.into_iter().map(|c| c.listing.seller).collect();
        assert_eq!(order, ["c", "a", "b"]);
    }

    #[test]
    fn price_is_a_whole_number_close_to_the_value() {
        assert_eq!(round_price(605.0, "divine", &rates()), (2, "divine".into()));
        assert_eq!(round_price(450.0, "divine", &rates()), (41, "chaos".into())); // 1.5 div — не ціле
        assert_eq!(round_price(3.0, "exalted", &rates()), (3, "exalted".into()));
        assert_eq!(round_price(0.4, "exalted", &rates()), (1, "exalted".into()));
    }

    #[test]
    fn few_or_scattered_listings_lower_confidence() {
        assert_eq!(estimate(&[], &rates(), "", 0).2, Confidence::None);
        assert_eq!(estimate(&ex_prices(&[10.0, 10.0]), &rates(), "", 0).2, Confidence::Low);
        assert_eq!(estimate(&ex_prices(&[10.0, 15.0, 20.0, 25.0, 30.0]), &rates(), "", 0).2, Confidence::Medium);
        assert_eq!(estimate(&ex_prices(&[10.0; 5]), &rates(), "", 2).2, Confidence::Low);
    }

    #[test]
    fn query_uses_only_notable_and_enabled_properties() {
        let settings = Settings::default();
        // Item Rarity 12 замала, Drop Chance типово вимкнено.
        let spec = QuerySpec::new(&stone([12, 29, 19, 26, 100]), 0.9, &settings);
        assert_eq!(spec.mins, [0, 26, 15, 20, 0]);
        let q = spec.to_json("securable");
        let map = &q["query"]["filters"]["map_filters"]["filters"];
        assert_eq!(map["map_tier"], json!({"min": 15, "max": 15}));
        assert_eq!(map["map_packsize"], json!({"min": 26}));
        assert_eq!(map["map_rare_monsters"], json!({"min": 15}));
        assert_eq!(map["map_magic_monsters"], json!({"min": 20}));
        assert!(map.get("map_iir").is_none() && map.get("map_bonus").is_none());
        assert_eq!(q["query"]["stats"][0]["filters"], json!([]));
    }

    #[test]
    fn eight_mods_and_unidentified_are_searched_separately() {
        let mut w = stone([0; PROP_COUNT]);
        w.mods = Some(8);
        w.unidentified = true;
        let q = QuerySpec::new(&w, 0.9, &Settings::default()).to_json("securable");
        assert_eq!(q["query"]["stats"][0]["filters"][0]["value"]["min"], 8);
        assert_eq!(q["query"]["filters"]["misc_filters"]["filters"]["identified"]["option"], "false");
    }

    #[test]
    fn wider_query_covers_narrower_one() {
        let s = Settings::default();
        let wide = QuerySpec::new(&stone([0, 20, 0, 0, 0]), 0.9, &s);
        let narrow = QuerySpec::new(&stone([40, 30, 0, 0, 0]), 0.9, &s);
        assert!(wide.covers(&narrow) && !narrow.covers(&wide));
        let mut other_tier = narrow.clone();
        other_tier.tier = 14;
        assert!(!wide.covers(&other_tier));
    }
}
