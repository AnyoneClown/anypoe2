//! Prices an item: asks the market as little as possible and remembers what it has answered.
//!
//! The engine itself sends nothing and waits for nothing. It works with what it knows, and tells what is
//! missing. Whoever uses it asks the market, passes the answer on and tries again. So the questions about
//! many items can be on their way at the same time.

use super::estimate::{estimate, quote, Estimate, CHAOS_ON_TRADE, ENOUGH};
use super::query::{steps, QuerySpec, Shown};
use super::question::{Answer, Question};
use super::stack::Stack;
use item::{Item, Limits, Measure};
use settings::{ListedWithin, ListingStatus, Settings};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trade::{search_page_url, unix_now, Listing, Rates, SearchResult, TradeError, MOST_COUNTED};

/// This many sellers of items that are not worse tell more than any number of weaker ones. Items with
/// modifiers of their own differ so much that a few of the closest weaker ones are enough too.
const FEW: usize = 3;
/// Found listings are considered current for this long.
pub const CACHE_TIME: Duration = Duration::from_secs(600);
/// A search this old may have been forgotten by trade.
const MAY_BE_FORGOTTEN: Duration = Duration::from_secs(5);
const PAGE: usize = 10;
/// The most listings to download from one search.
const MAX_FETCHED: usize = 40;
/// So many sellers are shown of what the player has chosen, whatever the settings say about the price.
const QUOTED: usize = 20;
/// Whether something for this many Exalted Orbs is for sale for even less is not worth another search.
const CHEAP: u32 = 2;
/// After a search that has found too many, so many others may ask for what is cheaper.
const MOST_BELOW: usize = 2;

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
    /// Only for what is exchanged in the game: its name on trade, and what is known about the stack.
    pub stack: Option<(&'static str, Stack)>,
    /// How many of them the price is for. The sellers ask for one, however many they have.
    pub count: u32,
    /// When the listings were found, in Unix time: this lives longer than the program. An answer from the cache is
    /// older than the question.
    pub found_at: i64,
}

impl PriceResult {
    /// How many modifiers of the priced tablet matter, and how many of these the listings have to have.
    pub fn mods(&self) -> (usize, usize) {
        (self.own.iter().filter(|(measure, _)| measure.is_modifier()).count(), self.spec.needed_mods())
    }

    /// The price from listings that were found before the program was started. Its search is worked out again, because
    /// the same item and the same settings lead to the same one.
    pub fn restored(item: &Item, custom: Option<&[(Measure, i32)]>, found: Found, rates: &Rates, settings: &Settings) -> Self {
        let Found { listings, stage, total, found_at } = found;
        let mut steps = steps(item, custom, settings);
        let own = compared(item, &steps[0]);
        let spec = steps.swap_remove(stage.min(steps.len() - 1));
        let count = item.count();
        let estimate = judge(&spec, &listings, &own, rates, settings, stage, found_at).times(count);
        // Nobody has kept whether it came from a search for what is cheaper, so then only this is shown.
        let url = link(&spec, settings, &estimate, total.is_none() || is_too_many(total));
        Self { url, estimate, spec, own, total, stage, listings, stack: None, count, found_at }
    }

    /// The same listings under other price settings: needs no requests.
    pub fn estimate_again(&mut self, rates: &Rates, settings: &Settings) {
        if !self.estimate_stack(rates, settings) {
            self.estimate = judge(&self.spec, &self.listings, &self.own, rates, settings, self.stage, self.found_at).times(self.count);
        }
    }
}

/// What these listings say about the price. Where the player has chosen what they have in common, nobody knows how much
/// the rest is worth, so then it is only told what they ask.
fn judge(
    spec: &QuerySpec,
    listings: &[Arc<Listing>],
    own: &[(Measure, i32)],
    rates: &Rates,
    settings: &Settings,
    stage: usize,
    found_at: i64,
) -> Estimate {
    if spec.is_chosen() {
        quote(listings, rates, settings)
    } else {
        estimate(listings, own, rates, settings, stage, found_at)
    }
}

/// The part of a `PriceResult` that nobody can work out again.
pub struct Found {
    pub listings: Vec<Arc<Listing>>,
    pub stage: usize,
    pub total: Option<u64>,
    pub found_at: i64,
}

/// What an item needs in order not to be weaker than this one. Limits chosen by hand tell what counts, but not how
/// good the item itself is.
fn compared(item: &Item, strict: &QuerySpec) -> Limits {
    item.measures().into_iter().filter(|(measure, _)| strict.limit(*measure).is_some()).collect()
}

/// Trade has found too many to show the cheapest of them.
fn is_too_many(total: Option<u64>) -> bool {
    total.is_some_and(|total| total >= MOST_COUNTED)
}

/// The page of trade that shows what the price is based on. `are_too_many`: without a limit it would show others.
fn link(spec: &QuerySpec, settings: &Settings, estimate: &Estimate, are_too_many: bool) -> String {
    let is_chosen = spec.is_chosen();
    // What the player has chosen is shown with all its prices, and what they pay with may be chosen too.
    let limit = if is_chosen { estimate.price.as_ref().map(|price| price.high) } else { estimate.middle(settings.sample as usize) };
    let limit = limit.filter(|_| are_too_many && !spec.has_currency());
    let shown = Shown { one_per_seller: is_chosen, up_to: limit.map(|ex| ex.ceil() as u32) };
    search_page_url(&settings.league, &spec.to_json(settings, shown))
}

/// The price depends on something that is not known yet.
#[derive(Debug)]
pub struct Unfinished {
    /// What the market has to be asked. `None`: only the rates of the currencies are missing.
    pub question: Option<Question>,
    /// What the steps that did finish have found.
    pub so_far: Option<Box<PriceResult>>,
}

/// One seller has put up so many items that the others are not visible behind them.
fn is_flooded(listings: &[Arc<Listing>]) -> bool {
    let sellers: HashSet<&str> = listings.iter().map(|l| l.seller.as_str()).collect();
    listings.len() >= PAGE && sellers.len() * 4 <= listings.len()
}

struct Cached {
    /// Tells it from every other search.
    number: u64,
    spec: QuerySpec,
    shown: Shown,
    search: SearchResult,
    listings: Vec<Arc<Listing>>,
    fetched: usize,
    at: Instant,
    found_at: i64,
    /// Asked for once more, because trade had forgotten the first one.
    repeated: bool,
}

impl Cached {
    fn suitable(&self, spec: &QuerySpec) -> Vec<Arc<Listing>> {
        self.listings.iter().filter(|l| spec.matches(l)).cloned().collect()
    }

    /// The listings that have not been downloaded yet.
    fn left(&self) -> &[String] {
        &self.search.ids[self.fetched..]
    }

    fn next_page(&self) -> Question {
        let left = self.left();
        Question::Page { search_id: self.search.id.clone(), ids: left[..left.len().min(PAGE)].to_vec(), number: self.number }
    }

    /// All listings the search has found are here, so a narrower one cannot find anything else.
    fn is_complete(&self) -> bool {
        !self.shown.one_per_seller && self.fetched == self.search.ids.len() && self.search.total <= self.fetched as u64
    }

    /// What this narrower search would find may be here already. With one listing per seller it may not:
    /// a cheaper unsuitable listing may hide a suitable one. And of too many these are not the cheapest.
    fn includes(&self, spec: &QuerySpec) -> bool {
        let is_cheapest = !is_too_many(Some(self.search.total)) || self.shown.up_to.is_some_and(|most| most <= CHEAP);
        !self.shown.one_per_seller && is_cheapest && self.spec.covers(spec)
    }
}

/// Everything one item is priced with.
#[derive(Clone, Copy)]
struct Job<'a> {
    settings: &'a Settings,
    rates: Option<&'a Rates>,
    /// What an item needs in order not to be weaker than the priced one.
    own: &'a [(Measure, i32)],
    /// The listings of such items, when there are too few of them. A wider search shows the
    /// cheapest first, so it may not reach them.
    equal: &'a [Arc<Listing>],
    /// How many of them the price is for.
    count: u32,
}

/// The league and the kind of listings that are searched for.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    pub(super) league: String,
    kind: (ListingStatus, ListedWithin),
}

impl Context {
    fn new(settings: &Settings) -> Self {
        Self { league: settings.league.clone(), kind: (settings.listing_status, settings.listed_within) }
    }
}

/// Everything the market has told so far.
#[derive(Default)]
pub struct Engine {
    cache: Vec<Cached>,
    /// What the cache was collected for.
    context: Option<Context>,
    /// Searches that trade has forgotten. They are asked for once more, but not for ever.
    forgotten: Vec<QuerySpec>,
    last_number: u64,
}

impl Engine {
    /// `custom` are limits chosen by hand; they are used as they are, without widening. Without `rates`
    /// nothing can be concluded from what the market answers, but the first questions do not depend on them.
    ///
    /// Everything already found stays in the cache, so after every answer the same call continues from
    /// where it stopped.
    pub fn price(
        &mut self,
        item: &Item,
        custom: Option<&[(Measure, i32)]>,
        settings: &Settings,
        rates: Option<&Rates>,
    ) -> Result<PriceResult, Unfinished> {
        let context = Context::new(settings);
        if self.context.as_ref() != Some(&context) {
            self.cache.clear();
            self.forgotten.clear();
            self.context = Some(context);
        }
        self.cache.retain(|c| c.at.elapsed() < CACHE_TIME);

        let steps = steps(item, custom, settings);
        let own = compared(item, &steps[0]);
        let job = Job { settings, rates, own: &own, equal: &[], count: item.count() };
        let mut best = self.run(&steps[0], 0, job).map_err(|question| Unfinished { question, so_far: None })?;
        let sample = settings.sample as usize;
        if steps[0].is_unfiltered(settings) || best.estimate.usable() >= sample.min(FEW) {
            return Ok(best);
        }
        let equal = best.listings.clone();
        let job = Job { equal: &equal, ..job };
        for (stage, spec) in steps.iter().enumerate().skip(1) {
            match self.run(spec, stage, job) {
                Ok(result) if result.estimate.usable() > best.estimate.usable() => best = result,
                Ok(_) => {}
                Err(question) => return Err(Unfinished { question, so_far: Some(Box::new(best)) }),
            }
            if best.estimate.usable() >= sample.min(if item.has_own_modifiers() { FEW } else { ENOUGH }) {
                break;
            }
        }
        Ok(best)
    }

    /// What one step finds. Trade looks at some of too many only, and the others may be far cheaper: a common waystone
    /// seemed to cost ten Exalted Orbs while thousands like it were for sale for one. So then it is asked again, for
    /// those that cost less than what it has shown.
    fn run(&self, spec: &QuerySpec, stage: usize, job: Job) -> Result<PriceResult, Option<Question>> {
        let mut result = self.cheapest(spec, None, stage, job)?;
        let total = result.total;
        // A limit would be in the currency the player has chosen, and nobody knows whether they are too many then.
        if spec.has_currency() {
            return Ok(result);
        }
        // The settings say how many sellers a price comes from, and from what the player has chosen comes none.
        let sample = if spec.is_chosen() { ENOUGH } else { job.settings.sample as usize };
        for _ in 0..MOST_BELOW {
            let middle = result.estimate.middle(sample).filter(|_| is_too_many(result.total));
            let Some(ex) = middle.filter(|ex| *ex > CHEAP as f64) else { break };
            // If only a few cost less, these count too.
            let known = result.listings;
            let less = ((ex * CHAOS_ON_TRADE).ceil() as u32 - 1).max(CHEAP);
            result = self.cheapest(spec, Some(less), stage, Job { equal: &known, ..job })?;
        }
        if is_too_many(total) {
            result.total = total;
            result.url = link(spec, job.settings, &result.estimate, true);
        }
        Ok(result)
    }

    /// The cheapest listings of a search, or if they are all of one seller, the cheapest of every seller.
    fn cheapest(&self, spec: &QuerySpec, up_to: Option<u32>, stage: usize, job: Job) -> Result<PriceResult, Option<Question>> {
        let [all, one_per_seller] = [false, true].map(|one_per_seller| Shown { one_per_seller, up_to });
        // The player wants to see many of them, and nobody has to conclude anything from who sells how much.
        if spec.is_chosen() {
            return Ok(self.sample(spec, one_per_seller, stage, job)?.0);
        }
        let known_flood = self.cache.iter().any(|c| c.shown == one_per_seller && c.spec == *spec);
        if !known_flood {
            let (result, flooded) = self.sample(spec, all, stage, job)?;
            if !flooded {
                return Ok(result);
            }
        }
        let mut result = self.sample(spec, one_per_seller, stage, job)?.0;
        // There may be too many of them, but not of their sellers.
        let of_all = self.cache.iter().find(|c| c.shown == all && c.spec == *spec).map(|c| c.search.total);
        result.total = result.total.max(of_all);
        Ok(result)
    }

    /// Collects listings until the sample is full. The flag tells that one seller has taken all
    /// the places and there are more listings behind them.
    fn sample(&self, spec: &QuerySpec, shown: Shown, stage: usize, job: Job) -> Result<(PriceResult, bool), Option<Question>> {
        let settings = job.settings;
        let known = self.cache.iter().find(|c| c.shown == shown && c.spec == *spec);
        let mut wider = self.cache.iter().filter(|c| c.includes(spec));
        let search = || Question::Search {
            query: spec.to_json(settings, shown),
            spec: Box::new(spec.clone()),
            shown,
            context: Context::new(settings),
        };
        let Some(rates) = job.rates else {
            // Only what is needed whatever the rates are.
            return Err(match known {
                None if wider.next().is_none() => Some(search()),
                Some(cached) if cached.fetched == 0 && !cached.left().is_empty() => Some(cached.next_page()),
                _ => None,
            });
        };
        // The equal ones from the strict search are not the cheapest here, so they do not count
        // when it is decided whether enough of the cheapest listings are known.
        let judge = |suitable: &[Arc<Listing>], found_at: i64| judge(spec, suitable, job.own, rates, settings, stage, found_at);
        let finish = |suitable: Vec<Arc<Listing>>, total: Option<u64>, found_at: i64, are_too_many: bool| {
            // Behind a full table the dearer ones would only look as if there was nothing in between.
            let is_full = spec.is_chosen() && judge(&suitable, found_at).usable() >= QUOTED;
            let new = job.equal.iter().filter(|l| !is_full && !suitable.contains(l)).cloned().collect::<Vec<_>>();
            let listings = [suitable, new].concat();
            let estimate = judge(&listings, found_at);
            PriceResult {
                spec: spec.clone(),
                own: job.own.to_vec(),
                url: link(spec, settings, &estimate, are_too_many),
                total,
                estimate: estimate.times(job.count),
                stage,
                listings,
                stack: None,
                count: job.count,
                found_at,
            }
        };
        let sample = if spec.is_chosen() { QUOTED } else { settings.sample as usize };

        let Some(cached) = known else {
            // Listings come cheapest first, so if there are enough suitable ones among those already
            // downloaded for a wider search, they are the cheapest suitable ones and no new search is
            // needed. Among fewer than these nobody can tell which one is bait, and a search of its own
            // would show more of them. One seller more than usual, because five of them give away only
            // one bait, and two would set the price.
            for c in wider {
                let suitable = c.suitable(spec);
                if judge(&suitable, c.found_at).is_settled(sample.max(ENOUGH + 1)) || c.is_complete() && c.shown == shown {
                    return Ok((finish(suitable, None, c.found_at, c.shown.up_to.is_some()), false));
                }
            }
            return Err(Some(search()));
        };
        let suitable = cached.suitable(spec);
        let found = judge(&suitable, cached.found_at);
        let more = !cached.left().is_empty();
        let flooded = !shown.one_per_seller && more && is_flooded(&suitable);
        if more && !found.is_settled(sample) && cached.fetched < MAX_FETCHED && !flooded {
            return Err(Some(cached.next_page()));
        }
        let short = found.usable() < sample;
        let total = Some(cached.search.total);
        Ok((finish(suitable, total, cached.found_at, is_too_many(total)), flooded && short))
    }

    /// Remembers what the market has answered.
    pub fn learn(&mut self, question: Question, answer: Answer) {
        match (question, answer) {
            // The player may have chosen another league since the question was asked.
            (Question::Search { spec, shown, context, .. }, Answer::Search(search)) if self.context.as_ref() == Some(&context) => {
                self.last_number += 1;
                let repeated = self.forgotten.contains(&spec);
                self.forgotten.retain(|forgotten| *forgotten != *spec);
                self.cache.push(Cached {
                    number: self.last_number,
                    spec: *spec,
                    shown,
                    search,
                    listings: Vec::new(),
                    fetched: 0,
                    at: Instant::now(),
                    found_at: unix_now(),
                    repeated,
                });
            }
            (Question::Page { number, ids, .. }, Answer::Page(listings)) => {
                if let Some(cached) = self.cache.iter_mut().find(|c| c.number == number) {
                    cached.listings.extend(listings.into_iter().map(Arc::new));
                    cached.fetched += ids.len();
                }
            }
            _ => {}
        }
    }

    /// The market did not answer. Returns whether there is no harm in it, and the item only has to be priced
    /// again: trade forgets searches after a while, so an old one may just need repeating.
    pub fn is_harmless(&mut self, question: &Question, error: &TradeError) -> bool {
        let (Question::Page { number, .. }, TradeError::Rejected(_)) = (question, error) else { return false };
        // It is not in the cache any more if it got too old in the meantime.
        let Some(index) = self.cache.iter().position(|c| c.number == *number) else { return true };
        let cached = self.cache.remove(index);
        let is_old = cached.fetched > 0 || cached.at.elapsed() >= MAY_BE_FORGOTTEN;
        if !is_old || cached.repeated {
            return false;
        }
        self.forgotten.push(cached.spec);
        true
    }

    /// Whether the answer to `asked` may answer `question` too, so that it is better to wait for it.
    pub fn may_answer(&self, asked: &Question, question: &Question) -> bool {
        match (asked, question) {
            (Question::Page { number, .. }, Question::Page { number: other, .. }) => number == other,
            (Question::Page { number, .. }, Question::Search { spec, .. }) => {
                self.cache.iter().any(|c| c.number == *number && c.includes(spec))
            }
            (Question::Search { context: old, .. }, Question::Search { context, .. }) if old != context => false,
            (Question::Search { spec: wider, shown, .. }, Question::Search { spec, shown: other, .. }) => {
                if shown.one_per_seller {
                    other == shown && wider == spec
                } else {
                    // What costs less is searched for because the other search was not enough.
                    (other.up_to.is_none() || other.up_to == shown.up_to) && wider.covers(spec)
                }
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
