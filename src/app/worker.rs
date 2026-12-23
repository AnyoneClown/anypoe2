//! The thread that prices the items one by one, and does everything else that needs the network.

use super::entry::Status;
use super::leagues::choose_league;
use super::{Shared, State};
use crate::item::{Item, Limits};
use crate::net::{Connection, Health};
use crate::pictures;
use crate::pricing::{Conditions, Engine, PriceResult};
use crate::retry::{pause, Retry};
use crate::settings::Settings;
use crate::trade::{LoadIcons, Market, Rates, TradeClient, TradeError};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Pauses after failed requests, in seconds: every next failure in a row waits longer.
const RETRY_PAUSES: [u64; 5] = [2, 5, 15, 30, 60];
/// After every failed attempt to load the pictures of the currencies and tablets.
const ICON_PAUSES: [u64; 3] = [20, 120, 600];
const LEAGUE_PAUSES: [u64; 4] = [30, 60, 300, 900];
/// An item that cannot be priced after this many tries is not tried again by itself.
const MAX_ATTEMPTS: usize = 5;

/// Works for as long as the program is open.
pub fn run_worker(shared: Arc<Shared>) {
    let mut worker = Worker::new(shared, Engine::new(TradeClient::default()));
    loop {
        let task = worker.wait_for_task();
        worker.perform(task);
    }
}

enum Task {
    Price {
        id: u64,
        version: u64,
        item: Box<Item>,
        custom: Option<Limits>,
        settings: Box<Settings>,
    },
    Rates(String),
    Leagues,
    /// Use other addresses, or check all of them again.
    Connect(Connection),
    CheckProxies,
    Icons(LoadIcons),
}

struct Worker<M> {
    shared: Arc<Shared>,
    engine: Engine<M>,
    /// The addresses in use, and whether any of them has worked the last time.
    connection: Connection,
    connected: bool,
    /// The same about the proxies alone. The own connection may count as working although trade
    /// refuses it, and then it takes a proxy to go on.
    proxies_work: bool,
    /// The pictures of the currencies and tablets. While they are being loaded, nothing is due.
    icons: Retry,
    /// The list of leagues.
    leagues: Retry,
    /// Temporary failures in a row, and until when to stay silent because of them.
    failures: usize,
    silent_until: Option<Instant>,
    /// Refused requests in a row. GGG restricts those who keep sending them.
    refusals: usize,
}

impl<M: Market> Worker<M> {
    fn new(shared: Arc<Shared>, engine: Engine<M>) -> Self {
        Self {
            shared,
            engine,
            connection: Settings::default().connection(),
            connected: true,
            proxies_work: false,
            icons: Retry::new(&ICON_PAUSES),
            leagues: Retry::new(&LEAGUE_PAUSES),
            failures: 0,
            silent_until: None,
            refusals: 0,
        }
    }

    /// There is a new connection, so what has failed before may work now.
    fn skip_pauses(&mut self, now: Instant) {
        self.leagues.start_over(now);
        self.engine.skip_rates_pause(now);
    }

    fn wait_for_task(&mut self) -> Task {
        let shared = self.shared.clone();
        let mut state = shared.lock();
        loop {
            let now = Instant::now();
            // Whatever changes the queue holds this same lock, so no change can slip in between.
            let wait_until = match self.next_task(&mut state, now) {
                Ok(task) => return task,
                Err(until) => until,
            };
            state = shared.wait(state, wait_until);
        }
    }

    /// The next thing to do, or until when there is nothing (`None`: until something changes).
    fn next_task(&mut self, state: &mut State, now: Instant) -> Result<Task, Option<Instant>> {
        if std::mem::take(&mut state.network_changed) {
            state.network = self.engine.market.network();
            // Whatever the queue is waiting for, another address may be free. An item woken for nothing
            // sends no request, and the pause after a failure is kept in `silent_until`.
            state.entries.iter_mut().for_each(|e| e.not_before = None);
            let working = || state.network.routes.iter().filter(|r| r.health == Health::Works);
            let (connected, proxies_work) = (working().next().is_some(), working().any(|r| !r.source.is_empty()));
            if connected && !self.connected || proxies_work && !self.proxies_work {
                self.skip_pauses(now);
            }
            (self.connected, self.proxies_work) = (connected, proxies_work);
        }
        if let Some(complete) = state.icons_answer.take() {
            if complete {
                self.icons.at = None;
            } else {
                self.icons.fails(now);
            }
        }
        let connection = state.settings.connection();
        if connection != self.connection || std::mem::take(&mut state.check_proxies) {
            return Ok(Task::Connect(connection));
        }
        let next_check = self.engine.market.next_check();
        if next_check.is_some_and(|at| at <= now) {
            return Ok(Task::CheckProxies);
        }
        // They come first and in a thread of their own, so they do not wait for the queue, nor the queue for
        // them. Without a connection they have to wait for one, and it will be announced.
        if let Some(load) = self.icons.is_due(now).then(|| self.engine.market.icons()).flatten() {
            return Ok(Task::Icons(load));
        }
        let leagues_due = self.leagues.is_due(now);
        let next_icons = self.icons.at.filter(|at| *at > now);
        let mut wait_until = self.leagues.at.into_iter().chain(next_check).chain(next_icons).min();
        let mut limited_until: Option<Instant> = None;
        // The saved league may be over, so the list comes first, unless it does not load.
        if leagues_due && !self.leagues.has_failed() {
            return Ok(Task::Leagues);
        }
        if !state.settings.league.is_empty() {
            let silent = self.silent_until.filter(|until| *until > now);
            let settings = &state.settings;
            // The newest item comes first: it is the one the player is looking at. One that has to
            // wait for the limit does not hold up the others: they may already be answerable.
            for entry in state.entries.iter_mut().filter(|e| e.status == Status::Pending) {
                match entry.not_before.max(silent).filter(|at| *at > now) {
                    Some(at) => limited_until = Some(limited_until.map_or(at, |t| t.min(at))),
                    None => {
                        entry.status = Status::Working;
                        return Ok(Task::Price {
                            id: entry.id,
                            version: entry.version,
                            item: Box::new(entry.item.clone()),
                            custom: entry.custom.clone(),
                            settings: Box::new(settings.clone()),
                        });
                    }
                }
            }
            let retry = self.engine.rates_retry(&state.settings.league);
            if (state.rates.is_none() || retry.is_some_and(|at| at <= now)) && !leagues_due {
                return Ok(Task::Rates(state.settings.league.clone()));
            }
            wait_until = wait_until.into_iter().chain(retry).min();
        }
        if leagues_due {
            return Ok(Task::Leagues);
        }
        if state.waiting_until != limited_until {
            state.waiting_until = limited_until;
            self.shared.redraw_after(Duration::ZERO);
        }
        if limited_until.is_none() && self.failures > 0 {
            // Nothing is being tried any more, and the next item does not have to wait for its first try.
            (self.failures, self.silent_until) = (0, None);
            if state.trade_problem.take().is_some() {
                self.shared.redraw_after(Duration::ZERO);
            }
        }
        if let Some(at) = limited_until {
            wait_until = Some(wait_until.map_or(at, |t| t.min(at)));
        }
        Err(wait_until)
    }

    fn perform(&mut self, task: Task) {
        match task {
            Task::Price { id, version, item, custom, settings } => {
                // Most answers need a request and take longer than this; those that do not would
                // only make the row flicker.
                self.shared.redraw_after(Duration::from_millis(60));
                let engine = &mut self.engine;
                let outcome = catch_unwind(AssertUnwindSafe(|| engine.price(&item, custom.as_deref(), &settings)));
                // Not newer ones: with those, nobody would notice that this price needs another search.
                let rates = engine.known_rates(&settings.league);
                let answer = match outcome {
                    Ok(Ok(result)) => (Some(result), None),
                    Ok(Err(stop)) => (stop.so_far.map(|r| *r), Some(stop.error)),
                    Err(_) => (None, Some(TradeError::Rejected("internal error".into()))),
                };
                self.finish(id, version, Conditions::new(&item, custom.as_deref(), &settings), &settings.league, rates, answer);
            }
            Task::Rates(league) => {
                let rates = self.engine.rates(&league);
                let mut state = self.shared.lock();
                if state.settings.league == league {
                    state.set_rates(rates);
                }
            }
            Task::Leagues => self.load_leagues(),
            Task::Connect(connection) => {
                if self.connection == connection {
                    self.engine.market.check_all();
                } else {
                    self.engine.market.connect(&connection);
                    self.connection = connection;
                }
                // Whatever the queue is waiting for, a new address does not have to.
                (self.failures, self.silent_until) = (0, None);
                self.skip_pauses(Instant::now());
                let mut state = self.shared.lock();
                state.network_changed = true;
                state.trade_problem = None;
                state.entries.iter_mut().for_each(|e| e.not_before = None);
            }
            Task::Icons(load) => {
                self.icons.at = None;
                let shared = self.shared.clone();
                std::thread::spawn(move || {
                    let (icons, complete) = load(&|name| pictures::picture(name).is_some());
                    pictures::keep(icons);
                    pictures::stop_waiting();
                    shared.lock().icons_answer = Some(complete);
                    shared.changed();
                });
            }
            Task::CheckProxies => {
                let checks = self.engine.market.checks();
                self.shared.lock().network_changed = true;
                for check in checks {
                    let shared = self.shared.clone();
                    std::thread::spawn(move || {
                        check();
                        shared.lock().network_changed = true;
                        shared.changed();
                    });
                }
            }
        }
        self.shared.redraw_after(Duration::ZERO);
    }

    /// Writes the answer down and decides what happens to the queue.
    fn finish(
        &mut self,
        id: u64,
        version: u64,
        conditions: Conditions,
        league: &str,
        rates: Option<Rates>,
        (result, error): (Option<PriceResult>, Option<TradeError>),
    ) {
        let now = Instant::now();
        let mut state = self.shared.lock();
        state.network = self.engine.market.network();
        let is_current = state.settings.league == league;
        if let Some(rates) = rates.filter(|_| is_current) {
            state.set_rates(rates);
        }

        let finished = error.is_none();
        let mut not_before = None;
        let mut failed = None;
        let mut message = None;
        match error {
            None => {
                (self.failures, self.refusals) = (0, 0);
                state.trade_problem = None;
            }
            Some(TradeError::Limited(until)) => not_before = Some(until),
            Some(TradeError::Temporary(text)) => {
                let until = now + pause(&RETRY_PAUSES, self.failures);
                self.failures += 1;
                self.silent_until = Some(until);
                not_before = Some(until);
                state.trade_problem = Some(text.clone());
                message = Some(text);
            }
            Some(TradeError::Rejected(text)) => {
                // What was wrong with a search in another league says nothing about this one.
                (self.failures, self.refusals) = (0, self.refusals + is_current as usize);
                state.trade_problem = None; // trade does answer, and the row tells about the rest
                failed = Some(text);
            }
            Some(TradeError::Refused(text)) => {
                (self.failures, self.refusals) = (0, self.refusals + 1);
                state.trade_problem = Some(text.clone());
                failed = Some(text);
            }
        }

        let (settings, rates) = (state.settings.clone(), state.rates.unwrap_or_default());
        if let Some(entry) = state.entry(id, version) {
            // Half of an answer is better than none, but not than the previous price.
            let useful = |r: &PriceResult| finished || (entry.result.is_none() && r.estimate.price.is_some());
            if let Some(mut result) = result.filter(useful) {
                // The price settings may have changed while the request was on its way.
                result.estimate_again(&rates, &settings);
                entry.set_result(result, conditions, &settings);
            }
            if let Some(text) = message {
                entry.attempts += 1;
                if entry.attempts >= MAX_ATTEMPTS {
                    failed = Some(text);
                }
            }
            entry.not_before = not_before;
            entry.set_status(match failed.clone() {
                Some(text) => Status::Failed(text),
                None if not_before.is_some() => Status::Pending,
                None => Status::Done,
            });
        }
        if let Some(text) = failed.filter(|_| self.refusals >= 2) {
            for entry in state.entries.iter_mut().filter(|e| e.status == Status::Pending) {
                entry.set_status(Status::Failed(text.clone()));
            }
            self.refusals = 0;
        }
    }

    fn load_leagues(&mut self) {
        let answer = self.engine.market.leagues();
        let refused = matches!(answer, Err(TradeError::Refused(_)));
        let mut state = self.shared.lock();
        let problem = match answer {
            Ok(leagues) if !leagues.is_empty() => {
                self.leagues.at = None;
                let detected = choose_league(&mut state, leagues);
                drop(state);
                if detected {
                    let _ = self.shared.save_settings(); // not worth a message: it will be detected again
                }
                return;
            }
            Ok(_) => "trade has no leagues right now".into(),
            Err(TradeError::Limited(until)) => {
                self.leagues.at = Some(until);
                return;
            }
            Err(TradeError::Temporary(text) | TradeError::Rejected(text) | TradeError::Refused(text)) => text,
        };
        // Refused requests are counted, so the next one is sent much later.
        let failed = if refused { Retry::fails_badly } else { Retry::fails };
        failed(&mut self.leagues, Instant::now());
        if state.settings.league.is_empty() {
            state.trade_problem = Some(format!("Could not load the leagues: {problem}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::state::tests::text;
    use super::*;

    use crate::item::Measure;
    use crate::net::{Network, RouteStatus};
    use crate::pricing::CACHE_TIME;
    use crate::trade::{Listing, SearchResult};
    use serde_json::Value;
    use std::collections::VecDeque;

    /// Answers searches with the prepared errors first, and then with five listings.
    #[derive(Default)]
    struct Script {
        /// The answers to the first searches.
        errors: VecDeque<TradeError>,
        /// The rates do not load, and everybody asks for Divine Orbs.
        no_rates: bool,
        /// The same, but the rates do load once something has been searched for.
        late_rates: bool,
        /// Whoever is found by the second search or a later one asks for Exalted Orbs all the same.
        weaker_in_exalted: bool,
        leagues: VecDeque<Result<Vec<String>, TradeError>>,
        searches: usize,
        /// The proxies in use, and how many times all of them were checked.
        proxies: Vec<String>,
        checks: usize,
        /// Whether each address works. The first one is the own connection.
        works: Vec<bool>,
        icons: bool,
    }

    impl Market for Script {
        fn leagues(&mut self) -> Result<Vec<String>, TradeError> {
            self.leagues.front().cloned().unwrap_or(Ok(vec!["Standard".into()]))
        }
        fn search(&mut self, _: &str, _: &Value) -> Result<SearchResult, TradeError> {
            self.searches += 1;
            match self.errors.pop_front() {
                Some(error) => Err(error),
                None => Ok(SearchResult { id: "id".into(), ids: (0..5).map(|n| n.to_string()).collect(), total: 5 }),
            }
        }
        fn fetch(&mut self, _: &str, ids: &[String]) -> Result<Vec<Listing>, TradeError> {
            let in_divine = (self.no_rates || self.late_rates) && !(self.weaker_in_exalted && self.searches > 1);
            let listing = |id: &String| Listing {
                seller: id.clone(),
                amount: if in_divine { 1.0 } else { 10.0 },
                currency: if in_divine { "divine" } else { "exalted" }.into(),
                indexed: None,
                instant: true,
                corrupted: false,
                values: (0..5).map(|i| (Measure::Property(i), 90)).collect(),
            };
            Ok(ids.iter().map(listing).collect())
        }
        fn rates(&mut self, _: &str) -> Result<Rates, TradeError> {
            if self.no_rates {
                return Err(TradeError::Temporary("no connection".into()));
            }
            if self.late_rates && self.searches == 0 {
                return Err(TradeError::Limited(Instant::now()));
            }
            Ok(Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]))
        }
        fn connect(&mut self, connection: &Connection) {
            self.proxies = connection.proxies.clone();
        }
        fn check_all(&mut self) {
            self.checks += 1;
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
        fn icons(&self) -> Option<LoadIcons> {
            self.icons.then(|| Box::new(|_: &dyn Fn(&str) -> bool| (Vec::new(), false)) as LoadIcons)
        }
    }

    fn worker(errors: Vec<TradeError>, stones: &[&str]) -> Worker<Script> {
        let shared = Shared::new(Settings { league: "Standard".into(), ..Settings::default() });
        for stone in stones {
            assert!(shared.lock().add(&text(stone)));
        }
        let market = Script { errors: errors.into(), ..Script::default() };
        let mut worker = Worker::new(shared, Engine::new(market));
        worker.leagues.at = None;
        worker
    }

    impl Worker<Script> {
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
    }

    #[test]
    fn stones_are_priced_newest_first() {
        let mut w = worker(vec![], &["A", "B"]);
        let first = w.next();
        assert!(matches!(first, Ok(Task::Price { id: 2, .. })));
        w.shared.lock().entries[0].status = Status::Pending;
        assert_eq!(w.drain(), None);
        assert_eq!(w.statuses(), [Status::Done, Status::Done]);
        assert_eq!(w.engine.market.searches, 1); // the stones are alike
        let state = w.shared.lock();
        assert_eq!(state.total(), (2, 20.0));
        assert!(state.rates.as_ref().unwrap().is_complete());
        assert!(state.entries.iter().all(|e| e.has_answer() && !e.is_answer_seen()), "the answers have only just come");
    }

    #[test]
    fn waiting_for_the_limit_does_not_block_the_queue() {
        let until = Instant::now() + Duration::from_secs(100);
        let mut w = worker(vec![TradeError::Limited(until)], &["A", "B"]);
        assert_eq!(w.drain(), Some(until));
        assert_eq!(w.statuses(), [Status::Pending, Status::Done]);
        assert_eq!(w.shared.lock().waiting_until, Some(until));
        w.shared.lock().entries[0].not_before = None;
        assert_eq!(w.drain(), None);
        assert_eq!(w.statuses(), [Status::Done, Status::Done]);
        assert_eq!(w.shared.lock().waiting_until, None);
    }

    #[test]
    fn new_proxies_help_at_once() {
        let until = Instant::now() + Duration::from_secs(100);
        let mut w = worker(vec![TradeError::Limited(until)], &["A"]);
        assert_eq!(w.drain(), Some(until));
        let proxies = vec!["http://10.0.0.1:80".to_string()];
        let settings = Settings { proxies: proxies.clone(), ..w.shared.lock().settings.clone() };
        w.shared.lock().apply_settings(settings);
        assert_eq!(w.drain(), None);
        assert_eq!((w.statuses(), &w.engine.market.proxies, w.engine.market.checks), (vec![Status::Done], &proxies, 0));
        w.shared.lock().check_proxies();
        w.drain();
        assert_eq!(w.engine.market.checks, 1);
    }

    #[test]
    fn everything_that_waits_goes_on_when_an_address_starts_working() {
        let until = Instant::now() + Duration::from_secs(1800);
        let mut w = worker(vec![TradeError::Limited(until)], &["A"]);
        w.engine.market.no_rates = true;
        w.engine.market.works = vec![false];
        w.engine.market.leagues = [Err(TradeError::Refused("trade answered 403".into()))].into();
        w.leagues.at = Some(Instant::now());
        assert!(w.drain().is_some());
        assert_eq!((w.statuses(), w.shared.lock().leagues.len()), (vec![Status::Pending], 0));

        // This is what a check does when it ends.
        (w.engine.market.no_rates, w.engine.market.works) = (false, vec![true]);
        w.engine.market.leagues.clear();
        w.shared.lock().network_changed = true;
        assert_eq!(w.drain(), None);
        assert_eq!((w.statuses(), w.shared.lock().leagues.len()), (vec![Status::Done], 1));
        assert!(w.shared.lock().rates.as_ref().unwrap().is_complete());

        // The same is true for a proxy the player adds, or a check the player asks for.
        w.engine.market.leagues = [Err(TradeError::Refused("trade answered 403".into()))].into();
        w.leagues.at = Some(Instant::now());
        assert!(w.drain().is_some());
        w.engine.market.leagues.clear();
        w.shared.lock().check_proxies();
        assert_eq!(w.drain(), None);

        // Trade refuses the own connection, which counts as working, and then a list brings a proxy.
        w.engine.market.leagues = [Err(TradeError::Refused("trade answered 403".into()))].into();
        w.leagues.at = Some(Instant::now());
        assert!(w.drain().is_some());
        w.engine.market.leagues.clear();
        for (works, waits) in [(vec![true, false], true), (vec![true, true], false)] {
            w.engine.market.works = works;
            w.shared.lock().network_changed = true;
            assert_eq!(w.drain().is_some(), waits);
        }
    }

    #[test]
    fn pictures_are_loaded_until_there_are_all_of_them() {
        let mut w = worker(vec![], &[]);
        assert_eq!(w.drain(), None); // without a connection nothing is even tried
        w.engine.market.icons = true;
        assert!(matches!(w.next(), Ok(Task::Icons(_))));
        for expected in [20, 120, 600, 600] {
            w.shared.lock().icons_answer = Some(false);
            let wait = w.drain().unwrap() - Instant::now();
            assert_eq!(wait.as_secs() + 1, expected);
        }
        w.shared.lock().icons_answer = Some(true);
        assert_eq!(w.drain(), None);

        let mut w = worker(vec![], &["A"]);
        w.engine.market.icons = true;
        assert!(matches!(w.next(), Ok(Task::Icons(_))), "they do not wait until everything is priced");
    }

    #[test]
    fn temporary_failures_are_retried_a_few_times() {
        let mut w = worker(vec![TradeError::Temporary("no connection".into()); MAX_ATTEMPTS], &["A"]);
        for attempt in 1..=MAX_ATTEMPTS {
            let wait = w.drain();
            let expected = if attempt < MAX_ATTEMPTS { Status::Pending } else { Status::Failed("no connection".into()) };
            assert_eq!((w.statuses(), wait.is_some()), (vec![expected], attempt < MAX_ATTEMPTS));
            // After the last attempt nothing is being tried any more.
            assert_eq!(w.shared.lock().trade_problem.is_some(), attempt < MAX_ATTEMPTS);
            w.silent_until = None;
            w.shared.lock().entries[0].not_before = None;
        }
        w.shared.lock().reprice();
        w.drain();
        assert_eq!(w.statuses(), [Status::Done]);
        assert!(w.shared.lock().trade_problem.is_none());
    }

    #[test]
    fn an_item_added_after_that_is_tried_at_once() {
        let mut w = worker(vec![TradeError::Temporary("no connection".into()); MAX_ATTEMPTS + 1], &["A"]);
        for _ in 0..MAX_ATTEMPTS {
            w.drain();
            w.silent_until = w.silent_until.map(|_| Instant::now());
            w.shared.lock().entries[0].not_before = None;
        }
        assert_eq!((w.statuses(), w.engine.market.searches), (vec![Status::Failed("no connection".into())], MAX_ATTEMPTS));
        // The last pause is a minute long, and the panel would call it the limit of trade.
        w.silent_until = Some(Instant::now() + Duration::from_secs(60));
        w.failures = MAX_ATTEMPTS;
        assert_eq!(w.drain(), None);
        assert!(w.shared.lock().add(&text("B")));
        let wait = w.drain().unwrap() - Instant::now();
        assert_eq!((w.engine.market.searches, wait.as_secs() + 1), (MAX_ATTEMPTS + 1, RETRY_PAUSES[0]));
        assert!(w.shared.lock().is_stuck());
    }

    #[test]
    fn a_rejected_retry_ends_the_retries() {
        let errors = vec![TradeError::Temporary("no connection".into()), TradeError::Rejected("trade answered 400".into())];
        let mut w = worker(errors, &["A"]);
        w.drain();
        assert!(w.shared.lock().trade_problem.is_some());
        w.silent_until = None;
        w.shared.lock().entries[0].not_before = None;
        w.drain();
        assert_eq!(w.statuses(), [Status::Failed("trade answered 400".into())]);
        assert!(w.shared.lock().trade_problem.is_none());
    }

    #[test]
    fn repeated_refusals_stop_the_queue() {
        let refused = || TradeError::Rejected("trade answered 400".into());
        let mut w = worker(vec![refused()], &["A", "B", "C"]);
        w.drain();
        assert_eq!(w.statuses(), [Status::Failed("trade answered 400".into()), Status::Done, Status::Done]);
        let mut w = worker(vec![refused(), refused()], &["A", "B", "C"]);
        w.drain();
        assert_eq!(w.engine.market.searches, 2);
        assert!(w.statuses().iter().all(|s| matches!(s, Status::Failed(_))));
        assert!(w.shared.lock().entries.iter().all(|e| !e.is_answer_seen()), "nobody could see that yet");
    }

    #[test]
    fn answer_for_a_removed_or_requeued_stone_is_dropped() {
        let w = &mut worker(vec![], &["A"]);
        let task = w.next().ok().unwrap();
        w.shared.lock().search_again(1, Some(Vec::new()));
        w.perform(task);
        assert_eq!(w.statuses(), [Status::Pending]);
        assert!(w.shared.lock().entries[0].result.is_none());
        w.drain();
        assert_eq!(w.statuses(), [Status::Done]);
    }

    #[test]
    fn changed_conditions_mark_prices_outdated() {
        let mut w = worker(vec![], &["A", "B"]);
        w.drain();
        let shared = w.shared.clone();
        let mut s = shared.lock();
        let undercut = Settings { undercut: 20, ..s.settings.clone() };
        s.apply_settings(undercut);
        assert_eq!(s.entries[0].price_ex(), Some(8.0)); // at once and without a search
        assert!(!s.entries[0].is_outdated());

        // These stones have no Item Rarity, so nothing changes for them.
        let other = Settings { compare_by: vec!["pack".into()], ..s.settings.clone() };
        s.apply_settings(other);
        assert!(!s.entries[0].is_outdated());

        let loose = Settings { similarity: 70, ..s.settings.clone() };
        s.apply_settings(loose);
        assert!(s.entries[0].is_outdated() && s.entries[0].status == Status::Done);
        s.add(&text("A"));
        assert_eq!((&s.entries[0].status, &s.entries[1].status), (&Status::Done, &Status::Pending));
        s.reprice();
        assert!(s.entries.iter().all(|e| e.status == Status::Pending && e.result.is_some()));

        let league = Settings { league: "Other".into(), ..s.settings.clone() };
        s.apply_settings(league);
        assert!(s.rates.is_none() && s.entries.iter().all(|e| e.result.is_none()));
        drop(s);
        w.drain();
        let s = shared.lock();
        assert!(s.entries.iter().all(|e| e.status == Status::Done && !e.is_outdated()));
    }

    #[test]
    fn late_rates_correct_the_prices_by_themselves() {
        let mut w = worker(vec![], &["A"]);
        w.engine.market.no_rates = true;
        let retry = w.drain().expect("the rates are asked for again later");
        assert!(retry > Instant::now());
        assert_eq!((w.statuses(), w.shared.lock().entries[0].price_ex()), (vec![Status::Done], None));

        let searches = w.engine.market.searches;
        w.engine.market.no_rates = false;
        w.engine.skip_rates_pause(Instant::now());
        assert_eq!(w.drain(), None);
        let state = w.shared.lock();
        assert_eq!(state.entries[0].price_ex(), Some(300.0));
        // Loosened only because the close listings had no known price.
        assert_eq!(state.entries[0].result.as_ref().unwrap().stage, 0);
        assert_eq!(w.engine.market.searches, searches);
    }

    #[test]
    fn rates_that_load_during_a_search_correct_its_price_too() {
        let mut w = worker(vec![], &["A"]);
        (w.engine.market.late_rates, w.engine.market.weaker_in_exalted) = (true, true);
        assert_eq!(w.drain(), None);
        let state = w.shared.lock();
        assert_eq!((state.entries[0].price_ex(), state.entries[0].result.as_ref().unwrap().stage), (Some(300.0), 0));
    }

    #[test]
    fn late_rates_correct_what_is_brought_back_too() {
        let mut w = worker(vec![], &["A"]);
        (w.engine.market.no_rates, w.engine.market.weaker_in_exalted) = (true, true);
        w.drain();
        let shared = w.shared.clone();
        assert_eq!(shared.lock().entries[0].price_ex(), Some(10.0));
        assert!(shared.lock().entries[0].result.as_ref().unwrap().stage > 0);
        shared.lock().clear();
        w.engine.market.no_rates = false;
        w.engine.skip_rates_pause(Instant::now());
        w.drain();
        shared.lock().undo();
        assert_eq!(w.drain(), None);
        let state = shared.lock();
        assert_eq!((state.entries[0].price_ex(), state.entries[0].result.as_ref().unwrap().stage), (Some(300.0), 0));
    }

    #[test]
    fn refusals_in_another_league_do_not_stop_the_queue() {
        let unknown = || TradeError::Rejected("Unknown league".into());
        let forbidden = || TradeError::Refused("trade answered 403".into());
        // One of them comes before the league is corrected, and one after that.
        for (errors, stops) in [([unknown(), unknown()], false), ([forbidden(), forbidden()], true)] {
            let mut w = worker(errors.into(), &["A", "B", "C"]);
            let first = w.next().ok().unwrap();
            w.perform(first);
            let second = w.next().ok().unwrap();
            let league = Settings { league: "Other".into(), ..w.shared.lock().settings.clone() };
            w.shared.lock().apply_settings(league);
            w.perform(second);
            w.drain();
            let failed = w.statuses().iter().all(|s| matches!(s, Status::Failed(_)));
            assert_eq!((failed, w.statuses().iter().all(|s| *s == Status::Done)), (stops, !stops));
        }
    }

    #[test]
    fn an_answer_from_the_cache_does_not_look_new() {
        let mut w = worker(vec![], &["A"]);
        w.drain();
        let shared = w.shared.clone();
        let found = shared.lock().entries[0].priced_at;
        shared.lock().search_again(1, None);
        w.drain();
        assert_eq!((w.engine.market.searches, shared.lock().entries[0].priced_at), (1, found));
        // A price this fresh is not asked for again, and an old one is, whatever the others are like.
        shared.lock().reprice();
        assert_eq!(w.statuses(), [Status::Done]);
        shared.lock().add(&text("B"));
        w.drain();
        shared.lock().entries[0].status = Status::Failed("trade answered 400".into());
        shared.lock().entries[1].priced_at = Instant::now().checked_sub(CACHE_TIME);
        shared.lock().reprice();
        assert_eq!(w.statuses(), [Status::Pending, Status::Pending]);
    }

    #[test]
    fn an_interrupted_search_keeps_the_previous_price() {
        let mut w = worker(vec![], &["A"]);
        w.drain();
        let shared = w.shared.clone();
        let task = {
            shared.lock().search_again(1, None);
            w.next_task(&mut shared.lock(), Instant::now())
        };
        let Ok(Task::Price { id, version, item, settings, .. }) = task else { panic!("there must be a stone to price") };
        let nothing = {
            let mut result = w.engine.price(&item, None, &settings).unwrap();
            result.listings.clear();
            result
        };
        let limited = TradeError::Limited(Instant::now() + Duration::from_secs(60));
        let conditions = Conditions::new(&item, None, &settings);
        w.finish(id, version, conditions, "Standard", Some(Rates::default()), (Some(nothing), Some(limited)));
        assert_eq!((w.statuses(), shared.lock().entries[0].price_ex()), (vec![Status::Pending], Some(10.0)));
    }

    #[test]
    fn stones_brought_back_follow_the_new_settings() {
        let mut w = worker(vec![], &["A"]);
        w.drain();
        let shared = w.shared.clone();
        let mut s = shared.lock();
        s.clear();
        let undercut = Settings { undercut: 20, ..s.settings.clone() };
        s.apply_settings(undercut);
        s.undo();
        assert_eq!(s.entries[0].price_ex(), Some(8.0));
        s.clear();
        let league = Settings { league: "Other".into(), ..s.settings.clone() };
        s.apply_settings(league);
        s.undo();
        assert!(s.entries[0].is_queued() && s.entries[0].result.is_none());
    }

    #[test]
    fn saved_league_is_used_while_the_list_does_not_load() {
        let mut w = worker(vec![], &["A"]);
        w.leagues.at = Some(Instant::now());
        w.engine.market.leagues = [Err(TradeError::Temporary("no connection".into()))].into();
        assert!(w.drain().is_some_and(|at| at > Instant::now() + Duration::from_secs(20)));
        assert_eq!(w.statuses(), [Status::Done]);
        assert!(w.shared.lock().trade_problem.is_none());
    }
}
