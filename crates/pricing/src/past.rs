//! How the price of one thing of a stack has changed in the last seven days.

use super::estimate::Price;
use super::stack::{Stack, ENOUGH};
use super::PriceResult;
use settings::Settings;
use trade::{is_main, unix_now, Goods, History, Rates, Traded};

/// How many points a day has.
const A_DAY: usize = 6;
/// So many points in a row may be missing without a gap in the line.
const NO_GAP: usize = 2;

/// Every point is what one was worth at that time, and the last one is the price now. All of them are in the same
/// currency, and all come from what was paid in one and the same: with another one for every hour the line would jump.
#[derive(Clone, Debug, PartialEq)]
pub struct Past {
    /// By its name on trade.
    pub currency: String,
    /// `None`: too few were exchanged to tell.
    pub points: Vec<Option<f64>>,
}

impl PriceResult {
    /// `place` is that of the thing in the table of the goods. `None`: this is not a stack.
    pub fn past(&self, place: usize, history: &History, rates: &Rates, settings: &Settings) -> Option<Past> {
        let (name, stack) = self.stack.as_ref()?;
        Some(Past::of((name, place), stack, self.one(rates, settings), history, rates, unix_now()))
    }
}

impl Past {
    fn of((name, place): (&str, usize), stack: &Stack, one: Option<Price>, history: &History, rates: &Rates, time: i64) -> Self {
        // Before the league began there was nothing to exchange.
        let hours: Vec<Option<&(Rates, Goods)>> = history.hours(time).skip_while(Option::is_none).collect();
        let paid_in = stack.currency(rates).or_else(|| {
            let mut week = Traded::default();
            hours.iter().flatten().filter_map(|(_, goods)| goods.get(place)).for_each(|traded| week.merge(traded));
            Stack { traded: week, ..*stack }.currency(rates)
        });
        let currency = match one.as_ref().map_or("exalted", |one| &one.currency) {
            same if same != name => same,
            // Nobody wants to know how many Divine Orbs one Divine Orb is worth.
            "exalted" => "chaos",
            _ => "exalted",
        };
        let then = |(rates, goods): &(Rates, Goods)| {
            let ex = if is_main(name) {
                rates.get(name)?
            } else {
                let (each, _) = goods.get(place)?.pair(paid_in?).filter(|(_, amount)| *amount >= ENOUGH)?;
                each * rates.get(paid_in?)?
            };
            Some(ex / rates.get(currency)?)
        };
        let now = one.as_ref().and_then(|one| Some(one.ex / rates.get(currency)?));
        let points = hours.into_iter().map(|hour| hour.and_then(then)).chain([now]).collect();
        Self { currency: currency.into(), points }
    }

    fn known(&self) -> impl DoubleEndedIterator<Item = f64> + '_ {
        self.points.iter().copied().flatten()
    }

    /// There is something to see besides the price now.
    pub fn is_empty(&self) -> bool {
        self.points.iter().rev().skip(1).all(Option::is_none)
    }

    /// With so few points a change would only be luck.
    pub fn is_sparse(&self) -> bool {
        self.known().count() * 2 < self.points.len()
    }

    /// For how many days the first point is ago.
    pub fn days(&self) -> usize {
        let first = self.points.iter().position(Option::is_some).unwrap_or(0);
        (self.points.len() - first).saturating_sub(1).div_ceil(A_DAY).max(1)
    }

    /// The lowest price and the highest one.
    pub fn range(&self) -> (f64, f64) {
        self.known().fold((f64::MAX, 0.0), |(low, high), point| (low.min(point), high.max(point)))
    }

    /// By how much the price has risen since the first point, in percent.
    pub fn change(&self) -> Option<f64> {
        let now = self.points.last().copied().flatten()?;
        Some((now / self.known().next()? - 1.0) * 100.0)
    }

    /// The points without the small gaps: there the line goes straight on.
    pub fn line(&self) -> Vec<Option<f64>> {
        let mut line = self.points.clone();
        let mut last: Option<(usize, f64)> = None;
        for (i, point) in self.points.iter().enumerate() {
            let Some(point) = *point else { continue };
            if let Some((from, before)) = last.filter(|(from, _)| i - from <= NO_GAP + 1) {
                let step = (point - before) / (i - from) as f64;
                (from + 1..i).for_each(|at| line[at] = Some(before + step * (at - from) as f64));
            }
            last = Some((i, point));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_195_200;
    const PLACE: usize = 7;

    /// In every hour, the oldest first, so many were given for Exalted, Divine and Chaos Orbs and have brought so many. A
    /// Divine Orb is worth 100 Exalted Orbs at first and 200 in the second half.
    fn history(hours: &[Option<([f64; 3], [f64; 3])>]) -> History {
        let mut history = History::new("L");
        let missing: Vec<i64> = history.missing(NOW).collect();
        for (i, (began, traded)) in missing.into_iter().rev().zip(hours).enumerate() {
            let rates = Rates::fixed(&[("divine", if i < 21 { 100.0 } else { 200.0 }), ("chaos", 10.0)]);
            // Something else is always exchanged.
            let mut goods = Goods::fixed(&[(PLACE + 1, 10.0, 10.0)]);
            if let Some((given, got)) = traded {
                goods.add(PLACE, Traded::fixed(*given, *got));
            }
            history.add(began, rates, goods, NOW);
        }
        history
    }

    fn rates() -> Rates {
        Rates::fixed(&[("divine", 200.0), ("chaos", 10.0)])
    }

    fn past(name: &str, traded: Traded, history: &History) -> Past {
        let stack = Stack { count: 1, traded, hours: 1, ..Stack::default() };
        let one = stack.each(name, &rates()).map(|ex| Price::exchanged(ex, &rates(), &Settings::default()));
        Past::of((name, PLACE), &stack, one, history, &rates(), NOW)
    }

    const DIVINE: [f64; 3] = [0.0, 10.0, 0.0];

    #[test]
    fn the_line_ends_with_the_price_now_and_stays_in_one_currency() {
        // Always 2 div, and next to nothing for Exalted Orbs, although many more do that.
        let hour = Some(([900.0, 10.0, 0.0], [900.0, 20.0, 0.0]));
        let now = Traded::fixed(DIVINE, [0.0, 30.0, 0.0]);
        let past = past("omen", now, &history(&[hour; 42]));
        assert_eq!((past.currency.as_str(), past.points.len()), ("divine", 43));
        assert!(past.points[..42].iter().all(|point| *point == Some(2.0)) && past.points[42] == Some(3.0));
        assert_eq!((past.change(), past.range(), past.days()), (Some(50.0), (2.0, 3.0), 7));
        assert!(!past.is_sparse() && !past.is_empty());
    }

    #[test]
    fn a_main_currency_is_told_in_another_one() {
        let history = history(&[None; 42]);
        let divine = past("divine", Traded::default(), &history);
        assert_eq!((divine.currency.as_str(), divine.points[0], divine.points[42]), ("exalted", Some(100.0), Some(200.0)));
        assert_eq!(divine.change(), Some(100.0));
        let exalted = past("exalted", Traded::default(), &history);
        assert_eq!((exalted.currency.as_str(), exalted.points[0]), ("chaos", Some(0.1)));
    }

    #[test]
    fn a_few_trades_make_no_line() {
        let hour = |amount: f64| Some(([0.0, amount, 0.0], [0.0, amount * 2.0, 0.0]));
        let mut hours = vec![hour(4.0); 42];
        (hours[10], hours[13], hours[20]) = (hour(5.0), hour(5.0), hour(5.0));
        let sparse = past("omen", Traded::fixed(DIVINE, [0.0, 80.0, 0.0]), &history(&hours));
        assert_eq!(sparse.points.iter().flatten().count(), 4);
        assert!(sparse.is_sparse() && !sparse.is_empty() && sparse.days() == 6);
        // A short gap is closed, and a longer one stays.
        let line = sparse.line();
        assert!(line[10..=13].iter().all(|point| *point == Some(2.0)) && line[14..20].iter().all(Option::is_none), "{line:?}");
        assert!(past("omen", Traded::default(), &history(&[None; 42])).is_empty());
        // There is no price now, but there was one.
        let gone = past("omen", Traded::default(), &history(&hours));
        assert_eq!((gone.currency.as_str(), gone.points[10], gone.points[42], gone.change()), ("exalted", Some(200.0), None, None));
    }

    #[test]
    fn a_new_league_has_a_shorter_past() {
        let hour = Some((DIVINE, [0.0, 20.0, 0.0]));
        let mut history = history(&[hour; 42]);
        for began in History::new("L").missing(NOW).skip(8) {
            history.add(began, Rates::default(), Goods::default(), NOW);
        }
        let past = past("omen", Traded::fixed(DIVINE, [0.0, 20.0, 0.0]), &history);
        assert_eq!((past.points.len(), past.days(), past.is_sparse()), (9, 2, false));
    }
}
