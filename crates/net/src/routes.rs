//! All addresses in use, and which of them sends the next request.

mod arrange;
mod checks;
#[cfg(test)]
mod tests;

pub use arrange::{MOST_PROXIES, TOO_MANY};
pub use checks::Check;

use super::answer::{cut_off, judge, offline, receive, Failure, Response, TradeError};
use super::list::{load_list, List};
use super::place::Place;
use super::route::{Address, Kind, Route, REFUSED_PAUSES, SOON};
use super::{Connection, Health, Network, RouteStatus};
use crate::ratelimit::Next;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How many addresses something without a limit is tried from before the player is told that it has failed.
const MOST_TRIED: usize = 3;

/// Who answers a request that has no limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Server {
    Trade,
    /// The history of the exchange. What it thinks of an address says nothing about trade.
    Other,
}

/// All addresses in use. Every thread that sends something has a copy of this, and all of them see the same.
#[derive(Clone, Default)]
pub struct Routes(Arc<Mutex<Addresses>>);

/// What is known about the addresses. It is locked only for as long as it takes to look at it, and never while
/// something is on its way.
pub(super) struct Addresses {
    started: Instant,
    connection: Connection,
    routes: Vec<Route>,
    lists: Vec<List>,
    unused: Vec<(String, &'static str)>,
    /// Addresses taken out of use. Trade still remembers their requests, so they are remembered here
    /// too, in case one of them comes back.
    retired: Vec<Route>,
    /// Loads a proxy list; replaced in tests.
    load_list: fn(&str) -> Result<String, TradeError>,
}

impl Default for Addresses {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            connection: Connection { own: true, proxies: Vec::new() },
            routes: Route::new(None).into_iter().collect(),
            lists: Vec::new(),
            unused: Vec::new(),
            retired: Vec::new(),
            load_list,
        }
    }
}

impl Routes {
    pub(super) fn lock(&self) -> MutexGuard<'_, Addresses> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes a place in the limit of whichever address is free, or tells when to try again.
    pub fn reserve(&self, kind: Kind) -> Result<Place, Instant> {
        let mut all = self.lock();
        let now = all.now();
        match all.best(kind, now) {
            Some((at, index)) if at <= now => {
                let route = &mut all.routes[index];
                let ticket = route.gate_mut(kind).on_sent(now);
                Ok(Place::new(self.clone(), route.address.clone(), kind, ticket))
            }
            Some((at, _)) => Err(all.instant(at)),
            None => Err(all.next_try()),
        }
    }

    /// How many more searches all addresses together have room for.
    pub fn free_searches(&self) -> usize {
        let all = self.lock();
        let now = all.now();
        all.working().map(|route| route.gate(Kind::Search).free(now)).sum()
    }

    /// From when on the limits for at least so many seconds have room for this many searches, from all addresses
    /// together. `None`: they have it now, or nobody knows better than [`Self::reserve`] what to wait for.
    pub fn room_at(&self, seconds: u32, searches: usize) -> Option<Instant> {
        let all = self.lock();
        let now = all.now();
        let gates = all.working().map(|route| route.gate(Kind::Search));
        let mut room: Vec<f64> = gates.flat_map(|gate| gate.room(now, seconds as f64, searches)).collect();
        room.sort_by(f64::total_cmp);
        room.get(searches - 1).filter(|at| **at > now).map(|at| all.instant(*at))
    }

    /// Reads something that has no limit. The user's own connection comes first: it is faster, and
    /// proxies are often paid for by the megabyte.
    pub fn read(&self, server: Server, request: &dyn Fn(&Address) -> Result<Response, ureq::Error>) -> Result<String, TradeError> {
        let mut tried: Vec<Arc<Address>> = Vec::new();
        let mut problem = None;
        while tried.len() < MOST_TRIED {
            let Some(address) = self.lock().reader(&tried) else { break };
            tried.push(address.clone());
            let sent = Instant::now();
            let answer = match request(&address) {
                Ok(response) => {
                    let status = response.status().as_u16();
                    match receive(response) {
                        Ok(body) => judge(server, status, body).map_err(|error| {
                            // Trade may refuse one address and answer another.
                            let refused = server == Server::Trade && matches!(error, TradeError::Refused(_));
                            Failure { error, address: refused && self.lock().routes.len() > 1 }
                        }),
                        // Too slow for something this large, but it may still do for a search.
                        Err(e) => {
                            self.lock().find(&address).into_iter().for_each(|route| route.cut_off += 1);
                            problem = Some(cut_off(&e));
                            continue;
                        }
                    }
                }
                // Only this server may be out of order, and the searches go to another one.
                Err(e) if server == Server::Other => {
                    self.lock().find(&address).into_iter().for_each(|route| route.cut_off += 1);
                    problem = Some(offline(&e));
                    continue;
                }
                Err(e) => Err(Failure { error: offline(&e), address: true }),
            };
            if let Some(done) = self.lock().note(&address, None, sent, answer) {
                return done;
            }
        }
        Err(problem.unwrap_or_else(|| TradeError::Limited(self.lock().next_try())))
    }

    /// The connection for something that has no limit and can wait: the own one if it is in use.
    pub fn any_agent(&self) -> Option<ureq::Agent> {
        self.lock().working().min_by_key(|r| !r.address.is_own()).map(|r| r.address.agent.clone())
    }

    pub fn network(&self) -> Network {
        let all = self.lock();
        let now = all.now();
        let status = |route: &Route| {
            let search = route.gate(Kind::Search);
            RouteStatus {
                source: route.source.clone(),
                name: route.name.clone(),
                health: route.condition.health.clone(),
                limited_until: if let Next::At(at) = search.next_allowed(now) { Some(all.instant(at)) } else { None },
                usage: search.usage(now, |seconds| all.instant(seconds)),
            }
        };
        let failed = all.lists.iter().filter_map(|l| Some((l.link.clone(), l.problem.clone()?)));
        Network { routes: all.routes.iter().map(status).collect(), failed_lists: failed.collect(), unused: all.unused.clone() }
    }
}

impl Addresses {
    pub(super) fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn instant(&self, seconds: f64) -> Instant {
        self.started + Duration::from_secs_f64(seconds)
    }

    fn working(&self) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(|r| r.condition.health == Health::Works)
    }

    /// The address may have been taken out of use while its request was on its way.
    pub(super) fn find(&mut self, address: &Arc<Address>) -> Option<&mut Route> {
        self.routes.iter_mut().chain(&mut self.retired).find(|r| Arc::ptr_eq(&r.address, address))
    }

    /// The working address that is free first; among several, the one that has been used the least.
    fn best(&self, kind: Kind, now: f64) -> Option<(f64, usize)> {
        let free = self.routes.iter().enumerate().filter_map(|(i, r)| Some((r.free_at(kind, now)?, r.gate(kind).load(now), i)));
        free.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|(at, _, i)| (at, i))
    }

    fn reader(&self, tried: &[Arc<Address>]) -> Option<Arc<Address>> {
        let others = self.working().filter(|r| !tried.iter().any(|t| Arc::ptr_eq(t, &r.address)));
        others.min_by_key(|r| (!r.address.is_own(), r.cut_off)).map(|r| r.address.clone())
    }

    /// Remembers what an answer tells about the address. `None`: another one may do better.
    pub(super) fn note(
        &mut self,
        address: &Arc<Address>,
        kind: Option<Kind>,
        sent: Instant,
        answer: Result<String, Failure>,
    ) -> Option<Result<String, TradeError>> {
        let now = self.now();
        let is_alone = matches!(&self.routes[..], [only] if Arc::ptr_eq(&only.address, address));
        let route = self.find(address)?;
        match answer {
            Ok(body) => {
                if kind == Some(Kind::Search) {
                    route.condition.succeeds(sent);
                }
                Some(Ok(body))
            }
            Err(Failure { error, address: false }) => Some(Err(error)),
            // With nothing to switch to, the queue itself knows best when to try again.
            Err(Failure { error, .. }) if is_alone && address.is_own() => {
                if matches!(error, TradeError::Refused(_)) {
                    route.block(now + REFUSED_PAUSES[0] as f64);
                }
                Some(Err(error))
            }
            Err(Failure { error, .. }) => {
                route.fails(sent, &error);
                self.keep_looking();
                None
            }
        }
    }

    /// When to try again if no address can send anything now.
    fn next_try(&self) -> Instant {
        let soon = Instant::now() + SOON;
        let is_down = |r: &Route| matches!(r.condition.health, Health::Down { .. });
        // While a list is being read, there may be no addresses at all.
        let check = self.next_check().filter(|_| self.routes.iter().all(is_down));
        check.map_or(soon, |at| at.max(soon))
    }
}
