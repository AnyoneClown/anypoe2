//! What the listings found say about the price.

use item::Measure;
use settings::{PriceCurrency, PriceTarget, Settings};
use std::collections::HashSet;
use std::sync::Arc;
use trade::{Listing, Rates};

/// This many different sellers make a sufficient sample.
pub(super) const ENOUGH: usize = 5;
/// One click buys a listing with an instant buyout, and the cheapest one is seen first. Whoever asks the same as those
/// who have been waiting for this many seconds is only one of many, and a little less is shown before all of them. In a
/// real shop, one of nine things listed for no less than two such sellers ask was sold within four hours, and nine of
/// the fourteen others. These are few things on one day, so the hours are a choice: two or six do about as well.
const PASSED_OVER: i64 = 4 * 3600;
/// So many sellers have to wait. One listing may be bad in a way that nobody here knows about.
const CROWD: usize = 2;
/// But one is enough when it has waited for this long.
const UNSOLD_AFTER: i64 = 2 * 24 * 3600;
/// Prices this close are the same one in different currencies.
const SAME: f64 = 0.97;
/// What is asked instead of the price of those who wait: enough to be shown before them. Trade puts the listings in
/// order by rates of its own: to it a Chaos Orb is worth up to four percent less than on the exchange, and a Divine Orb
/// at least a tenth more.
const BELOW_WAITING: f64 = 0.95;
/// What is left there of the value of a Chaos Orb.
pub(super) const CHAOS_ON_TRADE: f64 = 0.96;
/// Prices are whole numbers. Below this many Exalted Orbs one orb less is much more than that.
const SMALL: f64 = 7.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    #[default]
    None,
    Low,
    Medium,
    High,
}

impl Confidence {
    /// How sure a price is that comes from what was exchanged. For a listing there is more to say.
    pub fn word(self) -> &'static str {
        match self {
            Self::High => "Reliable",
            Self::Medium => "Approximate",
            Self::Low => "Rough guess",
            Self::None => "No price",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Comparable {
    pub listing: Arc<Listing>,
    pub ex: f64,
    /// A suspiciously cheap listing that is left out of the price.
    pub outlier: bool,
    /// Something that counts is worse than in the priced item, or missing.
    pub weaker: bool,
    /// How many such listings this one stands for: the same seller asks the same for each. Only where nothing was concluded.
    pub count: usize,
    /// The player sells it themselves.
    pub is_own: bool,
}

impl Comparable {
    /// For how many days nobody had bought it when it was seen, although it is not worse than the priced item. `None`: it
    /// is weaker, or it had been for sale for too short a time, or only its seller can sell it and may not be answering.
    pub fn unsold_days(&self, seen_at: i64) -> Option<i64> {
        self.waited(seen_at, UNSOLD_AFTER).map(|age| age / (24 * 3600))
    }

    /// The same in seconds, when it is at least so many.
    fn waited(&self, seen_at: i64, least: i64) -> Option<i64> {
        let age = seen_at - self.listing.indexed.filter(|_| self.listing.instant && !self.weaker)?;
        (age >= least).then_some(age)
    }
}

/// The price of those who wait in vain, because of which less is suggested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waiting {
    /// What they ask, in Exalted Orbs.
    pub ex: f64,
    /// For how many seconds the one that tells it had been for sale.
    pub seconds: i64,
}

impl Waiting {
    /// Whether it has been for sale for days.
    pub fn is_unsold(&self) -> bool {
        self.seconds >= UNSOLD_AFTER
    }
}

#[derive(Clone, Debug)]
pub struct Price {
    /// The price to list the item for: a whole number and a currency.
    pub amount: u32,
    /// The same as it is, for what is exchanged and not listed.
    pub exact: Option<f64>,
    pub currency: String,
    /// The same in Exalted Orbs, for sorting.
    pub ex: f64,
    /// The cheapest and the most expensive of the listings the price is based on, in Exalted Orbs.
    pub low: f64,
    pub high: f64,
}

impl Price {
    /// The number to show.
    pub fn text(&self) -> String {
        self.exact.map_or_else(|| self.amount.to_string(), digits)
    }

    /// The price of so many of them, if this is that of one.
    pub(super) fn times(self, count: u32) -> Self {
        let all = count.max(1) as f64;
        let amount = self.amount.saturating_mul(count.max(1));
        Self { amount, exact: self.exact.map(|exact| exact * all), ex: self.ex * all, low: self.low * all, high: self.high * all, ..self }
    }

    /// The other way round.
    pub(super) fn of_one(&self, count: u32) -> Self {
        let all = count.max(1) as f64;
        let amount = self.amount / count.max(1);
        let exact = self.exact.map(|exact| exact / all);
        Self { amount, exact, ex: self.ex / all, low: self.low / all, high: self.high / all, currency: self.currency.clone() }
    }

    /// The note that lists an item for this price in a stash tab.
    pub fn note(&self) -> String {
        format!("~b/o {} {}", self.amount, self.currency)
    }
}

/// As much of a number as anybody wants to read.
pub fn digits(exact: f64) -> String {
    let places = match exact {
        ..0.01 => return "<0.01".into(),
        ..10.0 => 2,
        ..100.0 => 1,
        _ => 0,
    };
    let text = format!("{exact:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}

#[derive(Clone, Debug, Default)]
pub struct Estimate {
    /// One listing per seller, cheapest first. A quote has them as trade does.
    pub comparables: Vec<Comparable>,
    pub price: Option<Price>,
    pub confidence: Confidence,
    /// How many listings were left out because the rate of their currency is unknown.
    pub unknown_currency: usize,
    /// How many are for sale by the player, and are left out for that.
    pub own_listings: usize,
    /// The price is that of weaker items, so this one is probably worth more.
    pub from_weaker: bool,
    /// The cheapest item that is not worse than the priced one: nobody would pay more than this.
    pub cheapest_equal: Option<f64>,
    /// The price would be higher, but items that are not worse are for sale at this one, and nobody buys them.
    pub waiting: Option<Waiting>,
    /// The price is only what the cheapest one asks, and nothing was worked out.
    pub is_quote: bool,
}

impl Estimate {
    /// The same for so many of them, while the sellers go on asking for one.
    pub(super) fn times(self, count: u32) -> Self {
        Self { price: self.price.map(|price| price.times(count)), ..self }
    }

    /// Sellers whose listings the price can be based on.
    pub(super) fn usable(&self) -> usize {
        self.comparables.iter().filter(|c| !c.outlier).count()
    }

    /// What the one in the middle of the sample asks, in Exalted Orbs.
    pub(super) fn middle(&self, sample: usize) -> Option<f64> {
        let used = self.comparables.iter().filter(|c| !c.outlier).take(sample);
        let place = used.clone().count() / 2;
        used.map(|c| c.ex).nth(place)
    }

    /// Whether more listings would hardly change the price. A sample with a big jump inside may
    /// contain bait that only a longer list reveals.
    pub(super) fn is_settled(&self, sample: usize) -> bool {
        let scattered = self.price.as_ref().is_some_and(|p| p.high > p.low * 4.0);
        self.usable() >= sample && (self.is_quote || !scattered || self.comparables.len() >= sample * 2)
    }
}

/// Whether a listing is worse than the item in something that counts.
fn is_weaker(listing: &Listing, own: &[(Measure, i32)]) -> bool {
    own.iter().any(|(measure, own)| !listing.value(*measure).is_some_and(|value| measure.is_within(value, *own)))
}

/// Everybody who sells something similar.
struct Sellers {
    /// The cheapest listing of each of them, cheapest first.
    found: Vec<Comparable>,
    /// What those ask whose item is not worse, in Exalted Orbs.
    equal: Vec<f64>,
    unknown_currency: usize,
    own_listings: usize,
}

fn sellers(listings: &[Arc<Listing>], own: &[(Measure, i32)], rates: &Rates, settings: &Settings) -> Sellers {
    let account = settings.account.trim();
    let (mut unknown_currency, mut own_listings) = (0, 0);
    let mut found: Vec<(f64, &Arc<Listing>)> = Vec::with_capacity(listings.len());
    for listing in listings.iter().filter(|l| l.amount > 0.0) {
        match rates.get(&listing.currency) {
            _ if is_own(&listing.seller, account) => own_listings += 1,
            Some(rate) => found.push((listing.amount * rate, listing)),
            None => unknown_currency += 1,
        }
    }
    // Trade sends those that ask the same in any order. The one that tells the most comes first.
    let telling = |l: &Listing| (is_weaker(l, own), !l.instant, l.indexed.unwrap_or(i64::MAX));
    found.sort_by(|(ex, a), (other, b)| ex.total_cmp(other).then_with(|| telling(a).cmp(&telling(b))));
    // The same seller may have a cheaper weaker one, so these are remembered before the reduction.
    let equal: Vec<f64> = found.iter().filter(|(_, l)| !is_weaker(l, own)).map(|(ex, _)| *ex).collect();
    let mut sellers = HashSet::with_capacity(found.len());
    found.retain(|(_, l)| sellers.insert(l.seller.as_str())); // only the cheapest listing of each seller
    let comparable = |(ex, l): (f64, &Arc<Listing>)| Comparable {
        listing: l.clone(),
        ex,
        outlier: false,
        weaker: is_weaker(l, own),
        count: 1,
        is_own: false,
    };
    Sellers { found: found.into_iter().map(comparable).collect(), equal, unknown_currency, own_listings }
}

/// What the sellers ask, in the order of trade, without any conclusion: what they sell has only that in common with the item
/// what the player has chosen. Whatever is for sale is shown, also for a currency without a rate and by the player.
pub(super) fn quote(listings: &[Arc<Listing>], rates: &Rates, settings: &Settings) -> Estimate {
    let account = settings.account.trim();
    let mut found: Vec<Comparable> = Vec::with_capacity(listings.len());
    for listing in listings.iter().filter(|l| l.amount > 0.0) {
        let last = found.len();
        // One who sells many things alike, or several in a row, takes one line.
        let is_same = |(i, other): &(usize, &mut Comparable)| {
            let other = &other.listing;
            let asks_same = other.currency == listing.currency && other.amount == listing.amount;
            other.seller == listing.seller && (asks_same || last - i <= 2)
        };
        if let Some((_, known)) = found.iter_mut().enumerate().find(is_same) {
            known.count += 1;
            continue;
        }
        let ex = rates.get(&listing.currency).map_or(0.0, |rate| listing.amount * rate);
        let is_own = is_own(&listing.seller, account);
        found.push(Comparable { listing: listing.clone(), ex, outlier: false, weaker: false, count: 1, is_own });
    }
    // The list tells one price, and that has to be known in Exalted Orbs.
    let others = || found.iter().filter(|c| !c.is_own && c.ex > 0.0);
    let high = others().map(|c| c.ex).fold(0.0, f64::max);
    let price = others().next().map(|first| {
        let Listing { amount, currency, .. } = &*first.listing;
        let exact = (amount.fract() != 0.0).then_some(*amount);
        Price { amount: amount.round().max(1.0) as u32, exact, currency: currency.clone(), ex: first.ex, low: first.ex, high }
    });
    let own_listings = found.iter().filter(|c| c.is_own).count();
    Estimate { comparables: found, price, own_listings, is_quote: true, ..Estimate::default() }
}

/// `own` tells which listings are weaker than the item, and `stage` is the number of the step of
/// `QuerySpec::steps`: every step after the first, which is 0, lets in weaker ones. A search with
/// limits chosen by hand is number 0 as well, but it may find weaker ones too. `seen_at`: when the listings were found, in
/// Unix time. Since then nobody has looked whether they are still there, so they do not get older.
pub fn estimate(
    listings: &[Arc<Listing>],
    own: &[(Measure, i32)],
    rates: &Rates,
    settings: &Settings,
    stage: usize,
    seen_at: i64,
) -> Estimate {
    let Sellers { mut found, equal, unknown_currency, own_listings } = sellers(listings, own, rates, settings);

    let (skip, is_doubtful) = if settings.skip_bait { bait_count(&found, seen_at) } else { (0, false) };
    found[..skip].iter_mut().for_each(|c| c.outlier = true);
    let sample = settings.sample as usize;
    let used = &found[skip..found.len().min(skip + sample)];
    let wanted = target(used, settings);
    let waiting = wanted.and_then(|wanted| {
        // The nearest whole number may be as much as they ask, or even more.
        let reaches = |ex: f64| suggest(used, wanted, Round::Nearest, None, rates, settings).is_some_and(|price| price.ex > ex - 1e-6);
        let waiting = waiting(&found[skip..], wanted, settings.price_target, seen_at);
        waiting.filter(|w| wanted > w.ex * BELOW_WAITING || reaches(w.ex)).map(|w| (w, wanted))
    });
    // One of many who ask the same may still be waiting while the others sell.
    let most_wait = |ex: f64| {
        let same = found[skip..].iter().filter(|c| c.ex == ex);
        same.clone().filter(|c| c.unsold_days(seen_at).is_some()).count() * 2 > same.count()
    };
    let (value, round) = match waiting {
        Some((Waiting { ex, .. }, wanted)) => {
            let below = if ex >= SMALL || most_wait(ex) { Round::Below } else { Round::UpTo };
            // The undercut is taken off the lower one of the two, or the rounding would take it back.
            (Some(wanted.min(ex * BELOW_WAITING)), below(if settings.undercut > 0 { ex.min(wanted) } else { ex }))
        }
        None => (wanted, Round::Nearest),
    };
    let waiting = waiting.map(|(w, _)| w);
    let theirs = waiting.and_then(|w| found.iter().find(|c| c.ex == w.ex)).map(|c| c.listing.currency.as_str());
    let is_unsold = waiting.is_some_and(|w| w.is_unsold());
    let price = value.and_then(|value| suggest(used, value, round, theirs, rates, settings));
    let cheapest_equal = used.first().and_then(|cheapest| equal.into_iter().find(|ex| *ex >= cheapest.ex));
    let any_weaker = used.iter().any(|c| c.weaker);
    // If one that is not worse is for sale at the same price, this one is not worth more.
    let from_weaker = any_weaker && !cheapest_equal.zip(wanted).is_some_and(|(ex, wanted)| ex <= wanted);

    let confidence = match &price {
        None => Confidence::None,
        Some(p) => {
            let spread = p.high / p.low;
            let blind = unknown_currency > used.len() || rates.get("divine").is_none();
            if used.len() < sample.min(ENOUGH) || stage >= 2 || spread > 4.0 || blind || is_doubtful {
                Confidence::Low
            } else if !any_weaker && spread <= 1.75 && skip < 3 && !is_unsold {
                Confidence::High
            } else {
                Confidence::Medium
            }
        }
    };
    let is_quote = false;
    Estimate { comparables: found, price, confidence, unknown_currency, own_listings, from_weaker, cheapest_equal, waiting, is_quote }
}

/// The cheapest price at which items that are not worse have been waiting in vain. Whoever wants to sell quickly
/// does not want to wait for as long as whoever is patient.
fn waiting(sorted: &[Comparable], wanted: f64, target: PriceTarget, seen_at: i64) -> Option<Waiting> {
    let patience = match target {
        PriceTarget::Quick => PASSED_OVER / 4,
        PriceTarget::Balanced => PASSED_OVER,
        PriceTarget::Patient => PASSED_OVER * 6,
    };
    let longer_than = |least: i64| sorted.iter().filter_map(move |c| Some(Waiting { ex: c.ex, seconds: c.waited(seen_at, least)? }));
    let (crowd, unsold) = (longer_than(patience).nth(CROWD - 1), longer_than(UNSOLD_AFTER).next());
    // It costs little to be shown before somebody who asks the same, so there one is enough, and half of the time.
    let same = longer_than(patience / 2).find(|w| w.ex >= wanted * SAME);
    // Of those who ask the same, the one who has waited for longer tells more.
    [unsold, crowd, same].into_iter().flatten().min_by(|a, b| a.ex.total_cmp(&b.ex).then(b.seconds.cmp(&a.seconds)))
}

/// One or two listings after which the price more than doubles are usually a mistake or bait.
/// Three may well be a real cheap group, so for them the jump has to be fourfold.
/// What anybody could have bought for hours is neither. But it may be bad in a way that nobody here knows about, so the
/// second answer tells whether that is the only reason to keep one.
fn bait_count(sorted: &[Comparable], seen_at: i64) -> (usize, bool) {
    let most = (sorted.len() / 3).min(sorted.len().saturating_sub(4)).min(3);
    let count = |most: usize| (1..=most).rev().find(|&i| sorted[i].ex > sorted[i - 1].ex * if i > 2 { 4.0 } else { 2.0 }).unwrap_or(0);
    let waiting = sorted.iter().position(|c| c.waited(seen_at, PASSED_OVER).is_some()).unwrap_or(sorted.len());
    (count(most.min(waiting)), count(most) > waiting)
}

/// The value the listings give the item, before the undercut and the rounding. `None` without any listings.
fn target(used: &[Comparable], settings: &Settings) -> Option<f64> {
    let share = match settings.price_target {
        PriceTarget::Quick => 0.0,
        PriceTarget::Balanced => 0.5,
        PriceTarget::Patient => 0.75,
    };
    (!used.is_empty()).then(|| quantile(used, share))
}

/// How a value becomes a whole number.
#[derive(Clone, Copy)]
enum Round {
    Nearest,
    /// The price has to be lower than this many Exalted Orbs, which others ask.
    Below(f64),
    /// The same. But a whole orb may be half of the price of a cheap item, so in Exalted Orbs it may be as much.
    UpTo(f64),
}

/// `theirs`: the currency of those who wait, when the price has to be lower because of them.
fn suggest(used: &[Comparable], value: f64, round: Round, theirs: Option<&str>, rates: &Rates, settings: &Settings) -> Option<Price> {
    let (low, high) = (used.first()?.ex, used.last()?.ex);
    let common = used
        .iter()
        .map(|c| c.listing.currency.as_str())
        .max_by_key(|currency| used.iter().filter(|c| c.listing.currency == *currency).count())?;
    let preferred = if settings.price_currency == PriceCurrency::Auto { common } else { settings.price_currency.id() };
    let wanted = value * (100 - settings.undercut) as f64 / 100.0;
    // Rounding to the nearest number would take a small undercut back.
    let round = match round {
        Round::Nearest if settings.undercut > 0 => Round::Below(value),
        Round::UpTo(asked) if settings.undercut > 0 => Round::Below(asked),
        round => round,
    };
    let (amount, currency) = round_price(wanted, [preferred, common, "divine", "chaos"], rates, round, theirs);
    Some(Price { amount, exact: None, ex: amount as f64 * rates.get(&currency).unwrap_or(1.0), currency, low, high })
}

/// Between two listings the value is interpolated, so 0.5 is the usual median.
fn quantile(sorted: &[Comparable], q: f64) -> f64 {
    let position = (sorted.len() - 1) as f64 * q;
    let (low, high) = (sorted[position.floor() as usize].ex, sorted[position.ceil() as usize].ex);
    low + (high - low) * position.fract()
}

/// A price in the game is a whole number, so pick a currency in which rounding does not distort it.
fn round_price(ex: f64, currencies: [&str; 4], rates: &Rates, round: Round, theirs: Option<&str>) -> (u32, String) {
    let down = |units: f64| (units + 1e-6).floor();
    // Trade puts a price in another currency where its own rates say, see `BELOW_WAITING`.
    let is_below = |price: f64, currency: &str, asked: f64| match (currency, theirs) {
        ("exalted", Some("chaos")) => price <= asked * CHAOS_ON_TRADE,
        _ => price < asked - 1e-6,
    };
    for currency in currencies {
        if currency == "divine" && theirs.is_some_and(|theirs| theirs != "divine") {
            continue; // it would be shown behind them
        }
        let Some(rate) = rates.get(currency) else { continue };
        let units = ex / rate;
        let (nearest, lower) = (units.round(), down(units));
        let (ways, asked) = match round {
            Round::Nearest => (&[(nearest, 0.1)][..], f64::INFINITY),
            // The nearest one may be what the others ask, or without them, what there was before the undercut.
            Round::Below(asked) | Round::UpTo(asked) if theirs.is_some() => (&[(nearest, 0.1), (lower, 0.06)][..], asked),
            Round::Below(asked) | Round::UpTo(asked) => (&[(lower, 0.05), (nearest, 0.1)][..], asked),
        };
        let fits = |(whole, error): &&(f64, f64)| {
            *whole >= 1.0 && (whole - units).abs() / units <= *error && is_below(whole * rate, currency, asked)
        };
        if let Some((whole, _)) = ways.iter().find(fits) {
            return (*whole as u32, currency.to_string());
        }
    }
    let whole = match round {
        Round::Nearest => ex.round(),
        Round::Below(asked) if theirs.is_some() && is_below(ex.round(), "exalted", asked) => ex.round(),
        Round::Below(_) => down(ex),
        Round::UpTo(asked) => ex.round().min(down(asked)),
    };
    (whole.max(1.0) as u32, "exalted".to_string())
}

/// `account` may be either `name#1234` or just `name`, in letters of any size.
fn is_own(seller: &str, account: &str) -> bool {
    let small = |name: &str| name.chars().flat_map(char::to_lowercase).eq(account.chars().flat_map(char::to_lowercase));
    !account.is_empty() && (small(seller) || seller.split('#').next().is_some_and(small))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{listing, rates};
    use super::*;
    use trade::unix_now;

    fn ex_prices(prices: &[f64]) -> Vec<Listing> {
        prices.iter().enumerate().map(|(i, p)| listing(&format!("s{i}"), *p, "exalted")).collect()
    }

    fn estimate_with(listings: &[Listing], settings: &Settings, stage: usize) -> Estimate {
        let listings: Vec<Arc<Listing>> = listings.iter().cloned().map(Arc::new).collect();
        estimate(&listings, &[], &rates(), settings, stage, unix_now())
    }

    fn estimate_ex(prices: &[f64]) -> Estimate {
        estimate_with(&ex_prices(prices), &Settings::default(), 0)
    }

    /// Listings at these prices, and for how many hours they have been there.
    fn listed_for_hours(prices: &[(f64, i64)]) -> Vec<Listing> {
        let aged = |(listing, (_, hours)): (Listing, &(f64, i64))| Listing { indexed: Some(unix_now() - hours * 3600 - 60), ..listing };
        ex_prices(&prices.iter().map(|(ex, _)| *ex).collect::<Vec<_>>()).into_iter().zip(prices).map(aged).collect()
    }

    /// The same in days.
    fn listed(prices: &[(f64, i64)]) -> Vec<Listing> {
        listed_for_hours(&prices.iter().map(|(ex, days)| (*ex, days * 24)).collect::<Vec<_>>())
    }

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
        let round = |ex, currency| round_price(ex, [currency, currency, "divine", "chaos"], &rates(), Round::Nearest, None);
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
    fn a_lower_price_is_close_to_the_value_and_below_what_is_asked() {
        let price = |divine: u32, undercut: i32, days: i64| {
            let one = |i| Listing { indexed: Some(unix_now() - days * 24 * 3600), ..listing(&format!("s{i}"), divine as f64, "divine") };
            estimate_with(&(0..5).map(one).collect::<Vec<_>>(), &Settings { undercut, ..Default::default() }, 0).price.unwrap()
        };
        for divine in 1..=30 {
            for undercut in 1..=30 {
                let (price, asked) = (price(divine, undercut, 0), (divine * 300) as f64);
                let error = price.ex / (asked * (100 - undercut) as f64 / 100.0);
                assert!((0.9..1.1).contains(&error) && price.ex < asked, "{divine} div and {undercut}%: {}", price.note());
            }
        }
        // Nobody buys them, so a little less. It stays in the same currency wherever one of its numbers is near.
        let asked = [10, 11, 12, 13, 20];
        assert_eq!(asked.map(|divine| price(divine, 0, 5).note()), [9, 10, 11, 12, 19].map(|n| format!("~b/o {n} divine")));
        assert_eq!([2, 6].map(|divine| price(divine, 0, 5).note()), ["~b/o 52 chaos", "~b/o 155 chaos"]);
    }

    #[test]
    fn few_or_scattered_listings_lower_confidence() {
        assert_eq!(estimate_ex(&[]).confidence, Confidence::None);
        assert_eq!(estimate_ex(&[10.0, 10.0]).confidence, Confidence::Low);
        assert_eq!(estimate_ex(&[10.0, 15.0, 20.0, 25.0, 30.0]).confidence, Confidence::Medium);
        assert_eq!(estimate_with(&ex_prices(&[10.0; 5]), &Settings::default(), 2).confidence, Confidence::Low);
        // Those who ask for Divine Orbs may be cheaper.
        let listings: Vec<_> = ex_prices(&[10.0; 5]).into_iter().map(Arc::new).collect();
        assert_eq!(estimate(&listings, &[], &Rates::default(), &Settings::default(), 0, unix_now()).confidence, Confidence::Low);
    }

    #[test]
    fn nobody_pays_what_has_been_asked_for_days() {
        let day = 24 * 3600;
        let aged = |days: &[i64]| -> Vec<Listing> {
            let ages = ex_prices(&[20.0, 21.0, 22.0, 23.0, 24.0]).into_iter().zip(days);
            ages.map(|(listing, days)| Listing { indexed: Some(unix_now() - days * day - 60), ..listing }).collect()
        };
        let of = |listings: &[Listing]| {
            let e = estimate_with(listings, &Settings::default(), 0);
            (e.price.unwrap().amount, e.confidence, e.waiting.map(|w| (w.ex as i32, w.seconds / (24 * 3600))))
        };
        // The cheapest of those that hang tells it.
        assert_eq!(of(&aged(&[0, 5, 0, 9, 0])), (20, Confidence::Medium, Some((21, 5))));
        assert_eq!(of(&aged(&[3, 0, 0, 0, 0])), (19, Confidence::Medium, Some((20, 3))));
        // What is asked for even more than the suggestion changes nothing.
        assert_eq!(of(&aged(&[0, 0, 0, 0, 0])), of(&ex_prices(&[20.0, 21.0, 22.0, 23.0, 24.0])));
        let dearer =
            [ex_prices(&[20.0, 20.0, 20.0, 20.0]), vec![Listing { indexed: Some(unix_now() - 9 * day), ..listing("z", 24.0, "exalted") }]];
        assert_eq!(of(&dearer.concat()), (20, Confidence::High, None));
        // Whoever sells in person may just not be there.
        let in_person: Vec<Listing> = aged(&[5; 5]).into_iter().map(|l| Listing { instant: false, ..l }).collect();
        assert_eq!(of(&in_person), (22, Confidence::High, None));
        // A small number goes down by a whole one, but never to nothing.
        for (asked, suggested) in [(3.0, 2), (1.0, 1)] {
            let old = ex_prices(&[asked; 5]).into_iter().map(|l| Listing { indexed: Some(unix_now() - 3 * day), ..l });
            assert_eq!(of(&old.collect::<Vec<_>>()).0, suggested);
        }
    }

    /// The price, what the others ask who have waited for hours, and how sure it is.
    fn beside(prices: &[(f64, i64)], settings: &Settings) -> (u32, Option<i32>, Confidence) {
        let e = estimate_with(&listed_for_hours(prices), settings, 0);
        (e.price.unwrap().amount, e.waiting.map(|w| w.ex as i32), e.confidence)
    }

    #[test]
    fn whoever_asks_as_much_as_a_crowd_that_waits_only_waits_with_it() {
        let balanced = |prices: &[(f64, i64)]| beside(prices, &Settings::default());
        let crowd = |hours: [i64; 6]| hours.map(|hours| (60.0, hours));
        assert_eq!(balanced(&crowd([0, 1, 1, 0, 1, 0])), (60, None, Confidence::High), "they have all come just before");
        assert_eq!(balanced(&crowd([0, 5, 0, 1, 4, 0])), (57, Some(60), Confidence::High));
        // It costs little to be shown before the only one who has waited, but his price does not tell what a cheaper one is worth.
        assert_eq!(balanced(&crowd([0, 0, 3, 0, 0, 0])), (57, Some(60), Confidence::High));
        assert_eq!(balanced(&[(50.0, 9), (60.0, 0), (60.0, 0), (60.0, 1), (62.0, 0)]), (60, None, Confidence::High));
        assert_eq!(balanced(&[(50.0, 9), (50.0, 5), (60.0, 0), (60.0, 1), (62.0, 0)]), (48, Some(50), Confidence::High));
        // What the others ask is known only from the listings beyond the five cheapest.
        assert_eq!(
            balanced(&[(50.0, 0), (55.0, 1), (60.0, 0), (60.0, 1), (60.0, 0), (60.0, 7), (61.0, 9)]),
            (57, Some(60), Confidence::High)
        );
        // A price that is lower anyway stays.
        assert_eq!(balanced(&[(50.0, 0), (50.0, 1), (50.0, 0), (60.0, 7), (60.0, 9)]), (50, None, Confidence::High));
        // A whole orb is too much of a small price.
        assert_eq!(balanced(&[(3.0, 9); 6]), (3, Some(3), Confidence::High));
    }

    /// The price note when these sellers ask so much and have waited for so many hours.
    fn note_beside(listed: &[(f64, &str, i64)], settings: &Settings) -> String {
        let aged = |(i, (amount, currency, hours)): (usize, &(f64, &str, i64))| Listing {
            indexed: Some(unix_now() - hours * 3600 - 60),
            ..listing(&format!("s{i}"), *amount, currency)
        };
        estimate_with(&listed.iter().enumerate().map(aged).collect::<Vec<_>>(), settings, 0).price.unwrap().note()
    }

    #[test]
    fn rounding_does_not_lead_back_to_those_who_wait() {
        let note = |listed: &[(f64, &str, i64)]| note_beside(listed, &Settings::default());
        // The middle is low enough, but as a whole number of Chaos Orbs it would be what the last two ask.
        let four = (4.0, "chaos", 0);
        assert_eq!(note(&[four, four, (50.0, "exalted", 0), (5.0, "chaos", 9), (5.0, "chaos", 72)]), "~b/o 50 exalted");
        assert_eq!(note(&[four, four, (50.0, "exalted", 0), (5.0, "chaos", 0), (5.0, "chaos", 0)]), "~b/o 5 chaos");
        assert_eq!(note(&[7.0, 7.0, 8.0, 8.0].map(|ex| (ex, "exalted", if ex > 7.5 { 72 } else { 0 }))), "~b/o 7 exalted");
        // It goes down no further than it has to.
        assert_eq!(note(&[(1.0, "chaos", 5); 5]), "~b/o 10 exalted");
        assert_eq!(note(&[(3.0, "chaos", 5); 5]), "~b/o 31 exalted");
        // Trade may count a Chaos Orb for a little less than it is exchanged for.
        assert_eq!(note(&[(1.0, "chaos", 5), (1.0, "chaos", 5), (12.0, "exalted", 0), (12.0, "exalted", 0)]), "~b/o 10 exalted");
        // It shows two Divine Orbs behind 56 Chaos Orbs, although they are exchanged for less.
        let two = (2.0, "divine", 0);
        assert_eq!(note(&[two, two, two, (56.0, "chaos", 5), (56.0, "chaos", 9)]), "~b/o 53 chaos");
    }

    #[test]
    fn beside_those_who_wait_the_currency_stays_the_one_that_was_asked() {
        // Two Chaos Orbs would be much less than these ask.
        let settings = Settings { price_currency: PriceCurrency::Divine, ..Default::default() };
        assert_eq!(note_beside(&[(25.0, "exalted", 5); 5], &settings), "~b/o 24 exalted");
    }

    #[test]
    fn it_does_not_matter_which_of_equal_listings_comes_first() {
        let aged = |hours: i64| Listing { indexed: Some(unix_now() - hours * 3600 - 60), ..listing("same", 60.0, "exalted") };
        let others = [1, 2, 3, 4].map(|i| listing(&format!("s{i}"), 60.0, "exalted"));
        let of = |same: [Listing; 2]| {
            let e = estimate_with(&[&same[..], &others].concat(), &Settings::default(), 0);
            (e.price.unwrap().amount, e.waiting.is_some())
        };
        assert_eq!(of([aged(0), aged(5)]), (57, true));
        assert_eq!(of([aged(5), aged(0)]), (57, true));
    }

    #[test]
    fn a_dearer_one_that_waits_does_not_take_the_undercut_back() {
        for undercut in [1, 2, 5, 10] {
            let settings = Settings { undercut, ..Default::default() };
            let of = |hours: i64| beside(&[(20.0, 0), (20.0, 0), (20.0, 0), (21.0, hours), (22.0, 0)], &settings).0;
            assert_eq!(of(3), of(0), "{undercut}%");
        }
    }

    #[test]
    fn the_longest_wait_of_those_who_ask_the_same_is_told() {
        let of = |hours: [i64; 5]| {
            let e = estimate_with(&listed_for_hours(&hours.map(|hours| (20.0, hours))), &Settings::default(), 0);
            (e.price.unwrap().amount, e.confidence, e.waiting.unwrap().is_unsold())
        };
        // Trade shows them in any order.
        assert_eq!(of([72, 5, 0, 0, 0]), (19, Confidence::Medium, true));
        assert_eq!(of([5, 72, 0, 0, 0]), of([72, 5, 0, 0, 0]));
        assert_eq!(of([5, 5, 72, 72, 72]), of([72, 5, 0, 0, 0]));
    }

    #[test]
    fn the_patient_wait_longer() {
        let of = |hours: i64| {
            let with = |price_target| beside(&[(60.0, hours); 6], &Settings { price_target, ..Default::default() }).0;
            [PriceTarget::Quick, PriceTarget::Balanced, PriceTarget::Patient].map(with)
        };
        assert_eq!([0, 1, 5, 25].map(of), [[60, 60, 60], [57, 60, 60], [57, 57, 60], [57, 57, 57]]);
    }

    /// This waystone was priced at 125 Exalted Orbs, and it was even called reliable.
    #[test]
    fn cheap_ones_that_wait_are_not_bait() {
        let hours = [(2.0, 1), (5.0, 5), (8.0, 17), (50.0, 32), (112.0, 16), (125.0, 14), (125.0, 0), (150.0, 11), (188.0, 4), (1160.0, 1)];
        assert_eq!(beside(&hours, &Settings::default()), (7, Some(8), Confidence::Low));
    }

    #[test]
    fn one_old_listing_does_not_halve_a_small_price() {
        let of = |prices: &[(f64, i64)]| {
            let e = estimate_with(&listed(prices), &Settings::default(), 0);
            assert!(e.waiting.is_some() && e.confidence == Confidence::Medium, "{prices:?}");
            e.price.unwrap().amount
        };
        let same = |ex: f64, old: usize| of(&[0, 1, 2, 3, 4].map(|i| (ex, if i < old { 2 } else { 0 })));
        assert_eq!([2.0, 3.0, 4.0, 5.0].map(|ex| same(ex, 1)), [2, 3, 4, 5]);
        assert_eq!([2.0, 3.0, 4.0, 5.0].map(|ex| same(ex, 5)), [1, 2, 3, 4]);
        assert_eq!((same(3.0, 2), same(3.0, 3)), (3, 2), "most of them");
        // Where a whole orb is not much, one is enough.
        assert_eq!([7.0, 10.0, 11.0, 13.0, 20.0].map(|ex| same(ex, 1)), [6, 9, 10, 12, 19]);
        // Nobody else asks so little, and still nobody buys it.
        assert_eq!(of(&[(3.0, 2), (5.0, 0), (5.0, 0), (6.0, 0), (6.0, 0)]), 2);
    }

    #[test]
    fn what_nobody_buys_is_not_bait() {
        let of = |listings: &[Listing]| {
            let e = estimate_with(listings, &Settings::default(), 0);
            let baits = e.comparables.iter().filter(|c| c.outlier).count();
            (baits, e.price.unwrap().amount, e.confidence, e.waiting.map(|w| (w.ex as i32, w.seconds / (24 * 3600))))
        };
        let fair = [(20.0, 0), (20.0, 0), (22.0, 0), (25.0, 0), (25.0, 0)];
        let with = |cheap: &[(f64, i64)]| listed(&[cheap, &fair].concat());
        assert_eq!(of(&with(&[(5.0, 0)])), (1, 22, Confidence::High, None));
        assert_eq!(of(&with(&[(5.0, 5)])), (0, 4, Confidence::Low, Some((5, 5))));
        assert_eq!(of(&with(&[(9.0, 2)])), (0, 8, Confidence::Low, Some((9, 2))), "nobody here knows what may be wrong with it");
        assert_eq!(of(&with(&[(11.0, 2)])), (0, 10, Confidence::Medium, Some((11, 2))), "too near to be bait");
        assert_eq!(of(&with(&[(5.0, 9), (6.0, 3)])), (0, 4, Confidence::Low, Some((5, 9))));
        // What is far cheaper than even that one is still bait, and what is not is none.
        assert_eq!(of(&with(&[(1.0, 0), (5.0, 3)])), (1, 4, Confidence::Low, Some((5, 3))));
        assert_eq!(of(&with(&[(4.0, 0), (5.0, 3)])), (0, 4, Confidence::Low, Some((5, 3))));
        // Whoever sells in person may just not be there.
        let mut in_person = with(&[(5.0, 5)]);
        in_person[0].instant = false;
        assert_eq!(of(&in_person), (1, 22, Confidence::High, None));
    }

    #[test]
    fn a_weaker_item_nobody_buys_says_nothing() {
        let own = [(Measure::Property(1), 20)];
        let of = |pack: i32| {
            let listing = |i: usize| Listing {
                indexed: Some(unix_now() - 9 * 24 * 3600),
                values: vec![(Measure::Property(1), pack)],
                ..listing(&format!("s{i}"), 20.0, "exalted")
            };
            let listings: Vec<_> = (0..5).map(listing).map(Arc::new).collect();
            let e = estimate(&listings, &own, &rates(), &Settings::default(), 1, unix_now());
            (e.price.unwrap().amount, e.from_weaker, e.waiting.is_some())
        };
        assert_eq!((of(10), of(20)), ((20, true, false), (19, false, true)));
    }
}
