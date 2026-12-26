//! Prices what is exchanged in the game. That costs no searches, so it does not wait for the queue, and the queue does
//! not wait for it.
//!
//! One hour of the exchange is usually enough. What is exchanged seldom is looked for in older ones, one after
//! another.

use crate::entry::{Entry, Status};
use crate::{LockedState, State};
use net::retry::pause;
use pricing::{PriceResult, Stack};
use std::time::{Duration, Instant};
use trade::{Goods, TradeError, Traded};

/// The history is written hour by hour.
pub(crate) const HOUR: i64 = 3600;
/// What nobody has exchanged for so many hours has no price that could be relied on.
const MOST_HOURS: u32 = 12;
/// Pauses after failed requests, in seconds.
const PAUSES: [u64; 3] = [5, 30, 120];
/// Whoever still waits after so many failures in a row is told why.
const MOST_FAILURES: usize = 3;
/// For so many seconds after an hour is over, nothing in it may only mean that it is not written down yet. Later it
/// means that nothing was exchanged.
const WRITTEN_AFTER: i64 = 1200;
/// How long to leave such an hour alone.
const LOOK_AGAIN: Duration = Duration::from_secs(300);

#[derive(Default)]
pub(super) struct KnownGoods {
    league: String,
    /// When the newest hour that has been looked at began.
    newest: i64,
    /// What was exchanged in that hour and in those before it, one after another.
    hours: Vec<Goods>,
    /// The hour that is on its way.
    asked: Option<i64>,
    failures: usize,
    pub(super) retry_at: Option<Instant>,
    /// The newest hour was probably not written down yet. From then on whoever needs a price asks for it again.
    again_at: Option<Instant>,
}

fn is_waiting(entry: &&Entry) -> bool {
    entry.item.good().is_some() && entry.is_queued()
}

impl KnownGoods {
    /// Gives a price to everything whose price is known, and tells which hour of the exchange has to be read next.
    /// `now` and `time` are the same moment. The rates of the currencies have to be known already.
    pub(super) fn next(&mut self, state: &mut LockedState, now: Instant, time: i64) -> Option<i64> {
        if !state.entries.iter().any(|entry| is_waiting(&entry)) {
            return None;
        }
        let newest = time / HOUR * HOUR - HOUR; // the last one that is over
        let is_known = (self.league.as_str(), self.newest) == (state.settings.league.as_str(), newest);
        if self.asked.is_none() && (!is_known || self.again_at.is_some_and(|at| at <= now)) {
            *self = Self { league: state.settings.league.clone(), newest, ..Self::default() };
        }
        if self.asked.is_some() || self.retry_at.is_some_and(|at| at > now) {
            return None;
        }
        self.settle(state);
        let is_missing = state.entries.iter().any(|entry| is_waiting(&entry));
        if is_missing {
            for entry in state.entries.iter_mut().filter(|entry| is_waiting(&&**entry) && entry.status == Status::Pending) {
                entry.set_status(Status::Working);
            }
            self.asked = Some(self.newest - self.hours.len() as i64 * HOUR);
        }
        self.asked
    }

    fn settle(&self, state: &mut State) {
        if self.hours.is_empty() {
            return;
        }
        let (settings, rates) = (&state.settings, state.rates.unwrap_or_default());
        let history = state.history.clone();
        let found_at = if self.again_at.is_some() { self.newest } else { self.newest + HOUR };
        for entry in state.entries.iter_mut().filter(|entry| is_waiting(&&**entry)) {
            let Some(good) = entry.item.good() else { continue };
            let day = if history.league() == self.league { history.day(good.place, found_at) } else { Traded::default() };
            let mut stack = Stack { count: good.count, day, ..Stack::default() };
            // The others may have needed older hours, but this one takes no more than it needs itself.
            for goods in &self.hours {
                stack.hours += 1;
                goods.get(good.place).into_iter().for_each(|traded| stack.traded.merge(traded));
                if stack.is_settled(&rates) {
                    break;
                }
            }
            if stack.is_settled(&rates) || stack.hours >= MOST_HOURS {
                let result = PriceResult::exchanged(&entry.item, stack, &rates, settings, found_at);
                entry.finish(result, settings);
            }
        }
    }

    /// `now` and `time` are the same moment.
    pub(super) fn hear(&mut self, state: &mut State, hour: i64, answer: Result<Goods, TradeError>, now: Instant, time: i64) {
        if self.asked != Some(hour) {
            return;
        }
        self.asked = None;
        let is_empty = answer.as_ref().map_or_else(|e| matches!(e, TradeError::Rejected(_)), Goods::is_empty);
        if is_empty && hour == self.newest && time < hour + HOUR + WRITTEN_AFTER {
            self.again_at = Some(now + LOOK_AGAIN);
        }
        let goods = match answer {
            Ok(goods) => goods,
            // There is something wrong with this hour, but the others may be there.
            Err(TradeError::Rejected(_)) => Goods::default(),
            Err(TradeError::Limited(until)) => return self.retry_at = Some(until),
            Err(TradeError::Temporary(why) | TradeError::Refused(why)) => {
                self.retry_at = Some(now + pause(&PAUSES, self.failures));
                self.failures += 1;
                if self.failures >= MOST_FAILURES {
                    (self.failures, self.retry_at) = (0, None);
                    let waiting = state.entries.iter_mut().filter(|entry| is_waiting(&&**entry));
                    waiting.for_each(|entry| entry.set_status(Status::Failed(why.clone())));
                }
                return;
            }
        };
        (self.failures, self.retry_at) = (0, None);
        self.hours.push(goods);
    }

    /// There is a new connection.
    pub(super) fn skip_pause(&mut self) {
        self.retry_at = None;
    }
}

/// Until when the price of what was exchanged until then is the newest one there is. The next hour has to pass, and it
/// takes a while to be written down.
pub(crate) fn valid_until(found_at: i64) -> i64 {
    found_at + HOUR + Duration::from_secs(300).as_secs() as i64
}
