//! Finds out in the background which addresses work, and what is in the lists of proxies.

use super::{Addresses, Routes};
use crate::route::Condition;
use crate::{Health, TradeError};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

/// Finds out whether one address works. May run in any thread.
pub type Check = Box<dyn FnOnce() + Send>;

impl Routes {
    /// Checks every proxy and reads every list again.
    pub fn check_all(&self) {
        let (mut all, now) = (self.lock(), Instant::now());
        for list in &mut all.lists {
            (list.due, list.failures) = (Some(now), 0);
        }
        for route in all.routes.iter_mut().filter(|r| !r.address.is_own() && r.condition.health != Health::Checking) {
            route.condition = Condition::unchecked();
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
                let sent = Instant::now();
                let answer = in_any_case(|| test(&address.agent));
                all.lock().find(&address).into_iter().for_each(|route| route.hear_check(sent, answer.clone()));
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
}

/// A check that does not end would never be repeated, so a mistake in this program ends it too.
fn in_any_case<T>(check: impl FnOnce() -> Result<T, TradeError>) -> Result<T, TradeError> {
    catch_unwind(AssertUnwindSafe(check)).unwrap_or_else(|_| Err(TradeError::Temporary("internal error".into())))
}
