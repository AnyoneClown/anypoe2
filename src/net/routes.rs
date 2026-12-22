//! All addresses in use: which of them sends the next request, and when each has to be checked.

use super::answer::{cut_off, judge, offline, receive, TradeError};
use super::list::{load_list, List};
use super::proxy::{Proxy, Source};
use super::route::{unchecked, Condition, Failure, Kind, Request, Route, REFUSED_PAUSES};
use super::{Connection, Health, Network, RouteStatus};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How many addresses one request may be tried from before the player is told that it has failed.
const MOST_TRIED: usize = 3;

/// More would only be more passwords to look after: with a hundred, the limit is not felt at all.
pub const MOST_PROXIES: usize = 100;

/// Why a proxy is not used.
pub const TOO_MANY: &str = "At most 100 proxies are used at a time";

/// How soon to look whether a check that is still going on has finished.
const CHECK_POLL: Duration = Duration::from_millis(400);

/// Who answers a request that has no limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Server {
    Trade,
    /// What it thinks of an address says nothing about trade.
    Other,
}

/// Finds out whether one address works. May run in any thread.
pub type Check = Box<dyn FnOnce() + Send>;

/// All addresses in use.
pub struct Routes {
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

impl Default for Routes {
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
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn instant(&self, seconds: f64) -> Instant {
        self.started + Duration::from_secs_f64(seconds)
    }

    /// Uses these addresses from now on. What is known about those that stay is kept.
    pub fn connect(&mut self, connection: &Connection) {
        self.connection = connection.clone();
        let mut old = std::mem::take(&mut self.lists);
        for text in &connection.proxies {
            if let Ok(Source::List(link)) = Source::parse(text) {
                let known = old.iter().position(|l| l.link == link).map(|i| old.swap_remove(i));
                self.lists.push(known.unwrap_or_else(|| List::new(link)));
            }
        }
        self.arrange();
    }

    /// Checks every proxy and reads every list again.
    pub fn check_all(&mut self) {
        let now = Instant::now();
        for list in &mut self.lists {
            (list.due, list.failures) = (Some(now), 0);
        }
        for route in self.routes.iter().filter(|r| !r.is_own()) {
            let mut condition = route.condition();
            if condition.health != Health::Checking {
                *condition = Condition { health: unchecked(), failures: 0 };
            }
        }
    }

    /// Makes `routes` follow the settings and the lists that have been read.
    fn arrange(&mut self) {
        self.retired.append(&mut self.routes);
        let mut take = |source: &str, proxy: Option<&Proxy>| {
            let known = self.retired.iter().position(|r| r.proxy.as_ref() == proxy);
            let mut route = known.map(|i| self.retired.swap_remove(i)).or_else(|| Route::new(proxy))?;
            route.source = source.to_string();
            Some(route)
        };
        let mut routes: Vec<Route> = Vec::new();
        self.unused.clear();
        if self.connection.own {
            routes.extend(take("", None));
        }
        for text in &self.connection.proxies {
            let Ok(source) = Source::parse(text) else { continue };
            let proxies: Vec<&Proxy> = match &source {
                Source::Proxy(proxy) => vec![proxy],
                Source::List(link) => self.lists.iter().filter(|l| l.link == *link).flat_map(|l| &l.proxies).collect(),
            };
            // `None` while a list has not been read yet.
            let mut why = None;
            let before = routes.len();
            for proxy in proxies {
                if routes.iter().any(|r| r.proxy.as_ref() == Some(proxy)) {
                    why = why.or(Some("already used by another line"));
                } else if routes.iter().filter(|r| !r.is_own()).count() >= MOST_PROXIES {
                    why = Some(TOO_MANY);
                    break;
                } else {
                    routes.extend(take(text, Some(proxy)));
                    why = why.or(Some("this address cannot be used"));
                }
            }
            if let Some(why) = why.filter(|_| routes.len() == before) {
                self.unused.push((text.clone(), why));
            }
        }
        // There must be some way to send a request.
        if routes.is_empty() && self.lists.is_empty() {
            routes.extend(take("", None));
        }
        if let [route] = &mut routes[..] {
            if route.is_own() {
                // Without proxies the pricing thread itself decides when to try again and tells why. A
                // check that is still going on must not interfere, so this is a new condition.
                route.condition = Arc::default();
            }
        }
        let names: Vec<String> = routes.iter().filter_map(|r| Some(r.proxy.as_ref()?.name())).collect();
        for route in &mut routes {
            if let Some(proxy) = &route.proxy {
                let name = proxy.name();
                let repeated = names.iter().filter(|n| **n == name).count() > 1;
                route.name = if repeated { proxy.full_name() } else { name };
            }
        }
        self.routes = routes;
    }

    // ---------- checks ----------

    /// When something has to be checked or read again.
    pub fn next_check(&self) -> Option<Instant> {
        let checks = self.routes.iter().filter_map(|r| match r.condition().health {
            Health::Down { until, .. } => Some(until),
            _ => None,
        });
        checks.chain(self.lists.iter().filter_map(|l| l.due)).min()
    }

    /// Everything that is due to be checked or read. `test` is a request that costs nothing.
    pub fn checks(&mut self, test: fn(&ureq::Agent) -> Result<(), TradeError>) -> Vec<Check> {
        let now = Instant::now();
        let mut checks: Vec<Check> = Vec::new();
        for list in self.lists.iter_mut().filter(|l| l.due.is_some_and(|at| at <= now)) {
            list.due = None;
            let (load, link, answer) = (self.load_list, list.link.clone(), list.answer.clone());
            checks.push(Box::new(move || {
                let text = load(&link);
                *answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
            }));
        }
        for route in &self.routes {
            let mut condition = route.condition();
            if !matches!(condition.health, Health::Down { until, .. } if until <= now) {
                continue;
            }
            condition.health = Health::Checking;
            let (agent, shared, own) = (route.agent.clone(), route.condition.clone(), route.is_own());
            checks.push(Box::new(move || {
                let answer = test(&agent);
                let mut condition = shared.lock().unwrap_or_else(|e| e.into_inner());
                match &answer {
                    Err(error) if !matches!(error, TradeError::Limited(_)) => condition.fails(own, error),
                    _ => condition.health = Health::Works,
                }
            }));
        }
        checks
    }

    /// The connection for something that has no limit and can wait: the own one if it is in use.
    pub fn any_agent(&self) -> Option<ureq::Agent> {
        let works = |r: &&Route| r.condition().health == Health::Works;
        self.routes.iter().filter(works).min_by_key(|r| !r.is_own()).map(|r| r.agent.clone())
    }

    // ---------- requests ----------

    /// When this address may be used, or `None` if it does not work.
    fn free_at(route: &Route, kind: Kind, now: f64) -> Option<f64> {
        let soon = match route.condition().health {
            Health::Works => now,
            Health::Checking => now + CHECK_POLL.as_secs_f64(),
            Health::Down { .. } => return None,
        };
        Some(route.gate(kind).next_allowed(soon))
    }

    /// The working address that is free first; among several, the one that has been used the least.
    fn best(&self, kind: Kind, now: f64) -> Option<(f64, usize)> {
        let free = self.routes.iter().enumerate().filter_map(|(i, r)| Some((Self::free_at(r, kind, now)?, r.gate(kind).load(now), i)));
        free.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|(at, _, i)| (at, i))
    }

    /// Sends a limited request from whichever address is free. Never waits: when none is, the caller
    /// decides what to do in the meantime.
    pub fn send(&mut self, kind: Kind, request: Request) -> Result<String, TradeError> {
        for _ in 0..MOST_TRIED {
            let now = self.now();
            let Some((_, index)) = self.best(kind, now).filter(|(at, _)| *at <= now) else { break };
            let answer = self.routes[index].send(kind, self.started, request);
            if let Some(done) = self.note(index, Some(kind), answer) {
                return done;
            }
        }
        // None of this is the end: another address will be free soon, or its check may help.
        Err(match self.best(kind, self.now()) {
            Some((at, _)) => TradeError::Limited(self.instant(at)),
            None => self.nothing_works(),
        })
    }

    /// Reads something that has no limit. The user's own connection comes first: it is faster, and
    /// proxies are often paid for by the megabyte.
    pub fn read(&mut self, server: Server, request: Request) -> Result<String, TradeError> {
        let mut tried = Vec::new();
        let mut problem = None;
        for _ in 0..MOST_TRIED {
            let working = self.routes.iter().enumerate();
            let working = working.filter(|(i, r)| !tried.contains(i) && r.condition().health == Health::Works);
            let Some((index, _)) = working.min_by_key(|(_, r)| (!r.is_own(), r.cut_off)) else { break };
            tried.push(index);
            let answer = match request(&self.routes[index]) {
                Ok(response) => {
                    let status = response.status().as_u16();
                    match receive(response) {
                        Ok(body) => judge(status, body).map_err(|error| {
                            // Trade may refuse one address and answer another.
                            let refused = server == Server::Trade && matches!(error, TradeError::Refused(_));
                            Failure { error, address: refused && self.routes.len() > 1 }
                        }),
                        // Too slow for something this large, but it may still do for a search.
                        Err(e) => {
                            self.routes[index].cut_off += 1;
                            problem = Some(cut_off(&e));
                            continue;
                        }
                    }
                }
                Err(e) => Err(Failure { error: offline(&e), address: true }),
            };
            if let Some(done) = self.note(index, None, answer) {
                return done;
            }
        }
        Err(problem.unwrap_or_else(|| self.nothing_works()))
    }

    /// Remembers what an answer tells about the address. `None`: another one may do better.
    fn note(&mut self, index: usize, kind: Option<Kind>, answer: Result<String, Failure>) -> Option<Result<String, TradeError>> {
        let now = self.now();
        let only = self.routes.len() == 1;
        let route = &mut self.routes[index];
        match answer {
            Ok(body) => {
                if kind == Some(Kind::Search) {
                    route.condition().failures = 0;
                }
                Some(Ok(body))
            }
            Err(Failure { error, address: false }) => Some(Err(error)),
            // With nothing to switch to, the pricing thread itself knows best when to try again.
            Err(Failure { error, .. }) if only && route.is_own() => {
                if matches!(error, TradeError::Refused(_)) {
                    let until = now + REFUSED_PAUSES[0] as f64;
                    route.search.block(until);
                    route.fetch.block(until);
                }
                Some(Err(error))
            }
            Err(Failure { error, .. }) => {
                let own = route.is_own();
                route.condition().fails(own, &error);
                None
            }
        }
    }

    /// Nothing can be sent now; says when to try again.
    fn nothing_works(&self) -> TradeError {
        let soon = Instant::now() + CHECK_POLL;
        let down = |r: &Route| matches!(r.condition().health, Health::Down { .. });
        if !self.routes.iter().all(down) {
            return TradeError::Limited(soon);
        }
        // While a list is being read, there may be no addresses at all.
        TradeError::Limited(self.next_check().map_or(soon, |at| at.max(soon)))
    }

    /// Also starts using the lists that have been read since the last time.
    pub fn network(&mut self) -> Network {
        let read = self.lists.iter_mut().map(List::use_answer).filter(|new| *new).count();
        if read > 0 {
            self.arrange();
        }
        let now = self.now();
        let status = |r: &Route| {
            let free = r.search.next_allowed(now);
            RouteStatus {
                source: r.source.clone(),
                name: r.name.clone(),
                health: r.condition().health.clone(),
                limited_until: (free > now).then(|| self.instant(free)),
                usage: r.search.usage(now, |seconds| self.instant(seconds)),
            }
        };
        let failed = self.lists.iter().filter_map(|l| Some((l.link.clone(), l.problem.clone()?)));
        Network { routes: self.routes.iter().map(status).collect(), failed_lists: failed.collect(), unused: self.unused.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::super::route::OWN_NAME;
    use super::*;
    use crate::net::Response;
    use std::cell::RefCell;

    const LIMITS: &str = "5:10:60";

    fn answer(status: u16, headers: &[(&str, &str)]) -> Result<Response, ureq::Error> {
        let mut response = ureq::http::Response::builder().status(status);
        for (name, value) in headers {
            response = response.header(*name, *value);
        }
        Ok(response.body(ureq::Body::builder().data("{}")).unwrap())
    }

    fn routes(own: bool, proxies: &[&str]) -> Routes {
        let mut routes = Routes { load_list: |_| Ok("10.0.0.8:80\n10.0.0.9:80".into()), ..Default::default() };
        routes.connect(&Connection { own, proxies: proxies.iter().map(|p| Source::parse(p).unwrap().text()).collect() });
        routes
    }

    /// The same, with every list read and every proxy checked.
    fn working(own: bool, proxies: &[&str]) -> Routes {
        let mut routes = routes(own, proxies);
        check(&mut routes);
        routes
    }

    fn check(routes: &mut Routes) {
        while routes.next_check().is_some_and(|at| at <= Instant::now()) {
            routes.checks(|_| Ok(())).into_iter().for_each(|check| check());
            routes.network();
        }
    }

    /// Sends one search and returns the addresses it was tried from.
    fn search(routes: &mut Routes, reply: &dyn Fn(&str) -> Result<Response, ureq::Error>) -> (Vec<String>, Result<String, TradeError>) {
        let tried = RefCell::new(Vec::new());
        let result = routes.send(Kind::Search, &|route| {
            tried.borrow_mut().push(route.name.clone());
            reply(&route.name)
        });
        (tried.into_inner(), result)
    }

    fn state<'a>(network: &'a Network, name: &str) -> &'a RouteStatus {
        network.routes.iter().find(|r| r.name == name).unwrap()
    }

    #[test]
    fn requests_are_spread_and_no_address_goes_over_its_limit() {
        let mut routes = working(true, &["10.0.0.1:80", "10.0.0.2:80"]);
        let counts = RefCell::new(std::collections::HashMap::new());
        let reply = |name: &str| {
            let mut counts = counts.borrow_mut();
            let count: &mut u32 = counts.entry(name.to_string()).or_default();
            *count += 1;
            answer(200, &[("x-rate-limit-rules", "Ip"), ("x-rate-limit-ip", LIMITS), ("x-rate-limit-ip-state", &format!("{count}:10:0"))])
        };
        for _ in 0..12 {
            assert!(search(&mut routes, &reply).1.is_ok());
        }
        // Four of five on every address, and then all of them have to wait.
        let (tried, result) = search(&mut routes, &reply);
        assert!(tried.is_empty() && matches!(result, Err(TradeError::Limited(_))));
        assert!(counts.borrow().len() == 3 && counts.borrow().values().all(|n| *n == 4));
        assert!(routes.network().routes.iter().all(|r| r.limited_until.is_some() && r.usage[0].used(Instant::now()) == 4));
    }

    #[test]
    fn the_least_used_address_goes_first() {
        let mut routes = working(true, &["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"]);
        // Somebody else has already used the second address a lot.
        let state = |name: &str| if name == "10.0.0.1:80" { "9:300:0" } else { "1:300:0" };
        let reply = |name: &str| {
            answer(200, &[("x-rate-limit-rules", "Ip"), ("x-rate-limit-ip", "30:300:60"), ("x-rate-limit-ip-state", state(name))])
        };
        let mut order = Vec::new();
        for _ in 0..8 {
            order.extend(search(&mut routes, &reply).0);
        }
        assert_eq!(order[..4], [OWN_NAME, "10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"]);
        assert!(!order[4..].contains(&"10.0.0.1:80".to_string()), "{order:?}");
    }

    #[test]
    fn a_limited_address_is_replaced_by_another() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        let reply = |name: &str| if name == OWN_NAME { answer(429, &[("retry-after", "60")]) } else { answer(200, &[]) };
        assert_eq!(search(&mut routes, &reply), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
        let network = routes.network();
        let left = state(&network, OWN_NAME).limited_until.unwrap() - Instant::now();
        assert!((55..=61).contains(&left.as_secs()) && state(&network, OWN_NAME).health == Health::Works);
        assert_eq!(state(&network, "10.0.0.1:80").limited_until, None);
        assert_eq!(search(&mut routes, &reply).0, ["10.0.0.1:80"]);
        // The limits of listings are counted separately.
        assert!(routes.send(Kind::Fetch, &|route| reply(&route.name)).is_ok());
    }

    #[test]
    fn an_address_that_fails_is_left_alone_until_its_check() {
        let mut routes = working(true, &["10.0.0.1:80", "10.0.0.2:80"]);
        routes.connect(&Connection { own: false, ..routes.connection.clone() });
        let reply = |name: &str| match name {
            "10.0.0.1:80" => Err(ureq::Error::ConnectionFailed),
            _ => answer(403, &[]),
        };
        let (tried, result) = search(&mut routes, &reply);
        assert_eq!(tried, ["10.0.0.1:80", "10.0.0.2:80"]);
        assert!(matches!(result, Err(TradeError::Limited(_))));
        let network = routes.network();
        assert!(network.problem().is_some());
        let wait = |name: &str| match &state(&network, name).health {
            Health::Down { until, why } => ((*until - Instant::now()).as_secs() + 1, why.clone()),
            other => panic!("{other:?}"),
        };
        assert_eq!(wait("10.0.0.1:80"), (60, "no connection (could not connect)".into()));
        assert_eq!(wait("10.0.0.2:80"), (300, "trade does not let this address in".into()));
        // Nothing is sent, and the queue learns when to come back.
        let (tried, result) = search(&mut routes, &reply);
        let Err(TradeError::Limited(until)) = result else { panic!("{result:?}") };
        assert!(tried.is_empty() && Some(until) == routes.next_check());

        routes.check_all();
        let checks = routes.checks(|_| Ok(()));
        assert_eq!(checks.len(), 2);
        // While a check is going on, the address is not used, but it will be soon.
        assert!(matches!(search(&mut routes, &reply).1, Err(TradeError::Limited(until)) if until <= Instant::now() + CHECK_POLL));
        checks.into_iter().for_each(|check| check());
        assert_eq!((routes.network().problem(), routes.next_check()), (None, None));
    }

    #[test]
    fn trouble_on_the_side_of_trade_is_not_the_fault_of_the_address() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        for (status, expected) in [(503, "trade answered 503"), (400, "trade answered 400")] {
            let (tried, result) = search(&mut routes, &|_| answer(status, &[]));
            assert_eq!(tried.len(), 1);
            assert!(matches!(result, Err(TradeError::Temporary(text) | TradeError::Rejected(text)) if text == expected));
        }
        assert!(routes.network().routes.iter().all(|r| r.health == Health::Works));
    }

    #[test]
    fn without_proxies_nothing_changes() {
        let mut routes = routes(true, &[]);
        // The pricing thread repeats failed requests by itself.
        assert!(matches!(search(&mut routes, &|_| Err(ureq::Error::HostNotFound)).1, Err(TradeError::Temporary(_))));
        assert_eq!((search(&mut routes, &|_| answer(200, &[])).0.len(), routes.next_check()), (1, None));
        // A refusal stops both kinds of requests.
        assert!(matches!(search(&mut routes, &|_| answer(403, &[])).1, Err(TradeError::Refused(_))));
        for kind in [Kind::Search, Kind::Fetch] {
            let result = routes.send(kind, &|_| panic!("must not be sent"));
            assert!(matches!(result, Err(TradeError::Limited(until)) if until > Instant::now() + Duration::from_secs(290)));
        }
        assert_eq!(routes.network().problem(), None);
    }

    #[test]
    fn repeated_failures_make_the_pauses_longer() {
        let mut routes = working(false, &["10.0.0.1:80"]);
        for expected in [300, 1800, 7200, 7200] {
            assert!(search(&mut routes, &|_| answer(403, &[])).1.is_err());
            let wait = routes.next_check().unwrap() - Instant::now();
            assert_eq!(wait.as_secs() + 1, expected);
            // The check asks only for the list of leagues, which trade gives to everybody.
            let mut condition = routes.routes[0].condition();
            let Health::Down { until, .. } = &mut condition.health else { panic!() };
            *until = Instant::now();
            drop(condition);
            check(&mut routes);
            assert!(routes.send(Kind::Fetch, &|_| answer(200, &[])).is_ok());
            assert!(routes.read(Server::Other, &|_| answer(200, &[])).is_ok());
        }
        assert!(search(&mut routes, &|_| answer(200, &[])).1.is_ok());
        assert_eq!(routes.routes[0].condition().failures, 0);
    }

    /// An answer that ends too early.
    fn broken() -> Result<Response, ureq::Error> {
        struct Broken;
        impl std::io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        Ok(Response::new(ureq::Body::builder().reader(Broken)))
    }

    #[test]
    fn an_answer_that_is_cut_off_is_asked_for_again_elsewhere() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        let reply = |name: &str| if name == OWN_NAME { broken() } else { answer(200, &[]) };
        assert_eq!(search(&mut routes, &reply), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
        assert!(matches!(state(&routes.network(), OWN_NAME).health, Health::Down { .. }));
        let mut routes = working(true, &[]);
        assert!(matches!(search(&mut routes, &reply).1, Err(TradeError::Temporary(_))));
        assert_eq!(routes.next_check(), None);
    }

    /// Reads something and returns the addresses it was tried from.
    fn read(
        routes: &mut Routes,
        server: Server,
        reply: &dyn Fn(&str) -> Result<Response, ureq::Error>,
    ) -> (Vec<String>, Result<String, TradeError>) {
        let tried = RefCell::new(Vec::new());
        let result = routes.read(server, &|route| {
            tried.borrow_mut().push(route.name.clone());
            reply(&route.name)
        });
        (tried.into_inner(), result)
    }

    #[test]
    fn what_has_no_limit_is_read_from_whoever_can() {
        let proxies = ["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80", "10.0.0.4:80"];
        let mut routes = working(true, &proxies);
        // Trade refuses the own address, which another server does not have to know about.
        let refused = |name: &str| if name == OWN_NAME { answer(403, &[]) } else { answer(200, &[]) };
        assert!(matches!(read(&mut routes, Server::Other, &refused), (tried, Err(TradeError::Refused(_))) if tried == [OWN_NAME]));
        assert_eq!(state(&routes.network(), OWN_NAME).health, Health::Works);
        assert_eq!(read(&mut routes, Server::Trade, &refused), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
        assert!(matches!(state(&routes.network(), OWN_NAME).health, Health::Down { .. }));

        // Three of the proxies are too slow for this, so the fourth has its turn the next time.
        let mut routes = working(false, &proxies);
        let slow = |name: &str| if name == "10.0.0.4:80" { answer(200, &[]) } else { broken() };
        let (tried, result) = read(&mut routes, Server::Other, &slow);
        assert_eq!(tried, proxies[..3]);
        assert!(matches!(result, Err(TradeError::Temporary(_))));
        assert_eq!(read(&mut routes, Server::Other, &slow), (vec!["10.0.0.4:80".into()], Ok("{}".into())));
        assert!(routes.network().routes.iter().all(|r| r.health == Health::Works));

        // The own connection alone: the pricing thread hears the reason, and searches are not stopped.
        let mut routes = working(true, &[]);
        assert!(matches!(read(&mut routes, Server::Trade, &refused).1, Err(TradeError::Refused(_))));
        assert!(search(&mut routes, &|_| answer(200, &[])).1.is_ok());
    }

    #[test]
    fn the_own_connection_does_not_wait_for_a_check_without_proxies() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        assert!(search(&mut routes, &|name| if name == OWN_NAME { answer(403, &[]) } else { answer(200, &[]) }).1.is_ok());
        assert!(routes.next_check().is_some());
        routes.connect(&Connection { own: true, proxies: Vec::new() });
        assert_eq!((routes.next_check(), search(&mut routes, &|_| answer(200, &[])).0.len()), (None, 1));
    }

    #[test]
    fn lines_without_an_address_tell_why() {
        let link = "https://proxies.example.com/list/token"; // 10.0.0.8 and 10.0.0.9
        let mut routes = routes(true, &[link, "10.0.0.9:80"]);
        assert_eq!(routes.network().unused, []);
        check(&mut routes);
        assert_eq!(routes.network().unused, [("http://10.0.0.9:80".to_string(), "already used by another line")]);

        let many: Vec<String> = (0..=MOST_PROXIES).map(|n| format!("10.0.1.{n}:80")).collect();
        let mut routes = working(true, &many.iter().map(String::as_str).collect::<Vec<_>>());
        let network = routes.network();
        assert_eq!((network.routes.len(), network.unused), (MOST_PROXIES + 1, vec![("http://10.0.1.100:80".to_string(), TOO_MANY)]));
    }

    #[test]
    fn an_address_that_comes_back_keeps_its_limit() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        let both = routes.connection.clone();
        for _ in 0..2 {
            let _ = search(&mut routes, &|_| answer(429, &[("retry-after", "60")]));
        }
        routes.connect(&Connection { own: true, proxies: Vec::new() });
        assert_eq!(routes.routes.len(), 1);
        routes.connect(&both);
        assert!(routes.network().routes.iter().all(|r| r.limited_until.is_some() && r.health == Health::Works));
    }

    #[test]
    fn a_list_is_read_from_its_link() {
        let link = "https://proxies.example.com/list/token";
        let mut routes = working(false, &[link, "10.0.0.9:80"]);
        let network = routes.network();
        let names: Vec<_> = network.routes.iter().map(|r| (r.name.as_str(), r.source == link)).collect();
        assert_eq!(names, [("10.0.0.8:80", true), ("10.0.0.9:80", true)]); // the repeated one is used once

        // When it cannot be read any more, the proxies already known stay.
        routes.load_list = |_| Err(TradeError::Temporary("the site answered 404".into()));
        routes.check_all();
        check(&mut routes);
        let network = routes.network();
        assert_eq!((network.routes.len(), &network.failed_lists[..]), (2, &[(link.to_string(), "the site answered 404".to_string())][..]));
        assert!(routes.next_check().is_some_and(|at| at > Instant::now()));
    }

    #[test]
    fn proxies_at_one_address_differ_by_login() {
        let mut routes = working(false, &["gate.example.com:80:first:x", "gate.example.com:80:second:x"]);
        let network = routes.network();
        let names: Vec<_> = network.routes.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["gate.example.com:80 (first)", "gate.example.com:80 (second)"]);
    }
}
