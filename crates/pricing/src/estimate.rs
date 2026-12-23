//! What the listings found say about the price.

use item::Measure;
use settings::{PriceCurrency, PriceTarget, Settings};
use std::collections::HashSet;
use std::sync::Arc;
use trade::{Listing, Rates};

/// This many different sellers make a sufficient sample.
pub(super) const ENOUGH: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    None,
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug)]
pub struct Comparable {
    pub listing: Arc<Listing>,
    pub ex: f64,
    /// A suspiciously cheap listing that is left out of the price.
    pub outlier: bool,
    /// Something that counts is worse than in the priced item, or missing.
    pub weaker: bool,
}

#[derive(Clone, Debug)]
pub struct Price {
    /// The price to list the item for: a whole number and a currency.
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
    /// The price is that of weaker items, so this one is probably worth more.
    pub from_weaker: bool,
    /// The cheapest item that is not worse than the priced one: nobody would pay more than this.
    pub cheapest_equal: Option<f64>,
}

impl Estimate {
    /// Sellers whose listings the price can be based on.
    pub(super) fn usable(&self) -> usize {
        self.comparables.iter().filter(|c| !c.outlier).count()
    }

    /// Whether more listings would hardly change the price. A sample with a big jump inside may
    /// contain bait that only a longer list reveals.
    pub(super) fn is_settled(&self, sample: usize) -> bool {
        let scattered = self.price.as_ref().is_some_and(|p| p.high > p.low * 4.0);
        self.usable() >= sample && (!scattered || self.comparables.len() >= sample * 2)
    }
}

/// Whether a listing is worse than the item in something that counts.
fn is_weaker(listing: &Listing, own: &[(Measure, i32)]) -> bool {
    own.iter().any(|(measure, own)| !listing.value(*measure).is_some_and(|value| measure.is_within(value, *own)))
}

/// `own` tells which listings are weaker than the item, and `stage` is the number of the step of
/// `QuerySpec::steps`: every step after the first, which is 0, lets in weaker ones. A search with
/// limits chosen by hand is number 0 as well, but it may find weaker ones too.
pub fn estimate(listings: &[Arc<Listing>], own: &[(Measure, i32)], rates: &Rates, settings: &Settings, stage: usize) -> Estimate {
    let account = settings.account.trim();
    let mut unknown_currency = 0;
    let mut found: Vec<(f64, &Arc<Listing>)> = Vec::with_capacity(listings.len());
    for listing in listings.iter().filter(|l| l.amount > 0.0 && !is_own(&l.seller, account)) {
        match rates.get(&listing.currency) {
            Some(rate) => found.push((listing.amount * rate, listing)),
            None => unknown_currency += 1,
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The same seller may have a cheaper weaker one, so these are remembered before the reduction.
    let equal: Vec<f64> = found.iter().filter(|(_, l)| !is_weaker(l, own)).map(|(ex, _)| *ex).collect();
    let mut sellers = HashSet::with_capacity(found.len());
    found.retain(|(_, l)| sellers.insert(l.seller.as_str())); // only the cheapest listing of each seller
    let comparable = |(ex, l): (f64, &Arc<Listing>)| Comparable { listing: l.clone(), ex, outlier: false, weaker: is_weaker(l, own) };
    let mut found: Vec<Comparable> = found.into_iter().map(comparable).collect();

    let skip = if settings.skip_bait { bait_count(&found) } else { 0 };
    found[..skip].iter_mut().for_each(|c| c.outlier = true);
    let sample = settings.sample as usize;
    let used = &found[skip..found.len().min(skip + sample)];
    let price = suggest(used, rates, settings);
    let cheapest_equal = used.first().and_then(|cheapest| equal.into_iter().find(|ex| *ex >= cheapest.ex));
    let any_weaker = used.iter().any(|c| c.weaker);
    // If one that is not worse is for sale at the same price, this one is not worth more.
    let from_weaker = any_weaker && !cheapest_equal.is_some_and(|ex| ex <= target(used, settings));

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
    Estimate { comparables: found, price, confidence, unknown_currency, from_weaker, cheapest_equal }
}

/// One or two listings after which the price more than doubles are usually a mistake or bait.
/// Three may well be a real cheap group, so for them the jump has to be fourfold.
fn bait_count(sorted: &[Comparable]) -> usize {
    let most = (sorted.len() / 3).min(sorted.len().saturating_sub(4)).min(3);
    (1..=most).rev().find(|&i| sorted[i].ex > sorted[i - 1].ex * if i > 2 { 4.0 } else { 2.0 }).unwrap_or(0)
}

/// The value the listings give the item, before the undercut and the rounding.
fn target(used: &[Comparable], settings: &Settings) -> f64 {
    match settings.price_target {
        PriceTarget::Quick => quantile(used, 0.0),
        PriceTarget::Balanced => quantile(used, 0.5),
        PriceTarget::Patient => quantile(used, 0.75),
    }
}

fn suggest(used: &[Comparable], rates: &Rates, settings: &Settings) -> Option<Price> {
    let (low, high) = (used.first()?.ex, used.last()?.ex);
    let common = used
        .iter()
        .map(|c| c.listing.currency.as_str())
        .max_by_key(|currency| used.iter().filter(|c| c.listing.currency == *currency).count())?;
    let preferred = if settings.price_currency == PriceCurrency::Auto { common } else { settings.price_currency.id() };
    let wanted = target(used, settings) * (100 - settings.undercut) as f64 / 100.0;
    // Rounding to the nearest number would take a small undercut back.
    let round = if settings.undercut > 0 { |units: f64| (units + 1e-6).floor() } else { f64::round };
    let (amount, currency) = round_price(wanted, [preferred, common, "divine", "chaos"], rates, round);
    Some(Price { amount, ex: amount as f64 * rates.get(&currency).unwrap_or(1.0), currency, low, high })
}

/// Between two listings the value is interpolated, so 0.5 is the usual median.
fn quantile(sorted: &[Comparable], q: f64) -> f64 {
    let position = (sorted.len() - 1) as f64 * q;
    let (low, high) = (sorted[position.floor() as usize].ex, sorted[position.ceil() as usize].ex);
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

/// `account` may be either `name#1234` or just `name`, in letters of any size.
fn is_own(seller: &str, account: &str) -> bool {
    let small = |name: &str| name.chars().flat_map(char::to_lowercase).eq(account.chars().flat_map(char::to_lowercase));
    !account.is_empty() && (small(seller) || seller.split('#').next().is_some_and(small))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{listing, rates};
    use super::*;

    fn ex_prices(prices: &[f64]) -> Vec<Listing> {
        prices.iter().enumerate().map(|(i, p)| listing(&format!("s{i}"), *p, "exalted")).collect()
    }

    fn estimate_with(listings: &[Listing], settings: &Settings, stage: usize) -> Estimate {
        let listings: Vec<Arc<Listing>> = listings.iter().cloned().map(Arc::new).collect();
        estimate(&listings, &[], &rates(), settings, stage)
    }

    fn estimate_ex(prices: &[f64]) -> Estimate {
        estimate_with(&ex_prices(prices), &Settings::default(), 0)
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
        // Those who ask for Divine Orbs may be cheaper.
        let listings: Vec<_> = ex_prices(&[10.0; 5]).into_iter().map(Arc::new).collect();
        assert_eq!(estimate(&listings, &[], &Rates::default(), &Settings::default(), 0).confidence, Confidence::Low);
    }
}
