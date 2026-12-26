//! What was exchanged in the last seven days: how the prices have changed, and in which currency a thing is usually paid.
//!
//! An hour of the exchange is large to load, so only one of every four is looked at.

use super::{Goods, Rates, Traded};
use item::good;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

const HOUR: i64 = 3600;
/// From one hour that is looked at to the next one, in seconds, and how many of them make seven days.
const STEP: i64 = 4 * HOUR;
const STEPS: i64 = 42;
/// So many seconds after an hour is over it has been written down, even if nothing was exchanged in it.
const WRITTEN_AFTER: i64 = 1200;

/// The hours of the last days, by the moments they began at, in one league.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    league: String,
    hours: BTreeMap<i64, (Rates, Goods)>,
}

/// The hours that are looked at now, the oldest first.
fn week(now: i64) -> impl DoubleEndedIterator<Item = i64> {
    let newest = (now - HOUR - WRITTEN_AFTER).div_euclid(STEP) * STEP;
    (0..STEPS).rev().map(move |back| newest - back * STEP)
}

impl History {
    pub fn new(league: &str) -> Self {
        Self { league: league.into(), ..Self::default() }
    }

    pub fn league(&self) -> &str {
        &self.league
    }

    /// The hours that nobody has looked at yet, the newest first.
    pub fn missing(&self, now: i64) -> impl Iterator<Item = i64> + '_ {
        week(now).rev().filter(|hour| !self.hours.contains_key(hour))
    }

    /// There is enough to look at. The newest hour may be on its way.
    pub fn is_known(&self, now: i64) -> bool {
        self.missing(now).nth(1).is_none()
    }

    /// Hours that nobody looks at any more are forgotten.
    pub fn add(&mut self, hour: i64, rates: Rates, goods: Goods, now: i64) {
        self.hours.insert(hour, (rates, goods));
        let oldest = week(now).next().unwrap_or(hour);
        self.hours = self.hours.split_off(&oldest);
    }

    /// The hours of the last seven days, the oldest first. `None`: nothing is known about this one, or nobody has
    /// exchanged anything because there was no such league yet.
    pub fn hours(&self, now: i64) -> impl Iterator<Item = Option<&(Rates, Goods)>> {
        week(now).map(|hour| self.hours.get(&hour).filter(|(_, goods)| !goods.is_empty()))
    }

    /// What has become of one thing in the day before this moment, as far as it is known.
    pub fn day(&self, place: usize, until: i64) -> Traded {
        let mut day = Traded::default();
        let hours = self.hours.range(until - 24 * HOUR..until);
        hours.filter_map(|(_, (_, goods))| goods.get(place)).for_each(|traded| day.merge(traded));
        day
    }

    /// The things are written down by their names, because another version of the program may have others.
    pub fn to_json(&self) -> String {
        let hour = |(began, (rates, goods)): (&i64, &(Rates, Goods))| KeptHour {
            began: *began,
            rates: rates.known().map(|(name, rate)| (name.into(), rate)).collect(),
            goods: goods.0.iter().map(|(place, traded)| (good::all()[*place].trade.into(), traded.volumes())).collect(),
        };
        let kept = Kept { league: self.league.clone(), hours: self.hours.iter().map(hour).collect() };
        serde_json::to_string(&kept).unwrap_or_default()
    }

    /// `None`: this is something else.
    pub fn from_json(text: &str) -> Option<Self> {
        let kept: Kept = serde_json::from_str(text).ok()?;
        let places: HashMap<&str, usize> = good::all().iter().enumerate().map(|(place, good)| (good.trade, place)).collect();
        let hour = |hour: KeptHour| {
            let goods = hour.goods.into_iter();
            let goods = goods.filter_map(|(name, (given, got))| Some((*places.get(name.as_str())?, Traded::fixed(given, got))));
            let rates = Rates::from_known(hour.rates.iter().map(|(name, rate)| (name.as_str(), *rate)));
            (hour.began, (rates, Goods(goods.collect())))
        };
        Some(Self { league: kept.league, hours: kept.hours.into_iter().map(hour).collect() })
    }
}

#[derive(Serialize, Deserialize)]
struct Kept {
    league: String,
    hours: Vec<KeptHour>,
}

#[derive(Serialize, Deserialize)]
struct KeptHour {
    began: i64,
    rates: BTreeMap<String, f64>,
    /// How many were given for each of the main currencies, and how much of it that has brought.
    goods: BTreeMap<String, ([f64; 3], [f64; 3])>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 25 December 2026, 10:40 in Greenwich. The last hour that is looked at began at 8.
    const NOW: i64 = 1_798_195_200;

    fn full() -> History {
        let mut history = History::new("L");
        for hour in week(NOW) {
            let number = (NOW - hour) as f64;
            history.add(hour, Rates::fixed(&[("divine", 300.0)]), Goods::fixed(&[(7, number, 2.0)]), NOW);
        }
        history
    }

    #[test]
    fn the_newest_hours_come_first_and_every_one_only_once() {
        let missing: Vec<i64> = History::new("L").missing(NOW).collect();
        assert_eq!((missing.len(), missing[0], missing[41]), (42, NOW - 9600, NOW - 9600 - 41 * STEP));
        // An hour is looked at when it must have been written down.
        let newest = |now| History::new("L").missing(now).next().unwrap();
        assert_eq!(newest(missing[0] + STEP + HOUR + WRITTEN_AFTER - 1), missing[0]);
        assert_eq!(newest(missing[0] + STEP + HOUR + WRITTEN_AFTER), missing[0] + STEP);

        let mut history = full();
        assert_eq!((history.missing(NOW).count(), history.hours(NOW).flatten().count()), (0, 42));
        // Four hours later one more is needed, and the oldest is not looked at any more.
        let later = NOW + STEP;
        assert_eq!(history.missing(later).collect::<Vec<_>>(), [missing[0] + STEP]);
        assert!(history.is_known(later) && !history.is_known(later + STEP));
        history.add(missing[0] + STEP, Rates::default(), Goods::default(), later);
        assert_eq!((history.hours.len(), history.missing(later).count()), (42, 0));
        assert_eq!(history.hours(later).last(), Some(None), "nobody has exchanged anything in it");
    }

    #[test]
    fn a_day_is_the_sum_of_its_hours() {
        let day = full().day(7, NOW);
        let numbers: f64 = (0..6).map(|step| (9600 + step * STEP) as f64).sum();
        assert_eq!((day.amount(), day.pairs().map(|(.., amount)| amount).sum::<f64>()), (numbers, numbers));
        assert_eq!(full().day(8, NOW), Traded::default());
        assert_eq!(full().day(7, NOW + 5 * 24 * HOUR), Traded::default(), "that was long ago");
    }

    #[test]
    fn the_days_are_the_same_after_a_restart() {
        let history = full();
        assert_eq!(History::from_json(&history.to_json()), Some(history));
        let other = r#"{"league": "L", "hours": [{"began": 0, "rates": {"divine": 2, "?": 3}, "goods": {"?": [[1,1,1],[1,1,1]]}}]}"#;
        let known = History::from_json(other).unwrap();
        assert_eq!(known.hours[&0], (Rates::fixed(&[("divine", 2.0)]), Goods::default()), "from another version");
        assert_eq!((History::from_json("{\"league\": \"L\"}"), History::from_json("")), (None, None));
    }
}
