//! What the listings found say about the price.

use item::Measure;
use settings::{PriceCurrency, PriceTarget, Settings};
use std::collections::HashSet;
use std::sync::Arc;
use trade::{Listing, Rates};

/// This many different sellers make a sufficient sample.
pub(super) const ENOUGH: usize = 5;
/// One click buys a listing with an instant buyout. When nobody has made it for this many seconds, nobody pays
/// that much.
const UNSOLD_AFTER: i64 = 2 * 24 * 3600;
/// What is asked instead of such a price.
const BELOW_UNSOLD: f64 = 0.9;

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
}

impl Comparable {
    /// For how many days nobody had bought it when it was seen, although it is not worse than the priced item. `None`: it
    /// is weaker, or it had been for sale for too short a time, or only its seller can sell it and may not be answering.
    pub fn unsold_days(&self, seen_at: i64) -> Option<i64> {
        let age = seen_at - self.listing.indexed.filter(|_| self.listing.instant && !self.weaker)?;
        (age >= UNSOLD_AFTER).then_some(age / (24 * 3600))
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
        let Some(exact) = self.exact else { return self.amount.to_string() };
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

    /// The note that lists an item for this price in a stash tab.
    pub fn note(&self) -> String {
        format!("~b/o {} {}", self.amount, self.currency)
    }
}

#[derive(Clone, Debug, Default)]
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
    /// The price would be higher, but one that is not worse is for sale at this one, in Exalted Orbs, and nobody has
    /// bought it for so many days.
    pub unsold: Option<(f64, i64)>,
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

    let (skip, is_doubtful) = if settings.skip_bait { bait_count(&found, seen_at) } else { (0, false) };
    found[..skip].iter_mut().for_each(|c| c.outlier = true);
    let sample = settings.sample as usize;
    let used = &found[skip..found.len().min(skip + sample)];
    let wanted = target(used, settings);
    let unsold = used.iter().find_map(|c| Some((c.ex, c.unsold_days(seen_at)?)));
    let unsold = unsold.filter(|(ex, _)| wanted.is_some_and(|wanted| wanted > ex * BELOW_UNSOLD));
    // One of many who ask the same may still be waiting while the others sell.
    let most_wait = |ex: f64| {
        let same = used.iter().filter(|c| c.ex == ex);
        same.clone().filter(|c| c.unsold_days(seen_at).is_some()).count() * 2 > same.count()
    };
    let (value, round) = match unsold {
        Some((ex, _)) => (Some(ex * BELOW_UNSOLD), if most_wait(ex) { Round::Below(ex) } else { Round::UpTo(ex) }),
        None => (wanted, Round::Nearest),
    };
    let price = value.and_then(|value| suggest(used, value, round, rates, settings));
    let cheapest_equal = used.first().and_then(|cheapest| equal.into_iter().find(|ex| *ex >= cheapest.ex));
    let any_weaker = used.iter().any(|c| c.weaker);
    // If one that is not worse is for sale at the same price, this one is not worth more.
    let from_weaker = any_weaker && unsold.is_none() && !cheapest_equal.zip(wanted).is_some_and(|(ex, wanted)| ex <= wanted);

    let confidence = match &price {
        None => Confidence::None,
        Some(p) => {
            let spread = p.high / p.low;
            let blind = unknown_currency > used.len() || rates.get("divine").is_none();
            if used.len() < sample.min(ENOUGH) || stage >= 2 || spread > 4.0 || blind || is_doubtful {
                Confidence::Low
            } else if !any_weaker && spread <= 1.75 && skip < 3 && unsold.is_none() {
                Confidence::High
            } else {
                Confidence::Medium
            }
        }
    };
    Estimate { comparables: found, price, confidence, unknown_currency, from_weaker, cheapest_equal, unsold }
}

/// One or two listings after which the price more than doubles are usually a mistake or bait.
/// Three may well be a real cheap group, so for them the jump has to be fourfold.
/// What anybody could have bought for days is neither. But it may be bad in a way that nobody here knows about, so the
/// second answer tells whether that is the only reason to keep one.
fn bait_count(sorted: &[Comparable], seen_at: i64) -> (usize, bool) {
    let most = (sorted.len() / 3).min(sorted.len().saturating_sub(4)).min(3);
    let count = |most: usize| (1..=most).rev().find(|&i| sorted[i].ex > sorted[i - 1].ex * if i > 2 { 4.0 } else { 2.0 }).unwrap_or(0);
    let waiting = sorted.iter().position(|c| c.unsold_days(seen_at).is_some()).unwrap_or(sorted.len());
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

fn suggest(used: &[Comparable], value: f64, round: Round, rates: &Rates, settings: &Settings) -> Option<Price> {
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
    let (amount, currency) = round_price(wanted, [preferred, common, "divine", "chaos"], rates, round);
    Some(Price { amount, exact: None, ex: amount as f64 * rates.get(&currency).unwrap_or(1.0), currency, low, high })
}

/// Between two listings the value is interpolated, so 0.5 is the usual median.
fn quantile(sorted: &[Comparable], q: f64) -> f64 {
    let position = (sorted.len() - 1) as f64 * q;
    let (low, high) = (sorted[position.floor() as usize].ex, sorted[position.ceil() as usize].ex);
    low + (high - low) * position.fract()
}

/// A price in the game is a whole number, so pick a currency in which rounding does not distort it.
fn round_price(ex: f64, currencies: [&str; 4], rates: &Rates, round: Round) -> (u32, String) {
    let down = |units: f64| (units + 1e-6).floor();
    for currency in currencies {
        let Some(rate) = rates.get(currency) else { continue };
        let units = ex / rate;
        // Down is lower than what others ask in any case, but it may take another tenth.
        let (ways, asked) = match round {
            Round::Nearest => (&[(units.round(), 0.1)][..], f64::INFINITY),
            Round::Below(asked) | Round::UpTo(asked) => (&[(down(units), 0.05), (units.round(), 0.1)][..], asked - 1e-6),
        };
        let fits = |(whole, error): &&(f64, f64)| *whole >= 1.0 && (whole - units).abs() / units <= *error && whole * rate < asked;
        if let Some((whole, _)) = ways.iter().find(fits) {
            return (*whole as u32, currency.to_string());
        }
    }
    let whole = match round {
        Round::Nearest => ex.round(),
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

    /// Listings at these prices, and for how many days they have been there.
    fn listed(prices: &[(f64, i64)]) -> Vec<Listing> {
        let aged = |(listing, (_, days)): (Listing, &(f64, i64))| Listing { indexed: Some(unix_now() - days * 24 * 3600 - 60), ..listing };
        ex_prices(&prices.iter().map(|(ex, _)| *ex).collect::<Vec<_>>()).into_iter().zip(prices).map(aged).collect()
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
        let round = |ex, currency| round_price(ex, [currency, currency, "divine", "chaos"], &rates(), Round::Nearest);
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
        // Nobody buys them, so a tenth less. It stays in the same currency wherever one of its numbers is near.
        let asked = [6, 7, 10, 11, 12, 13, 20];
        assert_eq!(asked.map(|divine| price(divine, 0, 5).note()), [5, 6, 9, 10, 11, 12, 18].map(|n| format!("~b/o {n} divine")));
        assert_eq!(price(2, 0, 5).note(), "~b/o 49 chaos");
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
            (e.price.unwrap().amount, e.confidence, e.unsold.map(|(ex, days)| (ex as i32, days)))
        };
        assert_eq!(of(&aged(&[0, 1, 1, 0, 1])), (22, Confidence::High, None));
        // The cheapest of those that hang tells it.
        assert_eq!(of(&aged(&[0, 5, 0, 9, 0])), (18, Confidence::Medium, Some((21, 5))));
        assert_eq!(of(&aged(&[3, 0, 0, 0, 0])), (18, Confidence::Medium, Some((20, 3))));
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

    #[test]
    fn one_old_listing_does_not_halve_a_small_price() {
        let of = |prices: &[(f64, i64)]| {
            let e = estimate_with(&listed(prices), &Settings::default(), 0);
            assert!(e.unsold.is_some() && e.confidence == Confidence::Medium, "{prices:?}");
            e.price.unwrap().amount
        };
        let same = |ex: f64, old: usize| of(&[0, 1, 2, 3, 4].map(|i| (ex, if i < old { 2 } else { 0 })));
        assert_eq!([2.0, 3.0, 4.0, 5.0].map(|ex| same(ex, 1)), [2, 3, 4, 5]);
        assert_eq!([2.0, 3.0, 4.0, 5.0].map(|ex| same(ex, 5)), [1, 2, 3, 4]);
        assert_eq!((same(3.0, 2), same(3.0, 3)), (3, 2), "most of them");
        // Where a tenth is about a whole number, one is enough.
        assert_eq!([6.0, 10.0, 11.0, 13.0, 20.0].map(|ex| same(ex, 1)), [5, 9, 10, 12, 18]);
        // Nobody else asks so little, and still nobody buys it.
        assert_eq!(of(&[(3.0, 2), (5.0, 0), (5.0, 0), (6.0, 0), (6.0, 0)]), 2);
    }

    #[test]
    fn what_nobody_buys_is_not_bait() {
        let of = |listings: &[Listing]| {
            let e = estimate_with(listings, &Settings::default(), 0);
            let baits = e.comparables.iter().filter(|c| c.outlier).count();
            (baits, e.price.unwrap().amount, e.confidence, e.unsold.map(|(ex, days)| (ex as i32, days)))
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
            (e.price.unwrap().amount, e.from_weaker, e.unsold.is_some())
        };
        assert_eq!((of(10), of(20)), ((20, true, false), (18, false, true)));
    }
}
