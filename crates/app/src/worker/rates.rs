//! The rates of the currencies in the chosen league.

use super::Waits;
use crate::State;
use net::retry::pause;
use std::time::{Duration, Instant};
use trade::{Rates, TradeError};

const RATES_TIME: Duration = Duration::from_secs(3600);
/// Pauses after failed requests for the rates, in seconds. They grow, because if the format of the
/// feed ever changes, every attempt downloads several megabytes for nothing.
const RATES_PAUSES: [u64; 4] = [120, 300, 900, 3600];

/// While newer rates are being loaded, the old ones are used: when the new ones come, they correct all
/// prices at once.
#[derive(Default)]
pub(super) struct KnownRates {
    league: String,
    /// Without any, only listings priced in Exalted Orbs are compared.
    rates: Option<Rates>,
    /// When to ask for them again; `None` while they are being loaded.
    refresh_at: Option<Instant>,
    /// Failed requests in a row.
    failures: usize,
}

impl KnownRates {
    /// `None` while they are being loaded for the first time.
    pub(super) fn known(&self, league: &str) -> Option<Rates> {
        self.rates.filter(|_| self.league == league)
    }

    /// Whether they have to be loaded now. From then on they count as being loaded.
    pub(super) fn are_due(&mut self, state: &State, now: Instant) -> bool {
        let league = &state.settings.league;
        if self.league != *league {
            *self = Self { league: league.clone(), refresh_at: Some(now), ..Self::default() };
        }
        // Rates that are only old are needed again when there is something to price.
        let are_needed = self.rates.is_none() || self.failures > 0 || state.entries.iter().any(|e| e.is_queued());
        let are_due = are_needed && self.refresh_at.is_some_and(|at| at <= now);
        if are_due {
            self.refresh_at = None;
        }
        are_due
    }

    /// When to ask for them again although nobody needs them right now: the last request has failed.
    pub(super) fn next_try(&self) -> Option<Instant> {
        self.refresh_at.filter(|_| self.failures > 0)
    }

    pub(super) fn skip_pause(&mut self, now: Instant) {
        if self.failures > 0 && self.refresh_at.is_some() {
            self.refresh_at = Some(now);
        }
    }

    pub(super) fn hear(&mut self, state: &mut State, league: &str, answer: Result<Rates, TradeError>, now: Instant) {
        if self.league != league {
            return; // those of another league are on their way
        }
        let old = self.rates.unwrap_or_default();
        let (rates, valid) = match answer {
            Ok(mut rates) => {
                rates.fill_from(&old);
                self.failures = 0;
                (rates, RATES_TIME)
            }
            Err(TradeError::Limited(until)) => {
                self.failures = self.failures.max(1);
                (old, until.saturating_duration_since(now).max(Duration::from_secs(1)))
            }
            Err(_) => {
                self.failures += 1;
                (old, pause(&RATES_PAUSES, self.failures - 1))
            }
        };
        (self.rates, self.refresh_at) = (Some(rates), Some(now + valid));
        if state.settings.league == league {
            state.set_rates(rates);
        }
        state.entries.iter_mut().filter(|e| e.waits == Waits::Rates).for_each(|e| e.waits = Waits::Nothing);
    }
}
