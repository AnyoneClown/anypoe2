//! Turns a waystone into a search, and the listings found into a suggested price.

use crate::parser::{Rarity, Values, Waystone, PROPS, PROP_COUNT};
use crate::rates::Rates;
use crate::settings::{ListedWithin, ListingStatus, PriceCurrency, PriceTarget, Settings};
use crate::trade::{search_page_url, Listing, Market, SearchResult, TradeError};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// This many different sellers make a sufficient sample.
const ENOUGH: usize = 5;
/// This many sellers of waystones that are not worse tell more than any number of weaker ones.
const FEW: usize = 3;
/// How much weaker waystones may be with every further step, in percent. A step costs one search.
const WIDEN_STEPS: [i32; 3] = [0, 15, 30];
/// Found listings are considered current for this long.
pub const CACHE_TIME: Duration = Duration::from_secs(600);
const RATES_TIME: Duration = Duration::from_secs(3600);
/// Pauses after failed requests for the rates, in seconds. They grow, because if the format of the
/// feed ever changes, every attempt downloads several megabytes for nothing.
const RATES_PAUSES: [u64; 4] = [120, 300, 900, 3600];
const PAGE: usize = 10;
/// The most listings to download from one search.
const MAX_FETCHED: usize = 40;

/// Search conditions: "the same tier, and the notable properties are not worse".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuerySpec {
    pub tier: i32,
    pub normal_only: bool,
    pub unidentified: bool,
    pub eight_mods: bool,
    /// `None`: it does not matter.
    pub corrupted: Option<bool>,
    /// 0 means the property is not limited.
    pub mins: Values,
}

impl QuerySpec {
    /// The searches for a stone, from the strictest one on. The first finds only waystones that are
    /// not worse. With a few percent less there are often thousands of far cheaper ones, and trade
    /// shows the cheapest first, so they would set the price.
    fn steps(stone: &Waystone, settings: &Settings) -> Vec<Self> {
        let weaker = WIDEN_STEPS.iter().filter(|_| settings.widen_search).map(|step| settings.similarity - step);
        let mut steps: Vec<Self> = std::iter::once(100).chain(weaker).map(|percent| Self::new(stone, percent, settings)).collect();
        steps.dedup();
        steps
    }

    /// Every notable property must have at least `percent` of the stone's own value. Below 100% the
    /// minimums are rounded down, so that similar stones share one search.
    pub fn new(stone: &Waystone, percent: i32, settings: &Settings) -> Self {
        let mut mins = [0; PROP_COUNT];
        for (i, prop) in PROPS.iter().enumerate() {
            let value = stone.values[i];
            if settings.is_on(prop.key) && value >= settings.notable(prop) {
                let min = value * percent / 100;
                mins[i] = if percent < 100 { (min - min % prop.step).max(1) } else { min };
            }
        }
        Self::with_mins(stone, mins, settings)
    }

    /// The same search with minimums chosen by hand.
    pub fn with_mins(stone: &Waystone, mins: Values, settings: &Settings) -> Self {
        Self {
            tier: stone.tier,
            normal_only: stone.rarity == Rarity::Normal,
            unidentified: stone.unidentified,
            eight_mods: settings.match_eight_mods && stone.mods.is_some_and(|m| m >= 8),
            corrupted: settings.match_corrupted.then_some(stone.corrupted),
            mins,
        }
    }

    /// Whether every listing that fits `other` also fits this wider search.
    fn covers(&self, other: &Self) -> bool {
        Self { mins: other.mins, ..self.clone() } == *other && self.mins.iter().zip(&other.mins).all(|(a, b)| a <= b)
    }

    fn matches(&self, listing: &Listing) -> bool {
        self.mins.iter().zip(&listing.values).all(|(min, value)| *min == 0 || value >= min)
    }

    fn is_unfiltered(&self) -> bool {
        self.mins.iter().all(|m| *m == 0)
    }

    /// `one_per_seller` asks trade to show only the cheapest listing of each seller.
    pub fn to_json(&self, settings: &Settings, one_per_seller: bool) -> Value {
        let mut map = Map::new();
        map.insert("map_tier".into(), json!({"min": self.tier, "max": self.tier}));
        for (prop, min) in PROPS.iter().zip(self.mins).filter(|(_, min)| *min > 0) {
            map.insert(prop.trade_filter.into(), json!({"min": min}));
        }

        let option = |value: &str| json!({"option": value});
        let mut misc = Map::new();
        // Without this, cheap unidentified stones would be compared with ordinary ones.
        if !self.normal_only {
            misc.insert("identified".into(), option(if self.unidentified { "false" } else { "true" }));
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

        let mut filters = json!({
            "type_filters": {"filters": {
                "category": {"option": "map.waystone"},
                "rarity": {"option": if self.normal_only { "normal" } else { "nonunique" }},
            }},
            "map_filters": {"filters": map},
        });
        for (name, group) in [("misc_filters", misc), ("trade_filters", trade)] {
            if !group.is_empty() {
                filters[name] = json!({"filters": group});
            }
        }
        let stats = if self.eight_mods { json!([{"id": "pseudo.pseudo_number_of_affix_mods", "value": {"min": 8}}]) } else { json!([]) };
        json!({
            "query": {
                "status": {"option": settings.listing_status.id()},
                "stats": [{"type": "and", "filters": stats}],
                "filters": filters,
            },
            "sort": {"price": "asc"},
        })
    }
}

/// Everything that decides which listings a stone is compared with. While this stays the same, the
/// price does not need a new search.
#[derive(Clone, Debug, PartialEq)]
pub struct Conditions {
    steps: Vec<QuerySpec>,
    kind: (ListingStatus, ListedWithin),
    sample: i32,
}

impl Conditions {
    pub fn new(stone: &Waystone, custom: Option<Values>, settings: &Settings) -> Self {
        let steps = match custom {
            Some(mins) => vec![QuerySpec::with_mins(stone, mins, settings)],
            None => QuerySpec::steps(stone, settings),
        };
        Self { steps, kind: (settings.listing_status, settings.listed_within), sample: settings.sample }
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
    /// A suspiciously cheap listing that is left out of the price.
    pub outlier: bool,
    /// One of the properties that count is lower than that of the priced waystone.
    pub weaker: bool,
}

#[derive(Clone, Debug)]
pub struct Price {
    /// The price to list the stone for: a whole number and a currency.
    pub amount: u32,
    pub currency: String,
    /// The same in Exalted Orbs, for sorting.
    pub ex: f64,
    /// The cheapest and the most expensive of the listings the price is based on, in Exalted Orbs.
    pub low: f64,
    pub high: f64,
}

impl Price {
    /// The note that lists an item for this price in a stash tab.
    pub fn note(&self) -> String {
        format!("~b/o {} {}", self.amount, self.currency)
    }
}

#[derive(Clone, Debug)]
pub struct Estimate {
    /// One listing per seller, cheapest first.
    pub comparables: Vec<Comparable>,
    pub price: Option<Price>,
    pub confidence: Confidence,
    /// How many listings were left out because the rate of their currency is unknown.
    pub unknown_currency: usize,
    /// The price is that of weaker waystones, so this one is probably worth more.
    pub from_weaker: bool,
    /// The cheapest waystone that is not worse than the priced one: nobody would pay more than this.
    pub cheapest_equal: Option<f64>,
}

impl Estimate {
    /// Sellers whose listings the price can be based on.
    fn usable(&self) -> usize {
        self.comparables.iter().filter(|c| !c.outlier).count()
    }

    /// Whether more listings would hardly change the price. A sample with a big jump inside may
    /// contain bait that only a longer list reveals.
    fn is_settled(&self, sample: usize) -> bool {
        let scattered = self.price.as_ref().is_some_and(|p| p.high > p.low * 4.0);
        self.usable() >= sample && (!scattered || self.comparables.len() >= sample * 2)
    }
}

#[derive(Clone, Debug)]
pub struct PriceResult {
    pub spec: QuerySpec,
    /// What a waystone needs in order not to be weaker than the priced one.
    pub own: Values,
    /// The same search on the trade site.
    pub url: String,
    /// How many such listings there are; `None` when the answer came from a wider search.
    pub total: Option<u64>,
    pub estimate: Estimate,
    /// The step of `QuerySpec::steps` that gave this result.
    pub stage: usize,
    /// Every suitable listing downloaded, also those the estimate leaves out: other settings or newer
    /// rates may need them.
    pub listings: Vec<Listing>,
    /// When the listings were found; an answer from the cache is older than the question.
    pub found_at: Instant,
}

impl PriceResult {
    /// The same listings under other price settings: needs no requests.
    pub fn estimate_again(&mut self, rates: &Rates, settings: &Settings) {
        self.estimate = estimate(&self.listings.iter().collect::<Vec<_>>(), &self.own, rates, settings, self.stage);
    }
}

/// Pricing stopped halfway.
#[derive(Debug)]
pub struct Interrupted {
    pub error: TradeError,
    /// What the steps that did finish have found.
    pub so_far: Option<Box<PriceResult>>,
}

/// `own` tells which listings are weaker than the stone, and `stage` is the number of the step of
/// `QuerySpec::steps`: every step after the first, which is 0, lets in weaker ones. A search with
/// minimums chosen by hand is number 0 as well, but it may find weaker ones too.
pub fn estimate(listings: &[&Listing], own: &Values, rates: &Rates, settings: &Settings, stage: usize) -> Estimate {
    let priced: Vec<&&Listing> = listings.iter().filter(|l| l.amount > 0.0 && !is_own(&l.seller, &settings.account)).collect();
    let mut found: Vec<(f64, &Listing)> = priced.iter().filter_map(|l| Some((l.amount * rates.get(&l.currency)?, **l))).collect();
    let unknown_currency = priced.len() - found.len();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let is_weaker = |l: &Listing| own.iter().zip(l.values).any(|(own, value)| value < *own);
    // The same seller may have a cheaper weaker one, so these are remembered before the reduction.
    let equal: Vec<f64> = found.iter().filter(|(_, l)| !is_weaker(l)).map(|(ex, _)| *ex).collect();
    let mut sellers = HashSet::new();
    found.retain(|(_, l)| sellers.insert(l.seller.as_str())); // only the cheapest listing of each seller

    let skip = if settings.skip_bait { bait_count(&found) } else { 0 };
    let sample = settings.sample as usize;
    let used: Vec<(f64, &Listing)> = found[skip..].iter().take(sample).copied().collect();
    let price = suggest(&used, rates, settings);
    let cheapest_equal = used.first().and_then(|(cheapest, _)| equal.into_iter().find(|ex| ex >= cheapest));
    let any_weaker = used.iter().any(|(_, l)| is_weaker(l));
    // If one that is not worse is for sale at the same price, this one is not worth more.
    let from_weaker = any_weaker && !cheapest_equal.is_some_and(|ex| ex <= target(&used, settings));

    let confidence = match &price {
        None => Confidence::None,
        Some(p) => {
            let spread = p.high / p.low;
            let blind = unknown_currency > used.len() || rates.get("divine").is_none();
            if used.len() < sample.min(ENOUGH) || stage >= 2 || spread > 4.0 || blind {
                Confidence::Low
            } else if !any_weaker && spread <= 1.75 && skip < 3 {
                Confidence::High
            } else {
                Confidence::Medium
            }
        }
    };
    let comparables = found
        .into_iter()
        .enumerate()
        .map(|(i, (ex, l))| Comparable { listing: l.clone(), ex, outlier: i < skip, weaker: is_weaker(l) })
        .collect();
    Estimate { comparables, price, confidence, unknown_currency, from_weaker, cheapest_equal }
}

/// One or two listings after which the price more than doubles are usually a mistake or bait.
/// Three may well be a real cheap group, so for them the jump has to be fourfold.
fn bait_count(sorted: &[(f64, &Listing)]) -> usize {
    let most = (sorted.len() / 3).min(sorted.len().saturating_sub(4)).min(3);
    (1..=most).rev().find(|&i| sorted[i].0 > sorted[i - 1].0 * if i > 2 { 4.0 } else { 2.0 }).unwrap_or(0)
}

/// The value the listings give the stone, before the undercut and the rounding.
fn target(used: &[(f64, &Listing)], settings: &Settings) -> f64 {
    match settings.price_target {
        PriceTarget::Quick => quantile(used, 0.0),
        PriceTarget::Balanced => quantile(used, 0.5),
        PriceTarget::Patient => quantile(used, 0.75),
    }
}

fn suggest(used: &[(f64, &Listing)], rates: &Rates, settings: &Settings) -> Option<Price> {
    let (low, high) = (used.first()?.0, used.last()?.0);
    let common = used
        .iter()
        .map(|(_, l)| l.currency.as_str())
        .max_by_key(|currency| used.iter().filter(|(_, l)| l.currency == *currency).count())?;
    let preferred = if settings.price_currency == PriceCurrency::Auto { common } else { settings.price_currency.id() };
    let wanted = target(used, settings) * (100 - settings.undercut) as f64 / 100.0;
    // Rounding to the nearest number would take a small undercut back.
    let round = if settings.undercut > 0 { |units: f64| (units + 1e-6).floor() } else { f64::round };
    let (amount, currency) = round_price(wanted, [preferred, common, "divine", "chaos"], rates, round);
    Some(Price { amount, ex: amount as f64 * rates.get(&currency).unwrap_or(1.0), currency, low, high })
}

/// Between two listings the value is interpolated, so 0.5 is the usual median.
fn quantile(sorted: &[(f64, &Listing)], q: f64) -> f64 {
    let position = (sorted.len() - 1) as f64 * q;
    let (low, high) = (sorted[position.floor() as usize].0, sorted[position.ceil() as usize].0);
    low + (high - low) * position.fract()
}

/// A price in the game is a whole number, so pick a currency in which rounding does not distort it.
fn round_price(ex: f64, currencies: [&str; 4], rates: &Rates, round: fn(f64) -> f64) -> (u32, String) {
    for currency in currencies {
        let Some(rate) = rates.get(currency) else { continue };
        let units = ex / rate;
        let rounded = round(units);
        if rounded >= 1.0 && (rounded - units).abs() / units <= 0.1 {
            return (rounded as u32, currency.to_string());
        }
    }
    (round(ex).max(1.0) as u32, "exalted".to_string())
}

/// `own` may be either `Name#1234` or just `Name`.
fn is_own(seller: &str, own: &str) -> bool {
    let own = own.trim().to_lowercase();
    let seller = seller.to_lowercase();
    !own.is_empty() && (seller == own || seller.split('#').next() == Some(own.as_str()))
}

/// One seller has put up so many stones that the others are not visible behind them.
fn is_flooded(listings: &[&Listing]) -> bool {
    let sellers: HashSet<&str> = listings.iter().map(|l| l.seller.as_str()).collect();
    listings.len() >= PAGE && sellers.len() * 4 <= listings.len()
}

struct Cached {
    spec: QuerySpec,
    one_per_seller: bool,
    search: SearchResult,
    listings: Vec<Listing>,
    fetched: usize,
    at: Instant,
}

impl Cached {
    /// All listings the search has found are here, so a narrower one cannot find anything else.
    fn is_complete(&self) -> bool {
        !self.one_per_seller && self.fetched == self.search.ids.len() && self.search.total <= self.fetched as u64
    }
}

struct KnownRates {
    league: String,
    rates: Rates,
    refresh_at: Instant,
    /// Failed requests in a row.
    failures: usize,
}

/// Everything one stone is priced with.
struct Job<'a> {
    settings: &'a Settings,
    rates: &'a Rates,
    /// What a waystone needs in order not to be weaker than the priced one.
    own: Values,
    /// The listings of such waystones, when there are too few of them. A wider search shows the
    /// cheapest first, so it may not reach them.
    equal: &'a [Listing],
}

pub struct Engine<M> {
    pub market: M,
    cache: Vec<Cached>,
    /// The league and the kind of listings the cache was collected for.
    context: Option<(String, ListingStatus, ListedWithin)>,
    rates: Option<KnownRates>,
}

impl<M: Market> Engine<M> {
    pub fn new(market: M) -> Self {
        Self { market, cache: Vec::new(), context: None, rates: None }
    }

    pub fn has_rates(&self, league: &str) -> bool {
        self.rates.as_ref().is_some_and(|k| k.league == league && Instant::now() < k.refresh_at)
    }

    /// When to ask for the rates again, if the last request for them has failed.
    pub fn rates_retry(&self, league: &str) -> Option<Instant> {
        self.rates.as_ref().filter(|k| k.failures > 0 && k.league == league).map(|k| k.refresh_at)
    }

    /// Asks for the rates again at once if the last request for them has failed.
    pub fn skip_rates_pause(&mut self, now: Instant) {
        if let Some(known) = self.rates.as_mut().filter(|k| k.failures > 0) {
            known.refresh_at = now;
        }
    }

    /// Never fails: without fresh rates the old ones are used, and without any, only listings
    /// priced in Exalted Orbs are compared.
    pub fn rates(&mut self, league: &str) -> Rates {
        if !self.has_rates(league) {
            let old = self.rates.take().filter(|k| k.league == league);
            let failures = old.as_ref().map_or(0, |k| k.failures);
            let old = old.map(|k| k.rates);
            let (rates, valid, failures) = match self.market.rates(league) {
                Ok(mut rates) => {
                    if let Some(old) = &old {
                        rates.fill_from(old);
                    }
                    (rates, RATES_TIME, 0)
                }
                Err(TradeError::Limited(until)) => {
                    (old.unwrap_or_default(), until.saturating_duration_since(Instant::now()), failures.max(1))
                }
                Err(_) => {
                    let pause = RATES_PAUSES[failures.min(RATES_PAUSES.len() - 1)];
                    (old.unwrap_or_default(), Duration::from_secs(pause), failures + 1)
                }
            };
            self.rates = Some(KnownRates { league: league.to_string(), rates, refresh_at: Instant::now() + valid, failures });
        }
        self.rates.as_ref().map(|k| k.rates.clone()).unwrap_or_default()
    }

    /// `custom` are minimums chosen by hand; they are used as they are, without widening.
    ///
    /// Everything already found stays in the cache, so after an interruption the same call
    /// continues from where it stopped.
    pub fn price(&mut self, stone: &Waystone, custom: Option<Values>, settings: &Settings) -> Result<PriceResult, Interrupted> {
        let rates = self.rates(&settings.league);
        let context = Some((settings.league.clone(), settings.listing_status, settings.listed_within));
        if self.context != context {
            self.cache.clear();
            self.context = context;
        }
        self.cache.retain(|c| c.at.elapsed() < CACHE_TIME);
        let nothing_yet = |error| Interrupted { error, so_far: None };

        let steps = match custom {
            Some(mins) => vec![QuerySpec::with_mins(stone, mins, settings)],
            None => QuerySpec::steps(stone, settings),
        };
        // Minimums chosen by hand tell which properties count, but not how good the stone itself is.
        let mut own = steps[0].mins;
        for (own, value) in own.iter_mut().zip(stone.values).filter(|(own, _)| **own > 0) {
            *own = value;
        }
        let job = Job { settings, rates: &rates, own, equal: &[] };
        let mut best = self.run(&steps[0], 0, &job).map_err(nothing_yet)?;
        let sample = settings.sample as usize;
        if steps[0].is_unfiltered() || best.estimate.usable() >= sample.min(FEW) {
            return Ok(best);
        }
        let equal = best.listings.clone();
        let job = Job { equal: &equal, ..job };
        for (stage, spec) in steps.iter().enumerate().skip(1) {
            match self.run(spec, stage, &job) {
                Ok(result) if result.estimate.usable() > best.estimate.usable() => best = result,
                Ok(_) => {}
                Err(error) => return Err(Interrupted { error, so_far: Some(Box::new(best)) }),
            }
            if best.estimate.usable() >= sample.min(ENOUGH) {
                break;
            }
        }
        Ok(best)
    }

    fn run(&mut self, spec: &QuerySpec, stage: usize, job: &Job) -> Result<PriceResult, TradeError> {
        let known_flood = self.cache.iter().any(|c| c.one_per_seller && c.spec == *spec);
        if !known_flood {
            let (result, flooded) = self.sample(spec, false, stage, job)?;
            if !flooded {
                return Ok(result);
            }
        }
        Ok(self.sample(spec, true, stage, job)?.0)
    }

    /// Collects listings until the sample is full. The flag tells that one seller has taken all
    /// the places and there are more listings behind them.
    fn sample(&mut self, spec: &QuerySpec, one_per_seller: bool, stage: usize, job: &Job) -> Result<(PriceResult, bool), TradeError> {
        let settings = job.settings;
        let finish = |suitable: &[&Listing], total: Option<u64>, found_at: Instant| {
            let new = job.equal.iter().filter(|l| !suitable.contains(l));
            let listings: Vec<&Listing> = suitable.iter().copied().chain(new).collect();
            PriceResult {
                spec: spec.clone(),
                own: job.own,
                url: search_page_url(&settings.league, &spec.to_json(settings, false)),
                total,
                estimate: estimate(&listings, &job.own, job.rates, settings, stage),
                stage,
                listings: listings.into_iter().cloned().collect(),
                found_at,
            }
        };
        // The equal ones from the strict search are not the cheapest here, so they do not count
        // when it is decided whether enough of the cheapest listings are known.
        let judge = |suitable: &[&Listing]| estimate(suitable, &job.own, job.rates, settings, stage);
        let sample = settings.sample as usize;

        let known = self.cache.iter().position(|c| c.one_per_seller == one_per_seller && c.spec == *spec);
        let index = match known {
            Some(index) => index,
            None => {
                // Listings come cheapest first, so if there are enough suitable ones among those
                // already downloaded for a wider search, they are the cheapest suitable ones and no
                // new search is needed. With one listing per seller this does not hold: a cheaper
                // unsuitable listing may hide a suitable one.
                for c in self.cache.iter().filter(|c| !c.one_per_seller && c.spec.covers(spec)) {
                    let suitable: Vec<&Listing> = c.listings.iter().filter(|l| spec.matches(l)).collect();
                    if judge(&suitable).is_settled(sample) || c.is_complete() {
                        return Ok((finish(&suitable, None, c.at), false));
                    }
                }
                let search = self.market.search(&settings.league, &spec.to_json(settings, one_per_seller))?;
                let new = Cached { spec: spec.clone(), one_per_seller, search, listings: Vec::new(), fetched: 0, at: Instant::now() };
                self.cache.push(new);
                self.cache.len() - 1
            }
        };

        loop {
            let cached = &self.cache[index];
            let suitable: Vec<&Listing> = cached.listings.iter().filter(|l| spec.matches(l)).collect();
            let found = judge(&suitable);
            let left = &cached.search.ids[cached.fetched..];
            let flooded = !one_per_seller && !left.is_empty() && is_flooded(&suitable);
            if found.is_settled(sample) || left.is_empty() || cached.fetched >= MAX_FETCHED || flooded {
                let short = found.usable() < sample;
                return Ok((finish(&suitable, Some(cached.search.total), cached.at), flooded && short));
            }
            let page = left[..left.len().min(PAGE)].to_vec();
            match self.market.fetch(&cached.search.id, &page) {
                Ok(listings) => {
                    let cached = &mut self.cache[index];
                    cached.listings.extend(listings);
                    cached.fetched += page.len();
                }
                Err(error) => {
                    if matches!(error, TradeError::Rejected(_)) {
                        self.cache.remove(index);
                        // Trade forgets searches after a while, so an old one may just need repeating.
                        if known.is_some() {
                            return self.sample(spec, one_per_seller, stage, job);
                        }
                    }
                    return Err(error);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn rates() -> Rates {
        Rates::fixed(&[("divine", 300.0), ("chaos", 11.0)])
    }

    fn listing(seller: &str, amount: f64, currency: &str) -> Listing {
        Listing {
            seller: seller.into(),
            amount,
            currency: currency.into(),
            indexed: None,
            instant: true,
            corrupted: false,
            values: [0; PROP_COUNT],
        }
    }

    fn ex_prices(prices: &[f64]) -> Vec<Listing> {
        prices.iter().enumerate().map(|(i, p)| listing(&format!("s{i}"), *p, "exalted")).collect()
    }

    fn estimate_with(listings: &[Listing], settings: &Settings, stage: usize) -> Estimate {
        estimate(&listings.iter().collect::<Vec<_>>(), &[0; PROP_COUNT], &rates(), settings, stage)
    }

    fn estimate_ex(prices: &[f64]) -> Estimate {
        estimate_with(&ex_prices(prices), &Settings::default(), 0)
    }

    fn stone(values: Values) -> Waystone {
        Waystone {
            identity: String::new(),
            name: "X".into(),
            rarity: Rarity::Rare,
            tier: 15,
            revives: None,
            corrupted: false,
            unidentified: false,
            mods: Some(6),
            mod_lines: Vec::new(),
            note: None,
            values,
        }
    }

    // ---- price ----

    #[test]
    fn suggests_the_middle_of_five_cheapest() {
        let e = estimate_ex(&[10.0, 11.0, 12.0, 13.0, 14.0, 90.0]);
        let price = e.price.unwrap();
        assert_eq!((price.amount, price.currency.as_str(), price.note().as_str()), (12, "exalted", "~b/o 12 exalted"));
        assert_eq!((price.low, price.high), (10.0, 14.0));
        assert_eq!(e.confidence, Confidence::High);
    }

    #[test]
    fn price_settings_shift_the_suggestion() {
        let prices = ex_prices(&[20.0, 22.0, 24.0, 26.0, 28.0, 30.0, 32.0]);
        let amount = |s: Settings| estimate_with(&prices, &s, 0).price.unwrap().amount;
        let default = Settings::default;
        assert_eq!(amount(Settings { price_target: PriceTarget::Quick, ..default() }), 20);
        assert_eq!(amount(Settings { price_target: PriceTarget::Patient, ..default() }), 26);
        assert_eq!(amount(Settings { undercut: 25, ..default() }), 18);
        assert_eq!(amount(Settings { sample: 7, ..default() }), 26);
        let chaos = estimate_with(&prices, &Settings { price_currency: PriceCurrency::Chaos, ..default() }, 0).price.unwrap();
        assert_eq!((chaos.amount, chaos.currency.as_str()), (2, "chaos"));
    }

    #[test]
    fn bait_price_is_marked_and_ignored() {
        let e = estimate_ex(&[1.0, 20.0, 20.0, 22.0, 25.0, 25.0]);
        assert!(e.comparables[0].outlier && !e.comparables[1].outlier);
        assert_eq!(e.price.unwrap().amount, 22);
        for (baits, others) in [(2, 5), (3, 6)] {
            let prices = [vec![1.0; baits], vec![20.0; others]].concat();
            let e = estimate_ex(&prices);
            assert_eq!(e.comparables.iter().filter(|c| c.outlier).count(), baits);
            assert_eq!(e.price.unwrap().amount, 20);
        }
        let off = Settings { skip_bait: false, ..Default::default() };
        assert!(estimate_with(&ex_prices(&[1.0, 20.0, 20.0, 22.0, 25.0, 25.0]), &off, 0).comparables.iter().all(|c| !c.outlier));
    }

    #[test]
    fn gradually_rising_or_scarce_prices_are_not_bait() {
        for prices in [&[10.0, 15.0, 20.0, 25.0, 30.0][..], &[1.0, 2.0, 2.0, 3.0, 3.0], &[1.0, 20.0, 20.0], &[1.0, 1.0, 1.0, 9.0, 9.0, 9.0]]
        {
            assert!(estimate_ex(prices).comparables.iter().all(|c| !c.outlier), "{prices:?}");
        }
    }

    #[test]
    fn one_seller_counts_once_and_own_listings_never() {
        let mut l = ex_prices(&[5.0, 6.0]);
        l.push(listing("s0", 5.0, "exalted"));
        l.push(listing("Me#1234", 1.0, "exalted"));
        for (account, count) in [("me", 2), ("Me#1234", 2), ("", 3)] {
            let settings = Settings { account: account.into(), ..Default::default() };
            assert_eq!(estimate_with(&l, &settings, 0).comparables.len(), count, "{account:?}");
        }
    }

    #[test]
    fn currencies_are_compared_by_value() {
        let l = [listing("a", 1.0, "divine"), listing("b", 30.0, "chaos"), listing("c", 200.0, "exalted"), listing("d", 5.0, "unknown")];
        let e = estimate_with(&l, &Settings::default(), 0);
        let order: Vec<&str> = e.comparables.iter().map(|c| c.listing.seller.as_str()).collect();
        assert_eq!(order, ["c", "a", "b"]);
        assert_eq!(e.unknown_currency, 1);
    }

    #[test]
    fn price_is_a_whole_number_close_to_the_value() {
        let round = |ex, currency| round_price(ex, [currency, currency, "divine", "chaos"], &rates(), f64::round);
        assert_eq!(round(605.0, "divine"), (2, "divine".into()));
        assert_eq!(round(450.0, "divine"), (41, "chaos".into())); // 1.5 div is not a whole number
        assert_eq!(round(3.0, "exalted"), (3, "exalted".into()));
        assert_eq!(round(0.4, "exalted"), (1, "exalted".into()));
    }

    #[test]
    fn rounding_does_not_take_the_undercut_back() {
        let note = |amount: f64, currency: &str, undercut| {
            let listings: Vec<Listing> = (0..5).map(|i| listing(&format!("s{i}"), amount, currency)).collect();
            estimate_with(&listings, &Settings { undercut, ..Default::default() }, 0).price.unwrap().note()
        };
        assert_eq!(note(10.0, "exalted", 5), "~b/o 9 exalted");
        assert_eq!(note(10.0, "chaos", 10), "~b/o 9 chaos"); // exactly 9 stays 9
        assert_eq!(note(1.0, "exalted", 30), "~b/o 1 exalted"); // there is nothing lower
        for amount in 2..=30 {
            let same = note(amount as f64, "exalted", 0);
            assert!((1..=30).all(|undercut| note(amount as f64, "exalted", undercut) != same), "{amount}");
        }
        assert!(note(1.0, "divine", 5).ends_with(" chaos"));
    }

    #[test]
    fn few_or_scattered_listings_lower_confidence() {
        assert_eq!(estimate_ex(&[]).confidence, Confidence::None);
        assert_eq!(estimate_ex(&[10.0, 10.0]).confidence, Confidence::Low);
        assert_eq!(estimate_ex(&[10.0, 15.0, 20.0, 25.0, 30.0]).confidence, Confidence::Medium);
        assert_eq!(estimate_with(&ex_prices(&[10.0; 5]), &Settings::default(), 2).confidence, Confidence::Low);
    }

    // ---- search conditions ----

    #[test]
    fn query_uses_only_notable_and_enabled_properties() {
        let settings = Settings::default();
        // Item Rarity 12 is too small, and Drop Chance is off by default.
        let spec = QuerySpec::new(&stone([12, 29, 19, 26, 100]), 90, &settings);
        assert_eq!(spec.mins, [0, 26, 16, 22, 0]);
        assert_eq!(QuerySpec::new(&stone([12, 29, 19, 26, 100]), 100, &settings).mins, [0, 29, 19, 26, 0]);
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
        assert_eq!(QuerySpec::new(&stone([12, 0, 0, 0, 0]), 90, &lower).mins, [10, 0, 0, 0, 0]);
    }

    #[test]
    fn special_stones_are_searched_separately() {
        let mut w = stone([0; PROP_COUNT]);
        w.mods = Some(8);
        w.unidentified = true;
        w.corrupted = true;
        let settings = Settings { match_corrupted: true, listed_within: ListedWithin::Days3, ..Default::default() };
        let q = QuerySpec::new(&w, 90, &settings).to_json(&settings, true);
        let filters = &q["query"]["filters"];
        assert_eq!(q["query"]["stats"][0]["filters"][0]["value"]["min"], 8);
        assert_eq!(filters["misc_filters"]["filters"], json!({"identified": {"option": "false"}, "corrupted": {"option": "true"}}));
        assert_eq!(filters["trade_filters"]["filters"], json!({"collapse": {"option": "true"}, "indexed": {"option": "3days"}}));
        let off = Settings { match_eight_mods: false, ..Default::default() };
        assert_eq!(QuerySpec::new(&w, 90, &off).to_json(&off, false)["query"]["stats"][0]["filters"], json!([]));
    }

    #[test]
    fn wider_query_covers_narrower_one() {
        let s = Settings::default();
        let wide = QuerySpec::new(&stone([0, 20, 0, 0, 0]), 90, &s);
        let narrow = QuerySpec::new(&stone([40, 30, 0, 0, 0]), 90, &s);
        assert!(wide.covers(&narrow) && !narrow.covers(&wide));
        let other_tier = QuerySpec { tier: 14, ..narrow.clone() };
        assert!(!wide.covers(&other_tier));
    }

    // ---- the whole search against a made-up market ----

    #[derive(Default)]
    struct FakeMarket {
        listings: Vec<Listing>,
        searches: usize,
        fetches: usize,
        /// The next fetch is refused, as if trade had forgotten the search.
        forget: Cell<bool>,
    }

    impl Market for FakeMarket {
        fn leagues(&mut self) -> Result<Vec<String>, TradeError> {
            Ok(Vec::new())
        }

        fn search(&mut self, _: &str, query: &Value) -> Result<SearchResult, TradeError> {
            self.searches += 1;
            let filters = &query["query"]["filters"];
            let min = |i: usize| filters["map_filters"]["filters"][PROPS[i].trade_filter]["min"].as_i64().unwrap_or(0) as i32;
            let one_per_seller = filters["trade_filters"]["filters"]["collapse"]["option"] == "true";
            let mut found: Vec<usize> =
                (0..self.listings.len()).filter(|&n| (0..PROP_COUNT).all(|i| self.listings[n].values[i] >= min(i))).collect();
            found.sort_by(|&a, &b| self.listings[a].amount.total_cmp(&self.listings[b].amount));
            if one_per_seller {
                let mut sellers = HashSet::new();
                found.retain(|&n| sellers.insert(self.listings[n].seller.clone()));
            }
            let total = found.len() as u64;
            Ok(SearchResult { id: "id".into(), ids: found.iter().take(100).map(usize::to_string).collect(), total })
        }

        fn fetch(&mut self, _: &str, ids: &[String]) -> Result<Vec<Listing>, TradeError> {
            assert!(ids.len() <= 10);
            self.fetches += 1;
            if self.forget.replace(false) {
                return Err(TradeError::Rejected("trade answered 404".into()));
            }
            Ok(ids.iter().map(|id| self.listings[id.parse::<usize>().unwrap()].clone()).collect())
        }

        fn rates(&mut self, _: &str) -> Result<Rates, TradeError> {
            Ok(rates())
        }
    }

    fn sellers(name: &str, count: usize, ex: f64, values: Values) -> Vec<Listing> {
        (0..count).map(|i| Listing { values, ..listing(&format!("{name}{i}"), ex, "exalted") }).collect()
    }

    fn engine(listings: Vec<Listing>) -> Engine<FakeMarket> {
        Engine::new(FakeMarket { listings, ..Default::default() })
    }

    fn price(engine: &mut Engine<FakeMarket>, values: Values) -> PriceResult {
        engine.price(&stone(values), None, &Settings::default()).unwrap()
    }

    /// The market on the day when a waystone worth 7 Chaos Orbs was priced at 3 Exalted Orbs.
    #[test]
    fn a_little_weaker_stones_do_not_set_the_price() {
        let stone = [0, 29, 25, 29, 100];
        let cheap = sellers("cheap", 60, 3.0, [0, 26, 23, 26, 95]);
        let equal = sellers("equal", 40, 77.0, [0, 31, 25, 29, 115]);
        let all = Settings { compare_by: PROPS.iter().map(|p| p.key.to_string()).collect(), ..Default::default() };
        let price = |listings: &[&[Listing]]| engine(listings.concat()).price(&self::stone(stone), None, &all).unwrap();

        let r = price(&[&cheap, &equal]);
        assert_eq!((r.spec.mins, r.estimate.price.unwrap().ex.round(), r.stage), (stone, 77.0, 0));
        assert_eq!((r.estimate.confidence, r.estimate.from_weaker), (Confidence::High, false));

        // Three sellers are enough to know that it is not one of the cheap ones.
        let r = price(&[&cheap, &equal[..3]]);
        assert_eq!((r.estimate.price.unwrap().ex.round(), r.estimate.confidence), (77.0, Confidence::Low));

        // Two may be mistaken, but what they ask is shown.
        let r = price(&[&cheap, &equal[..2]]);
        assert_eq!((r.estimate.price.clone().unwrap().amount, r.stage), (3, 1));
        assert!(r.estimate.from_weaker && r.estimate.confidence < Confidence::High);
        assert_eq!(r.estimate.cheapest_equal, Some(77.0));

        let r = price(&[&cheap]);
        assert!(r.estimate.from_weaker && r.estimate.cheapest_equal.is_none());
    }

    #[test]
    fn rare_stones_are_compared_with_the_closest_ones() {
        let same = sellers("same", 1, 100.0, [60, 0, 0, 0, 0]);
        let close = sellers("close", 6, 80.0, [54, 0, 0, 0, 0]);
        let weak = sellers("weak", 40, 5.0, [47, 0, 0, 0, 0]);
        let mut e = engine([same, close, weak].concat());
        let r = price(&mut e, [60, 0, 0, 0, 0]);
        assert_eq!((r.estimate.price.unwrap().amount, r.stage, e.market.searches), (80, 1, 2));
    }

    #[test]
    fn a_listing_left_out_can_come_back() {
        let mut e = engine(sellers("s", 5, 10.0, [40, 0, 0, 0, 0]));
        let mut r = price(&mut e, [40, 0, 0, 0, 0]);
        for (account, count) in [("s0", 4), ("", 5)] {
            r.estimate_again(&rates(), &Settings { account: account.into(), ..Settings::default() });
            assert_eq!(r.estimate.comparables.len(), count);
        }
    }

    /// However many of them there are and however little they lack.
    #[test]
    fn a_crowd_of_almost_equal_stones_does_not_hide_the_equal_ones() {
        let values = [17, 0, 17, 17, 0];
        let mut e = engine([sellers("weak", 60, 3.0, [16, 0, 16, 16, 0]), sellers("same", 10, 20.0, values)].concat());
        let r = price(&mut e, values);
        assert_eq!((r.spec.mins, r.stage), (values, 0));
        assert_eq!(r.estimate.price.unwrap().amount, 20);
        assert_eq!((e.market.searches, e.market.fetches), (1, 1));
    }

    #[test]
    fn similar_stones_share_the_loosened_searches() {
        let mut e = engine(sellers("weak", 30, 3.0, [40, 0, 0, 0, 0]));
        assert_eq!(price(&mut e, [46, 0, 0, 0, 0]).spec.mins[0], 40);
        assert_eq!((price(&mut e, [45, 0, 0, 0, 0]).spec.mins[0], e.market.searches), (40, 3));
    }

    #[test]
    fn a_seller_of_both_kinds_does_not_hide_the_price_of_an_equal_stone() {
        let values = [60, 0, 0, 0, 0];
        let both = Listing { values, ..listing("weak0", 40.0, "exalted") };
        let mut e = engine([sellers("weak", 9, 3.0, [54, 0, 0, 0, 0]), vec![both]].concat());
        let r = price(&mut e, values).estimate;
        assert_eq!((r.price.unwrap().amount, r.from_weaker, r.cheapest_equal), (3, true, Some(40.0)));
        assert_eq!((r.comparables.len(), r.unknown_currency), (9, 0));
    }

    #[test]
    fn a_stone_is_not_worth_more_than_an_equal_one_costs() {
        let values = [60, 0, 0, 0, 0];
        let weaker = sellers("weak", 9, 20.0, [54, 0, 0, 0, 0]);
        for (equal, from_weaker) in [(18.0, false), (20.0, false), (22.0, true)] {
            let listings = [weaker.clone(), sellers("same", 1, equal, values)].concat();
            // An undercut makes the suggestion lower, but not the value.
            let settings = Settings { undercut: 10, ..Default::default() };
            let r = engine(listings).price(&stone(values), None, &settings).unwrap().estimate;
            assert_eq!((r.from_weaker, r.confidence), (from_weaker, Confidence::Medium), "{equal}");
        }
    }

    #[test]
    fn dear_equal_stones_do_not_fill_the_sample() {
        let values = [60, 0, 0, 0, 0];
        // Four stones each, so the first page shows only three sellers.
        let weak = sellers("weak", 20, 25.0, [54, 0, 0, 0, 0]).into_iter().flat_map(|l| [l.clone(), l.clone(), l.clone(), l]);
        let listings: Vec<Listing> = weak.chain(sellers("same", 2, 78.0, values)).collect();
        let patient = Settings { price_target: PriceTarget::Patient, ..Default::default() };
        let r = engine(listings).price(&stone(values), None, &patient).unwrap().estimate;
        assert_eq!((r.price.unwrap().high, r.from_weaker, r.cheapest_equal), (25.0, true, Some(78.0)));
    }

    #[test]
    fn equal_listings_are_not_counted_twice() {
        let values = [60, 0, 0, 0, 0];
        let unknown = vec![Listing { values, ..listing("same", 1.0, "mirror") }];
        let mut e = engine([sellers("weak", 9, 3.0, [54, 0, 0, 0, 0]), unknown].concat());
        assert_eq!(price(&mut e, values).estimate.unknown_currency, 1);
    }

    #[test]
    fn one_seller_with_many_stones_does_not_set_the_price() {
        let values = [40, 20, 0, 0, 0];
        let bulk = vec![Listing { values, ..listing("bulk", 5.0, "exalted") }; 60];
        let mut e = engine([bulk, sellers("other", 60, 20.0, values)].concat());
        let r = price(&mut e, values);
        assert_eq!(r.estimate.price.unwrap().amount, 20);
        assert_eq!((e.market.searches, e.market.fetches), (2, 2));
        // The next similar stone already knows about the flood.
        price(&mut e, values);
        assert_eq!((e.market.searches, e.market.fetches), (2, 2));
    }

    #[test]
    fn bait_does_not_use_up_the_sample() {
        let values = [40, 20, 0, 0, 0];
        let bait: Vec<Listing> = sellers("bait", 2, 1.0, values);
        let twice = |l: Vec<Listing>| l.iter().flat_map(|l| [l.clone(), l.clone()]).collect::<Vec<_>>();
        let mut e = engine([twice(bait), twice(sellers("fair", 30, 20.0, values))].concat());
        let r = price(&mut e, values);
        assert_eq!(r.estimate.confidence, Confidence::High);
        assert_eq!(r.estimate.price.unwrap().amount, 20);
    }

    #[test]
    fn a_wider_search_is_reused() {
        let mut e = engine(sellers("s", 30, 20.0, [60, 40, 0, 0, 0]));
        price(&mut e, [0, 20, 0, 0, 0]);
        let r = price(&mut e, [40, 30, 0, 0, 0]);
        assert_eq!((e.market.searches, e.market.fetches), (1, 1));
        assert_eq!(r.total, None);
        // The link still shows this stone's own conditions, not those of the wider search.
        assert!(r.url.contains("map_iir"), "{}", r.url);
    }

    #[test]
    fn nothing_is_searched_for_twice_when_everything_is_already_known() {
        let mut e = engine(sellers("s", 3, 20.0, [60, 40, 0, 0, 0]));
        price(&mut e, [0, 12, 0, 0, 0]);
        let searches = e.market.searches;
        let r = price(&mut e, [66, 20, 0, 0, 0]);
        assert_eq!((e.market.searches, r.estimate.comparables.len()), (searches, 3));
    }

    #[test]
    fn price_settings_apply_to_known_listings() {
        let mut e = engine(sellers("s", 30, 20.0, [60, 40, 0, 0, 0]));
        let mut r = price(&mut e, [60, 40, 0, 0, 0]);
        let before = r.estimate.price.clone().unwrap().ex;
        r.estimate_again(&rates(), &Settings { undercut: 30, ..Settings::default() });
        assert!(r.estimate.price.unwrap().ex < before);
    }

    #[test]
    fn conditions_are_loosened_only_when_allowed() {
        let listings = [sellers("same", 1, 50.0, [60, 0, 0, 0, 0]), sellers("weaker", 9, 20.0, [46, 0, 0, 0, 0])].concat();
        let mut e = engine(listings.clone());
        let r = price(&mut e, [60, 0, 0, 0, 0]);
        assert_eq!((r.spec.mins[0], r.estimate.comparables.len(), e.market.searches), (44, 10, 3));

        let strict = Settings { widen_search: false, ..Default::default() };
        let r = engine(listings).price(&stone([60, 0, 0, 0, 0]), None, &strict).unwrap();
        assert_eq!((r.spec.mins[0], r.estimate.comparables.len()), (60, 1));
    }

    #[test]
    fn hand_picked_minimums_are_used_as_they_are() {
        let mut e = engine(sellers("s", 30, 20.0, [60, 40, 0, 0, 0]));
        let r = e.price(&stone([60, 40, 0, 0, 0]), Some([33, 0, 0, 0, 0]), &Settings::default()).unwrap();
        assert_eq!((r.spec.mins, e.market.searches), ([33, 0, 0, 0, 0], 1));
        assert_eq!((r.estimate.confidence, r.estimate.from_weaker), (Confidence::High, false));

        // Lower limits do not make the stone itself worse.
        let mut e = engine(sellers("s", 30, 20.0, [40, 0, 0, 0, 0]));
        let r = e.price(&stone([60, 40, 0, 0, 0]), Some([33, 0, 0, 0, 0]), &Settings::default()).unwrap();
        assert_eq!((r.own, r.estimate.confidence, r.estimate.from_weaker), ([60, 0, 0, 0, 0], Confidence::Medium, true));
    }

    #[test]
    fn a_forgotten_search_is_repeated_once() {
        let values = [40, 0, 0, 0, 0];
        let mut e = engine(sellers("s", 3, 20.0, values));
        e.market.forget.set(true);
        assert!(e.price(&stone(values), None, &Settings::default()).is_err());
        assert!(e.cache.is_empty());

        // Ten listings with very different prices have been read, so a sample of ten needs more of
        // them, but the search has expired.
        let mut e = engine([sellers("cheap", 5, 1.0, [39, 0, 0, 0, 0]), sellers("s", 30, 20.0, [60, 0, 0, 0, 0])].concat());
        price(&mut e, [39, 0, 0, 0, 0]);
        let before = e.market.searches;
        e.market.forget.set(true);
        let ten = Settings { sample: 10, ..Default::default() };
        let r = e.price(&stone([39, 0, 0, 0, 0]), None, &ten).unwrap();
        assert_eq!((r.estimate.comparables.len() >= 10, e.market.searches), (true, before + 1));
    }

    #[test]
    fn another_league_does_not_reuse_listings() {
        let mut e = engine(sellers("s", 30, 20.0, [40, 0, 0, 0, 0]));
        price(&mut e, [40, 0, 0, 0, 0]);
        let other = Settings { league: "Other".into(), ..Default::default() };
        e.price(&stone([40, 0, 0, 0, 0]), None, &other).unwrap();
        assert_eq!(e.market.searches, 2);
    }
}
