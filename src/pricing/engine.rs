//! Prices an item: asks the market as little as possible and remembers what it has answered.

use super::estimate::{estimate, Estimate, ENOUGH};
use super::query::{steps, QuerySpec};
use crate::item::{Item, Limits, Measure};
use crate::retry::pause;
use crate::settings::{ListedWithin, ListingStatus, Settings};
use crate::trade::{search_page_url, Listing, Market, Rates, SearchResult, TradeError};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// This many sellers of items that are not worse tell more than any number of weaker ones. Items with
/// modifiers of their own differ so much that a few of the closest weaker ones are enough too.
const FEW: usize = 3;
/// Found listings are considered current for this long.
pub const CACHE_TIME: Duration = Duration::from_secs(600);
const RATES_TIME: Duration = Duration::from_secs(3600);
/// Pauses after failed requests for the rates, in seconds. They grow, because if the format of the
/// feed ever changes, every attempt downloads several megabytes for nothing.
const RATES_PAUSES: [u64; 4] = [120, 300, 900, 3600];
const PAGE: usize = 10;
/// The most listings to download from one search.
const MAX_FETCHED: usize = 40;

#[derive(Clone, Debug)]
pub struct PriceResult {
    pub spec: QuerySpec,
    /// What an item needs in order not to be weaker than the priced one.
    pub own: Limits,
    /// The same search on the trade site.
    pub url: String,
    /// How many such listings there are; `None` when the answer came from a wider search.
    pub total: Option<u64>,
    pub estimate: Estimate,
    /// How weak the listings may be: the step of `QuerySpec::steps` that gave this result.
    pub stage: usize,
    /// Every suitable listing downloaded, also those the estimate leaves out: other settings or newer
    /// rates may need them.
    pub listings: Vec<Arc<Listing>>,
    /// When the listings were found; an answer from the cache is older than the question.
    pub found_at: Instant,
}

impl PriceResult {
    /// How many modifiers of the priced tablet matter, and how many of these the listings have to have.
    pub fn mods(&self) -> (usize, usize) {
        (self.own.iter().filter(|(measure, _)| measure.is_modifier()).count(), self.spec.needed_mods())
    }

    /// The same listings under other price settings: needs no requests.
    pub fn estimate_again(&mut self, rates: &Rates, settings: &Settings) {
        self.estimate = estimate(&self.listings, &self.own, rates, settings, self.stage);
    }
}

/// Pricing stopped halfway.
#[derive(Debug)]
pub struct Interrupted {
    pub error: TradeError,
    /// What the steps that did finish have found.
    pub so_far: Option<Box<PriceResult>>,
}

/// One seller has put up so many items that the others are not visible behind them.
fn is_flooded(listings: &[Arc<Listing>]) -> bool {
    let sellers: HashSet<&str> = listings.iter().map(|l| l.seller.as_str()).collect();
    listings.len() >= PAGE && sellers.len() * 4 <= listings.len()
}

struct Cached {
    spec: QuerySpec,
    one_per_seller: bool,
    search: SearchResult,
    listings: Vec<Arc<Listing>>,
    fetched: usize,
    at: Instant,
}

impl Cached {
    fn suitable(&self, spec: &QuerySpec) -> Vec<Arc<Listing>> {
        self.listings.iter().filter(|l| spec.matches(l)).cloned().collect()
    }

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

/// Everything one item is priced with.
struct Job<'a> {
    settings: &'a Settings,
    rates: &'a Rates,
    /// What an item needs in order not to be weaker than the priced one.
    own: &'a [(Measure, i32)],
    /// The listings of such items, when there are too few of them. A wider search shows the
    /// cheapest first, so it may not reach them.
    equal: &'a [Arc<Listing>],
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

    /// The rates the last price of this league was found with. Asks for nothing.
    pub fn known_rates(&self, league: &str) -> Option<Rates> {
        self.rates.as_ref().filter(|k| k.league == league).map(|k| k.rates)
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
                    let pause = pause(&RATES_PAUSES, failures);
                    (old.unwrap_or_default(), pause, failures + 1)
                }
            };
            self.rates = Some(KnownRates { league: league.to_string(), rates, refresh_at: Instant::now() + valid, failures });
        }
        self.rates.as_ref().map(|k| k.rates).unwrap_or_default()
    }

    /// `custom` are limits chosen by hand; they are used as they are, without widening.
    ///
    /// Everything already found stays in the cache, so after an interruption the same call
    /// continues from where it stopped.
    pub fn price(&mut self, item: &Item, custom: Option<&[(Measure, i32)]>, settings: &Settings) -> Result<PriceResult, Interrupted> {
        let rates = self.rates(&settings.league);
        let context = Some((settings.league.clone(), settings.listing_status, settings.listed_within));
        if self.context != context {
            self.cache.clear();
            self.context = context;
        }
        self.cache.retain(|c| c.at.elapsed() < CACHE_TIME);
        let nothing_yet = |error| Interrupted { error, so_far: None };

        let steps = steps(item, custom, settings);
        // Limits chosen by hand tell what counts, but not how good the item itself is.
        let own: Limits = item.measures().into_iter().filter(|(measure, _)| steps[0].limit(*measure).is_some()).collect();
        let job = Job { settings, rates: &rates, own: &own, equal: &[] };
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
            if best.estimate.usable() >= sample.min(if item.has_own_modifiers() { FEW } else { ENOUGH }) {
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
        let finish = |suitable: Vec<Arc<Listing>>, total: Option<u64>, found_at: Instant| {
            let new = job.equal.iter().filter(|l| !suitable.contains(l)).cloned().collect::<Vec<_>>();
            let listings = [suitable, new].concat();
            PriceResult {
                spec: spec.clone(),
                own: job.own.to_vec(),
                url: search_page_url(&settings.league, &spec.to_json(settings, false)),
                total,
                estimate: estimate(&listings, job.own, job.rates, settings, stage),
                stage,
                listings,
                found_at,
            }
        };
        // The equal ones from the strict search are not the cheapest here, so they do not count
        // when it is decided whether enough of the cheapest listings are known.
        let judge = |suitable: &[Arc<Listing>]| estimate(suitable, job.own, job.rates, settings, stage);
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
                    let suitable = c.suitable(spec);
                    if judge(&suitable).is_settled(sample) || c.is_complete() {
                        return Ok((finish(suitable, None, c.at), false));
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
            let suitable = cached.suitable(spec);
            let found = judge(&suitable);
            let left = &cached.search.ids[cached.fetched..];
            let flooded = !one_per_seller && !left.is_empty() && is_flooded(&suitable);
            if found.is_settled(sample) || left.is_empty() || cached.fetched >= MAX_FETCHED || flooded {
                let short = found.usable() < sample;
                return Ok((finish(suitable, Some(cached.search.total), cached.at), flooded && short));
            }
            let page = left[..left.len().min(PAGE)].to_vec();
            match self.market.fetch(&cached.search.id, &page) {
                Ok(listings) => {
                    let cached = &mut self.cache[index];
                    cached.listings.extend(listings.into_iter().map(Arc::new));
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
    use super::super::testing::{listing, mins, properties, rates, stone, tablet, IDLE_MODS, MODS};
    use super::*;
    use crate::item::{table, Values, PROPS, PROP_COUNT};
    use crate::pricing::Confidence;
    use crate::settings::PriceTarget;
    use serde_json::Value;
    use std::cell::Cell;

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
            let mut found: Vec<usize> = (0..self.listings.len()).filter(fits).collect();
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
        (0..count).map(|i| Listing { values: properties(values), ..listing(&format!("{name}{i}"), ex, "exalted") }).collect()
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
        assert_eq!((mins(&r.spec), r.estimate.price.unwrap().ex.round(), r.stage), (stone, 77.0, 0));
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

    fn tablets_for_sale(name: &str, count: usize, ex: f64, like: &Item) -> Vec<Listing> {
        (0..count).map(|i| Listing { values: like.measures(), ..listing(&format!("{name}{i}"), ex, "exalted") }).collect()
    }

    #[test]
    fn tablets_are_compared_with_the_closest_ones() {
        let settings = Settings::default();
        let own = tablet(10, &MODS);
        let same = tablets_for_sale("same", 3, 90.0, &own);
        let three = tablets_for_sale("three", 8, 30.0, &tablet(9, &MODS[..3]));
        let keys = tablets_for_sale("keys", 8, 20.0, &tablet(10, &MODS[..2]));
        // Everything but one half of the key: this is what the cheapest tablets are like.
        let junk = tablets_for_sale("junk", 8, 1.0, &tablet(10, &MODS[1..]));
        let used = tablets_for_sale("used", 8, 1.0, &tablet(2, &MODS));

        let mut e = engine([same, three.clone(), keys.clone(), junk.clone(), used.clone()].concat());
        let r = e.price(&own, None, &settings).unwrap();
        assert_eq!((r.stage, r.estimate.price.unwrap().amount, e.market.searches), (0, 90, 1));
        // Nobody sells the same, so those without one of the extras are the closest.
        let r = engine([three.clone(), keys.clone(), junk.clone(), used].concat()).price(&own, None, &settings).unwrap();
        assert_eq!((r.stage, r.mods(), r.estimate.price.unwrap().amount, r.estimate.from_weaker), (1, (4, 3), 30, true));
        let r = engine([keys.clone(), junk.clone()].concat()).price(&own, None, &settings).unwrap();
        assert_eq!((r.stage, r.mods(), r.estimate.price.unwrap().amount), (2, (4, 2), 20));
        // Without the key it is another thing, however little it costs.
        assert!(engine(junk).price(&own, None, &settings).unwrap().estimate.price.is_none());
        // One that is not worse is shown beside them.
        let one = tablets_for_sale("one", 1, 200.0, &own);
        let r = engine([one, three.clone()].concat()).price(&own, None, &settings).unwrap();
        assert_eq!((r.estimate.price.unwrap().amount, r.estimate.cheapest_equal), (30, Some(200.0)));
        // A limit chosen by hand is not loosened.
        let wombgifts = own.measures()[2];
        let r = engine([three, keys].concat()).price(&own, Some(&[wombgifts]), &settings).unwrap();
        assert_eq!((r.stage, r.estimate.price.unwrap().amount, r.spec.limits.len()), (0, 20, 1));
    }

    #[test]
    fn what_nobody_pays_for_does_not_change_the_price() {
        let settings = Settings::default();
        let [hiveblood, wombgifts, ..] = MODS;
        let mut e = engine(tablets_for_sale("plain", 8, 30.0, &tablet(10, &[hiveblood, wombgifts])));
        for idle in IDLE_MODS {
            let r = e.price(&tablet(10, &[hiveblood, wombgifts, idle]), None, &settings).unwrap();
            assert_eq!((r.stage, r.mods(), r.estimate.price.unwrap().amount, r.estimate.from_weaker), (0, (2, 2), 30, false));
        }
        assert_eq!(e.market.searches, 1, "they share one search");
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
        assert_eq!((mins(&r.spec), r.stage), (values, 0));
        assert_eq!(r.estimate.price.unwrap().amount, 20);
        assert_eq!((e.market.searches, e.market.fetches), (1, 1));
    }

    #[test]
    fn similar_stones_share_the_loosened_searches() {
        let mut e = engine(sellers("weak", 30, 3.0, [40, 0, 0, 0, 0]));
        assert_eq!(mins(&price(&mut e, [46, 0, 0, 0, 0]).spec)[0], 40);
        assert_eq!((mins(&price(&mut e, [45, 0, 0, 0, 0]).spec)[0], e.market.searches), (40, 3));
    }

    #[test]
    fn a_seller_of_both_kinds_does_not_hide_the_price_of_an_equal_stone() {
        let values = [60, 0, 0, 0, 0];
        let both = Listing { values: properties(values), ..listing("weak0", 40.0, "exalted") };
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
        let unknown = vec![Listing { values: properties(values), ..listing("same", 1.0, "mirror") }];
        let mut e = engine([sellers("weak", 9, 3.0, [54, 0, 0, 0, 0]), unknown].concat());
        assert_eq!(price(&mut e, values).estimate.unknown_currency, 1);
    }

    #[test]
    fn one_seller_with_many_stones_does_not_set_the_price() {
        let values = [40, 20, 0, 0, 0];
        let bulk = vec![Listing { values: properties(values), ..listing("bulk", 5.0, "exalted") }; 60];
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
        assert_eq!((mins(&r.spec)[0], r.estimate.comparables.len(), e.market.searches), (44, 10, 3));

        let strict = Settings { widen_search: false, ..Default::default() };
        let r = engine(listings).price(&stone([60, 0, 0, 0, 0]), None, &strict).unwrap();
        assert_eq!((mins(&r.spec)[0], r.estimate.comparables.len()), (60, 1));
    }

    #[test]
    fn hand_picked_minimums_are_used_as_they_are() {
        let mut e = engine(sellers("s", 30, 20.0, [60, 40, 0, 0, 0]));
        let r = e.price(&stone([60, 40, 0, 0, 0]), Some(&properties([33, 0, 0, 0, 0])), &Settings::default()).unwrap();
        assert_eq!((mins(&r.spec), e.market.searches), ([33, 0, 0, 0, 0], 1));
        assert_eq!((r.estimate.confidence, r.estimate.from_weaker), (Confidence::High, false));

        // Lower limits do not make the stone itself worse.
        let mut e = engine(sellers("s", 30, 20.0, [40, 0, 0, 0, 0]));
        let r = e.price(&stone([60, 40, 0, 0, 0]), Some(&properties([33, 0, 0, 0, 0])), &Settings::default()).unwrap();
        assert_eq!(
            (r.own.as_slice(), r.estimate.confidence, r.estimate.from_weaker),
            (&properties([60, 0, 0, 0, 0])[..1], Confidence::Medium, true)
        );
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
