//! Finds out in the background which addresses work, and what is in the lists of proxies.

use super::{Addresses, Routes};
use crate::route::{Address, Condition, Route};
use crate::{Health, TradeError};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// While nothing works at all, one address is checked at least this often.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// Finds out whether one address works. May run in any thread.
pub type Check = Box<dyn FnOnce() + Send>;

impl Routes {
    /// Checks every proxy and reads every list again. The own connection is in use without a check, so there is only something
    /// to find out about it if it does not work.
    pub fn check_all(&self) {
        let (mut all, now) = (self.lock(), Instant::now());
        for list in &mut all.lists {
            (list.due, list.failures) = (Some(now), 0);
        }
        for route in all.routes.iter_mut().filter(|r| r.condition.health != Health::Checking) {
            if route.address.is_own() {
                // Its failures are not forgotten: if trade still refuses it, the next pause is longer again.
                route.condition.check_until(now);
                continue;
            }
            let has_worked = route.condition.has_worked;
            route.condition = Condition::unchecked();
            route.condition.has_worked = has_worked;
        }
    }

    /// When something has to be checked or read again.
    pub fn next_check(&self) -> Option<Instant> {
        self.lock().next_check()
    }

    /// Everything that is due to be checked or read. `test` is a request that costs nothing.
    pub fn checks(&self, test: fn(&ureq::Agent) -> Result<(), TradeError>) -> Vec<Check> {
        let (mut all, now) = (self.lock(), Instant::now());
        let Addresses { routes, lists, load_list, .. } = &mut *all;
        let mut checks: Vec<Check> = Vec::new();
        for list in lists.iter_mut().filter(|l| l.due.is_some_and(|at| at <= now)) {
            list.due = None;
            let (all, load, link) = (self.clone(), *load_list, list.link.clone());
            checks.push(Box::new(move || {
                let answer = in_any_case(|| load(&link));
                all.lock().hear_list(&link, answer);
            }));
        }
        for route in routes {
            if !matches!(route.condition.health, Health::Down { until, .. } if until <= now) {
                continue;
            }
            route.condition.health = Health::Checking;
            let (all, address) = (self.clone(), route.address.clone());
            checks.push(Box::new(move || {
                let answer = in_any_case(|| test(&address.agent));
                all.lock().hear_check(&address, now, answer);
            }));
        }
        checks
    }
}

impl Addresses {
    pub(super) fn next_check(&self) -> Option<Instant> {
        let checks = self.routes.iter().filter_map(|r| match r.condition.health {
            Health::Down { until, .. } => Some(until),
            _ => None,
        });
        checks.chain(self.lists.iter().filter_map(|l| l.due)).min()
    }

    /// The check of this address has ended. It was begun at the moment `sent`, together with all others that were due.
    fn hear_check(&mut self, address: &Arc<Address>, sent: Instant, answer: Result<(), TradeError>) {
        let silent_since = self.find(address).and_then(|route| route.hear_check(sent, answer));
        if let Some(since) = silent_since {
            self.routes.iter_mut().for_each(|route| route.condition.look_again(since, sent));
            self.lists.iter_mut().for_each(|list| list.look_again(since, sent));
        }
        self.keep_looking();
    }

    /// If nothing works although something has worked before, it is probably the connection of the player, and nobody
    /// knows when it comes back. One address is enough to find out, so the pauses of the others may go on growing.
    pub(super) fn keep_looking(&mut self) {
        let until = |route: &Route| if let Health::Down { until, .. } = route.condition.health { Some(until) } else { None };
        if self.routes.iter().all(|route| until(route).is_some()) {
            let silent = self.routes.iter_mut().filter(|route| route.condition.has_worked && route.condition.is_silent());
            if let Some(next) = silent.min_by_key(|route| until(route)) {
                next.condition.check_until(Instant::now() + LOOK_EVERY);
            }
        }
    }
}

/// A check that does not end would never be repeated, so a mistake in this program ends it too.
fn in_any_case<T>(check: impl FnOnce() -> Result<T, TradeError>) -> Result<T, TradeError> {
    catch_unwind(AssertUnwindSafe(check)).unwrap_or_else(|_| Err(TradeError::Temporary("internal error".into())))
}
