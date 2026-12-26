//! Reads what was exchanged in the last seven days: it shows how a price has changed, and which currency a thing is
//! usually paid in. That takes some megabytes once and then one hour of every four, so it is only read when the player
//! prices something that is exchanged. No price waits for it.

use crate::entry::Entry;
use crate::State;
use net::retry::pause;
use std::sync::Arc;
use std::time::Instant;
use trade::{Goods, History, Rates, TradeError};

/// So many hours are loaded at the same time.
const MOST_AT_ONCE: usize = 4;
/// Pauses after failed requests, in seconds.
const PAUSES: [u64; 3] = [5, 30, 120];
/// After so many failures in a row the player is told not to wait for it.
const MOST_FAILURES: usize = 3;

#[derive(Default)]
pub(super) struct KnownPast {
    /// The state gets it when it is complete.
    history: Arc<History>,
    /// The hours that are on their way.
    asked: Vec<i64>,
    failures: usize,
    pub(super) retry_at: Option<Instant>,
    /// It has to be saved.
    pub(super) is_new: bool,
}

/// The player has just wanted to know what it is worth.
fn is_wanted(entry: &Entry) -> bool {
    entry.item.good().is_some() && !entry.needs_search()
}

impl KnownPast {
    /// Which hour has to be read next. `now` and `time` are the same moment.
    pub(super) fn next(&mut self, state: &State, now: Instant, time: i64) -> Option<i64> {
        let league = &state.settings.league;
        if self.history.league() != league {
            let saved = Some(&state.history).filter(|history| history.league() == league);
            let history = saved.cloned().unwrap_or_else(|| Arc::new(History::new(league)));
            *self = Self { history, ..Self::default() };
        }
        let has_to_wait = self.asked.len() >= MOST_AT_ONCE || self.retry_at.is_some_and(|at| at > now);
        if has_to_wait || !state.entries.iter().any(is_wanted) {
            return None;
        }
        let hour = self.history.missing(time).find(|hour| !self.asked.contains(hour))?;
        self.asked.push(hour);
        Some(hour)
    }

    /// `now` and `time` are the same moment.
    pub(super) fn hear(
        &mut self,
        state: &mut State,
        league: &str,
        hour: i64,
        answer: Result<(Rates, Goods), TradeError>,
        now: Instant,
        time: i64,
    ) {
        if self.history.league() != league || !self.asked.contains(&hour) {
            return;
        }
        self.asked.retain(|asked| *asked != hour);
        let (rates, goods) = match answer {
            Ok(found) => found,
            // There is something wrong with this hour, and that will not change.
            Err(TradeError::Rejected(_)) => Default::default(),
            Err(TradeError::Limited(until)) => return self.retry_at = Some(until),
            Err(TradeError::Temporary(_) | TradeError::Refused(_)) => {
                // Those that were sent together fail together.
                if self.retry_at.is_none_or(|at| at <= now) {
                    self.retry_at = Some(now + pause(&PAUSES, self.failures));
                    self.failures += 1;
                }
                if self.failures >= MOST_FAILURES && !state.history_failed {
                    state.history_failed = true;
                }
                return;
            }
        };
        (self.failures, self.retry_at) = (0, None);
        if state.history_failed {
            state.history_failed = false; // the others are on their way again
        }
        Arc::make_mut(&mut self.history).add(hour, rates, goods, time);
        if self.history.missing(time).next().is_none() && state.settings.league == league {
            state.learn_history(self.history.clone());
            self.is_new = true;
        }
    }

    /// There is a new connection.
    pub(super) fn skip_pause(&mut self) {
        self.retry_at = None;
    }
}
