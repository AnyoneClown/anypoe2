//! A made-up market answers the worker. The tests of every subject have a file of their own.

mod goods;
mod mistakes;
mod network;
mod past;
mod queue;
mod rates;
mod shop;
mod storm;
mod together;

use super::queue::{MAX_ATTEMPTS, MOST_AT_ONCE, RETRY_PAUSES};
use super::*;
use crate::entry::Status;
use item::testing::text;
use item::Measure;
use net::{Check, Network, RouteStatus};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Mutex;
use std::time::Duration;
use trade::{Listing, Offer, SearchResult};

type Past = Result<(Rates, Goods), TradeError>;

/// Answers searches with the prepared errors first, and then with five listings.
#[derive(Default)]
struct Script {
    /// The answers to the first searches.
    errors: VecDeque<TradeError>,
    /// The rates do not load, and everybody asks for Divine Orbs.
    no_rates: bool,
    /// Whoever is found by the second search or a later one asks for Exalted Orbs all the same.
    weaker_in_exalted: bool,
    /// Only this many searches can be sent at once.
    free_searches: Option<usize>,
    /// The same in the limits for a minute or longer, if they are different, and when they have room again.
    long_limits: Option<(usize, Instant)>,
    leagues: VecDeque<Result<Vec<String>, TradeError>>,
    /// What was searched for.
    searches: Vec<Value>,
    fetches: usize,
    /// The proxies in use, and how many times all of them were checked.
    proxies: Vec<String>,
    checks: usize,
    /// Whether each address works. The first one is the own connection.
    works: Vec<bool>,
    /// When a proxy has to be checked.
    next_check: Option<Instant>,
    icons: bool,
    /// The goods whose pictures were asked for, time after time. All of them load.
    pictures: RefCell<Vec<Vec<&'static str>>>,
    /// How many listings each search finds, instead of five.
    found: Option<usize>,
    /// So many of the next searches find a mistake in this program.
    mistakes: usize,
    /// What the player sells, and how many of them no search shows: the last ones.
    wares: Vec<Offer>,
    hidden: usize,
    /// The searches do not even tell that they have not shown everything.
    hides_silently: bool,
    /// What is sent instead of the pages with what the player sells.
    page_errors: VecDeque<TradeError>,
    /// What was exchanged in the last hours, the newest first, and which of them were asked for.
    goods: Vec<Result<Goods, TradeError>>,
    hours: Vec<i64>,
    /// The same for the hours of the last days. Without it there are none.
    past: Option<fn(i64) -> Past>,
    past_hours: Vec<i64>,
}

/// Limits are known before a request is sent, and everything else only from the answer.
fn call<T: Send + 'static>(answer: Result<T, TradeError>) -> Result<Call<T>, Instant> {
    match answer {
        Err(TradeError::Limited(until)) => Err(until),
        answer => Ok(Box::new(|| answer)),
    }
}

impl Market for Script {
    fn leagues(&mut self) -> Call<Vec<String>> {
        let leagues = self.leagues.front().cloned().unwrap_or(Ok(vec!["Standard".into()]));
        Box::new(|| leagues)
    }
    fn search(&mut self, _: &str, query: &Value) -> Result<Call<SearchResult>, Instant> {
        self.searches.push(query.clone());
        if self.mistakes > 0 {
            self.mistakes -= 1;
            panic!("on purpose");
        }
        let filters = &query["query"]["filters"];
        if filters["trade_filters"]["filters"]["account"]["input"].is_string() && self.errors.is_empty() {
            let kind = filters["type_filters"]["filters"]["category"]["option"].as_str();
            let all: Vec<String> = self.wares.iter().filter(|_| kind == Some("map.waystone")).map(|offer| offer.id.clone()).collect();
            let ids = all[..all.len().saturating_sub(self.hidden)].to_vec();
            let total = if self.hides_silently { ids.len() } else { all.len() } as u64;
            return call(Ok(SearchResult { id: "shop".into(), ids, total }));
        }
        let found = self.found.unwrap_or(5);
        call(match self.errors.pop_front() {
            Some(error) => Err(error),
            None => Ok(SearchResult { id: "id".into(), ids: (0..found).map(|n| n.to_string()).collect(), total: found as u64 }),
        })
    }
    fn fetch(&mut self, _: &str, ids: &[String]) -> Result<Call<Vec<Listing>>, Instant> {
        self.fetches += 1;
        let in_divine = self.no_rates && !(self.weaker_in_exalted && self.searches.len() > 1);
        let listing = |id: &String| Listing {
            seller: id.clone(),
            amount: if in_divine { 1.0 } else { 10.0 },
            currency: if in_divine { "divine" } else { "exalted" }.into(),
            indexed: None,
            instant: true,
            corrupted: false,
            values: (0..5).map(|i| (Measure::Property(i), 90)).collect(),
            ..Listing::default()
        };
        call(Ok(ids.iter().map(listing).collect()))
    }
    fn offers(&mut self, _: &str, ids: &[String]) -> Result<Call<Vec<Offer>>, Instant> {
        assert!(ids.len() <= 10);
        if let Some(error) = self.page_errors.pop_front() {
            return call(Err(error));
        }
        call(Ok(self.wares.iter().filter(|offer| ids.contains(&offer.id)).cloned().collect()))
    }
    fn rates(&mut self, _: &str) -> Call<Rates> {
        let answer = if self.no_rates {
            Err(TradeError::Temporary("no connection".into()))
        } else {
            Ok(Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]))
        };
        Box::new(move || answer)
    }
    fn goods(&mut self, _: &str, hour: i64) -> Call<Goods> {
        self.hours.push(hour);
        let back = unix_now() / 3600 - hour / 3600;
        let answer = self.goods.get(back as usize - 1).cloned().unwrap_or(Ok(Goods::default()));
        Box::new(|| answer)
    }
    fn past(&mut self, _: &str, hour: i64) -> Option<Call<(Rates, Goods)>> {
        let answer = self.past?(hour);
        self.past_hours.push(hour);
        Some(Box::new(|| answer))
    }
    fn free_searches(&self) -> usize {
        self.free_searches.unwrap_or(usize::MAX)
    }
    fn room_at(&self, seconds: u32, searches: usize) -> Option<Instant> {
        let short = (self.free_searches(), Instant::now() + Duration::from_secs(10));
        let (free, more_at) = self.long_limits.filter(|_| seconds >= 60).unwrap_or(short);
        (free < searches).then_some(more_at)
    }
    fn connect(&mut self, connection: &Connection) {
        self.proxies = connection.proxies.clone();
    }
    fn check_all(&mut self) {
        self.checks += 1;
    }
    fn next_check(&self) -> Option<Instant> {
        self.next_check
    }
    fn checks(&mut self) -> Vec<Check> {
        self.next_check.take().map(|_| Box::new(|| {}) as Check).into_iter().collect()
    }
    fn network(&mut self) -> Network {
        let route = |(index, works): (usize, &bool)| RouteStatus {
            source: if index == 0 { String::new() } else { "http://10.0.0.1:80".into() },
            name: String::new(),
            health: if *works { Health::Works } else { Health::Checking },
            limited_until: None,
            usage: Vec::new(),
        };
        Network { routes: self.works.iter().enumerate().map(route).collect(), ..Default::default() }
    }
    fn icons(&self, goods: Vec<&'static str>) -> Option<LoadIcons> {
        let complete = !goods.is_empty();
        self.pictures.borrow_mut().push(goods);
        self.icons.then(|| Box::new(move |_: &dyn Fn(&str) -> bool| (Vec::new(), complete)) as LoadIcons)
    }
}

/// Waystones of different tiers have nothing in common.
fn tiers(tiers: std::ops::Range<u32>) -> Vec<String> {
    tiers.map(|tier| text("A").replace("15", &tier.to_string())).collect()
}

/// A worker with these items in its queue. Every request is answered before the next thing is done.
fn worker(errors: Vec<TradeError>, stones: &[&str]) -> Worker<Script> {
    let shared = Shared::new(Settings { league: "Standard".into(), ..Settings::default() });
    for stone in stones {
        assert!(shared.lock().add(&text(stone)));
    }
    let mut worker = Worker::new(shared, Script { errors: errors.into(), ..Script::default() });
    worker.run = Box::new(|job| job());
    worker.leagues.at = None;
    worker
}

/// The requests that have been sent and not answered yet.
type OnTheirWay = Rc<RefCell<Vec<Job>>>;

/// From now on every answer comes when the test wants it to.
fn hold<M>(worker: &mut Worker<M>) -> OnTheirWay {
    let jobs = OnTheirWay::default();
    let sent = jobs.clone();
    worker.run = Box::new(move |job| sent.borrow_mut().push(job));
    jobs
}

impl<M: Market> Worker<M> {
    fn next(&mut self) -> Result<Task, Option<Instant>> {
        let shared = self.shared.clone();
        let mut state = shared.lock();
        self.next_task(&mut state, Instant::now())
    }

    /// Works until there is nothing to do right now, and returns when to continue.
    fn drain(&mut self) -> Option<Instant> {
        loop {
            match self.next() {
                Ok(task) => self.perform(task),
                Err(until) => return until,
            }
        }
    }

    fn statuses(&self) -> Vec<Status> {
        self.shared.lock().entries.iter().map(|e| e.status.clone()).collect()
    }

    /// The pause after a failure, or until an address may send a request again, is over.
    fn stop_waiting(&mut self) {
        self.queue.silent_until = None;
        self.queue.look_for_addresses();
    }
}
