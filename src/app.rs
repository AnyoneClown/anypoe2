//! The list of waystones and the thread that prices them one by one.

use crate::connection::{Connection, Health, Network};
use crate::parser::{self, Values, Waystone};
use crate::pricing::{Conditions, Engine, PriceResult, CACHE_TIME};
use crate::rates::Rates;
use crate::settings::{Settings, Sort};
use crate::trade::{LoadIcons, Market, TradeClient, TradeError};
use crate::ui::set_pictures;
use eframe::egui;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// Pauses after failed requests, in seconds: every next failure in a row waits longer.
const RETRY_PAUSES: [u64; 5] = [2, 5, 15, 30, 60];
/// After every failed attempt to load the pictures of the currencies.
const ICON_PAUSES: [u64; 3] = [20, 120, 600];
const LEAGUE_PAUSES: [u64; 4] = [30, 60, 300, 900];
/// A stone that cannot be priced after this many tries is not tried again by itself.
const MAX_ATTEMPTS: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Pending,
    Working,
    Done,
    Failed(String),
}

pub struct Entry {
    pub id: u64,
    pub stone: Waystone,
    pub status: Status,
    /// Stays visible while the stone is being priced again.
    pub result: Option<PriceResult>,
    pub priced_at: Option<Instant>,
    /// Search minimums chosen by hand.
    pub custom: Option<Values>,
    /// What the result was found with.
    pub conditions: Option<Conditions>,
    /// Grows when the stone is queued again; the answer to the previous request is then dropped.
    version: u64,
    attempts: usize,
    /// The queue does not touch the stone before this moment.
    not_before: Option<Instant>,
}

impl Entry {
    pub fn is_queued(&self) -> bool {
        matches!(self.status, Status::Pending | Status::Working)
    }

    /// The suggested price in Exalted Orbs.
    pub fn price_ex(&self) -> Option<f64> {
        Some(self.result.as_ref()?.estimate.price.as_ref()?.ex)
    }

    fn queue(&mut self) {
        self.status = Status::Pending;
        self.version += 1;
        self.attempts = 0;
        self.not_before = None;
    }

    fn is_old(&self) -> bool {
        self.priced_at.is_none_or(|at| at.elapsed() >= CACHE_TIME)
    }

    /// The price was found with conditions that are no longer set.
    pub fn is_outdated(&self, settings: &Settings) -> bool {
        self.conditions.as_ref().is_some_and(|c| *c != Conditions::new(&self.stone, self.custom, settings))
    }

    /// A new search can tell something new about this stone.
    pub fn needs_search(&self, settings: &Settings) -> bool {
        !self.is_queued() && (matches!(self.status, Status::Failed(_)) || self.is_old() || self.is_outdated(settings))
    }
}

/// A message in the footer that disappears by itself.
#[derive(Clone)]
pub struct Notice {
    pub text: String,
    pub at: Instant,
    /// The notice is about removed stones that can still be brought back.
    pub undo: bool,
}

#[derive(Default)]
pub struct State {
    /// Newest first.
    pub entries: Vec<Entry>,
    pub selected: Option<u64>,
    pub settings: Settings,
    pub leagues: Vec<String>,
    pub rates: Option<Rates>,
    /// The addresses requests are sent from, and how much of their limits is used up.
    pub network: Network,
    /// Something in `network` has changed, or all proxies must be checked again.
    network_changed: bool,
    check_proxies: bool,
    /// An attempt to load the pictures of the currencies has ended, and whether it has brought them all.
    icons_answer: Option<bool>,
    /// Until when the queue waits for the trade limit.
    pub waiting_until: Option<Instant>,
    pub notice: Option<Notice>,
    /// What does not work right now; shown until it is fixed.
    pub hotkey_problem: Option<String>,
    pub trade_problem: Option<String>,
    pub game_found: bool,
    /// What the last Clear or Remove took away.
    removed: Vec<Entry>,
    next_id: u64,
}

impl State {
    pub fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice { text: text.into(), at: Instant::now(), undo: false });
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.entries.iter().find(|e| Some(e.id) == self.selected)
    }

    fn entry(&mut self, id: u64, version: u64) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.id == id && e.version == version)
    }

    /// The stones in the order the list shows them.
    pub fn sorted(&self) -> Vec<&Entry> {
        let mut entries: Vec<&Entry> = self.entries.iter().collect();
        let place = |e: &Entry| {
            if e.price_ex().is_some() {
                1
            } else if e.is_queued() {
                0
            } else {
                2
            }
        };
        // The stones just added stay on top, and those that cannot be priced go to the bottom.
        let by_price =
            |a: &&Entry, b: &&Entry| place(a).cmp(&place(b)).then(b.price_ex().unwrap_or(0.0).total_cmp(&a.price_ex().unwrap_or(0.0)));
        match self.settings.sort {
            Sort::Newest => {}
            Sort::Price => entries.sort_by(by_price),
            Sort::Tier => entries.sort_by(|a, b| b.stone.tier.cmp(&a.stone.tier).then_with(|| by_price(a, b))),
        }
        entries
    }

    /// Adds a stone and selects it. The same stone is not added twice, but its price is refreshed
    /// if it is no longer current. Returns `false` when the text is not a waystone.
    pub fn add(&mut self, text: &str) -> bool {
        let Some(stone) = parser::parse(text) else { return false };
        if let Some(known) = self.entries.iter_mut().find(|e| e.stone.identity == stone.identity) {
            known.stone = stone; // the price note may have changed
            if known.needs_search(&self.settings) {
                known.queue();
            }
            self.selected = Some(known.id);
            return true;
        }
        self.next_id += 1;
        self.selected = Some(self.next_id);
        let entry = Entry {
            id: self.next_id,
            stone,
            status: Status::Pending,
            result: None,
            priced_at: None,
            custom: None,
            conditions: None,
            version: 0,
            attempts: 0,
            not_before: None,
        };
        self.entries.insert(0, entry);
        true
    }

    /// Prices one stone again, with search minimums chosen by hand if there are any.
    pub fn search_again(&mut self, id: u64, custom: Option<Values>) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.custom = custom;
            entry.queue();
        }
    }

    /// Queues the stones whose price is old, outdated or was not found.
    pub fn reprice(&mut self) {
        for entry in self.entries.iter_mut().filter(|e| e.needs_search(&self.settings)) {
            entry.queue();
        }
    }

    /// Prices are recalculated at once from the listings already found. New searches are only made
    /// after a change of league; otherwise it is up to the user, because the trade limit is small.
    pub fn apply_settings(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.settings, settings);
        if self.settings.league != old.league {
            self.rates = None;
            for entry in self.entries.iter_mut().chain(&mut self.removed) {
                entry.result = None;
                entry.conditions = None;
                entry.queue();
            }
            return;
        }
        self.estimate_again();
    }

    fn set_rates(&mut self, rates: Rates) {
        if self.rates.as_ref() == Some(&rates) {
            return;
        }
        if rates.is_complete() && self.rates.as_ref().is_some_and(|old| !old.is_complete()) {
            // Without the rates close listings looked useless, so weaker stones were searched for.
            // The close ones are usually still in the cache.
            let loosened = |e: &&mut Entry| e.status == Status::Done && e.result.as_ref().is_some_and(|r| r.stage > 0);
            self.entries.iter_mut().filter(loosened).for_each(Entry::queue);
        }
        self.rates = Some(rates);
        self.estimate_again();
    }

    fn estimate_again(&mut self) {
        let rates = self.rates.clone().unwrap_or_default();
        for result in self.entries.iter_mut().chain(&mut self.removed).filter_map(|e| e.result.as_mut()) {
            result.estimate_again(&rates, &self.settings);
        }
    }

    /// Asks the pricing thread to check every proxy and to read the lists again.
    pub fn check_proxies(&mut self) {
        self.check_proxies = true;
    }

    pub fn remove(&mut self, id: u64) {
        let Some(index) = self.entries.iter().position(|e| e.id == id) else { return };
        if self.selected == Some(id) {
            // The next stone in the list, or the previous one at its end.
            let shown = self.sorted();
            let place = shown.iter().position(|e| e.id == id).unwrap_or(0);
            let neighbour = shown.get(place + 1).or(place.checked_sub(1).and_then(|i| shown.get(i)));
            self.selected = neighbour.map(|e| e.id);
        }
        let entry = self.entries.remove(index);
        let text = format!("Removed {}", entry.stone.name);
        self.removed = vec![entry];
        self.notice = Some(Notice { text, at: Instant::now(), undo: true });
    }

    pub fn clear(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        self.removed = std::mem::take(&mut self.entries);
        self.selected = None;
        let text = format!("Cleared {}", plural(self.removed.len(), "waystone"));
        self.notice = Some(Notice { text, at: Instant::now(), undo: true });
    }

    /// Brings back what the last `remove` or `clear` took away.
    pub fn undo(&mut self) {
        self.notice = None;
        for mut entry in std::mem::take(&mut self.removed) {
            if self.entries.iter().any(|e| e.stone.identity == entry.stone.identity) {
                continue; // added again in the meantime
            }
            if entry.is_queued() {
                entry.queue();
            }
            self.selected.get_or_insert(entry.id);
            self.entries.push(entry);
        }
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.id)); // newest first
    }

    /// The stone is in the list or can still be brought back.
    pub fn remembers(&self, id: u64) -> bool {
        self.entries.iter().chain(&self.removed).any(|e| e.id == id)
    }

    /// Too late to undo once the notice about it is gone.
    pub fn dismiss_notice(&mut self) {
        self.notice = None;
        self.removed.clear();
    }

    /// How many stones are priced and what they are worth together, in Exalted Orbs.
    pub fn total(&self) -> (usize, f64) {
        self.entries.iter().filter_map(Entry::price_ex).fold((0, 0.0), |(n, sum), ex| (n + 1, sum + ex))
    }
}

pub fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

#[derive(Default)]
pub struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    context: OnceLock<egui::Context>,
}

impl Shared {
    pub fn new(settings: Settings) -> Arc<Self> {
        let shared = Self::default();
        {
            let mut state = shared.lock();
            state.settings = settings;
            state.network_changed = true; // nothing is known about it yet
        }
        Arc::new(shared)
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        // A panic in another thread does not make the list unusable.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn attach(&self, context: &egui::Context) {
        let _ = self.context.set(context.clone());
    }

    /// Wakes the pricing thread and redraws the window.
    pub fn changed(&self) {
        self.wake.notify_all();
        self.redraw_after(Duration::ZERO);
    }

    fn redraw_after(&self, delay: Duration) {
        if let Some(context) = self.context.get() {
            context.request_repaint_after(delay);
        }
    }
}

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
        stone: Box<Waystone>,
        custom: Option<Values>,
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
    /// When to load the pictures of the currencies; `None` while they are being loaded and after that.
    icons_at: Option<Instant>,
    icon_failures: usize,
    /// When to ask for the league list; `None` once it is known.
    leagues_at: Option<Instant>,
    league_failures: usize,
    /// Temporary failures in a row, and until when to stay silent because of them.
    failures: usize,
    silent_until: Option<Instant>,
    /// Refused requests in a row. GGG restricts those who keep sending them.
    refusals: usize,
}

impl<M: Market> Worker<M> {
    fn new(shared: Arc<Shared>, engine: Engine<M>) -> Self {
        let connection = Connection::of(&Settings::default());
        let now = Some(Instant::now());
        Self {
            shared,
            engine,
            connection,
            connected: true,
            proxies_work: false,
            icons_at: now,
            icon_failures: 0,
            leagues_at: now,
            league_failures: 0,
            failures: 0,
            silent_until: None,
            refusals: 0,
        }
    }

    /// There is a new connection, so what has failed before may work now.
    fn skip_pauses(&mut self, now: Instant) {
        if self.leagues_at.is_some() {
            (self.leagues_at, self.league_failures) = (Some(now), 0);
        }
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
            state = match wait_until {
                Some(until) => {
                    let wait = shared.wake.wait_timeout(state, until.saturating_duration_since(now));
                    wait.unwrap_or_else(|e| e.into_inner()).0
                }
                None => shared.wake.wait(state).unwrap_or_else(|e| e.into_inner()),
            };
        }
    }

    /// The next thing to do, or until when there is nothing (`None`: until something changes).
    fn next_task(&mut self, state: &mut State, now: Instant) -> Result<Task, Option<Instant>> {
        if std::mem::take(&mut state.network_changed) {
            state.network = self.engine.market.network();
            // Whatever the queue is waiting for, another address may be free. A stone woken for nothing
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
            self.icons_at = (!complete).then(|| now + pause(&ICON_PAUSES, self.icon_failures));
            self.icon_failures += 1;
        }
        let connection = Connection::of(&state.settings);
        if connection != self.connection || std::mem::take(&mut state.check_proxies) {
            return Ok(Task::Connect(connection));
        }
        let next_check = self.engine.market.next_check();
        if next_check.is_some_and(|at| at <= now) {
            return Ok(Task::CheckProxies);
        }
        let leagues_due = self.leagues_at.is_some_and(|at| at <= now);
        let mut wait_until = self.leagues_at.into_iter().chain(next_check).min();
        let mut limited_until: Option<Instant> = None;
        // The saved league may be over, so the list comes first, unless it does not load.
        if leagues_due && self.league_failures == 0 {
            return Ok(Task::Leagues);
        }
        if !state.settings.league.is_empty() {
            let silent = self.silent_until.filter(|until| *until > now);
            let settings = &state.settings;
            // The newest stone comes first: it is the one the player is looking at. One that has to
            // wait for the limit does not hold up the others: they may already be answerable.
            for entry in state.entries.iter_mut().filter(|e| e.status == Status::Pending) {
                match entry.not_before.max(silent).filter(|at| *at > now) {
                    Some(at) => limited_until = Some(limited_until.map_or(at, |t| t.min(at))),
                    None => {
                        entry.status = Status::Working;
                        return Ok(Task::Price {
                            id: entry.id,
                            version: entry.version,
                            stone: Box::new(entry.stone.clone()),
                            custom: entry.custom,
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
        match self.icons_at {
            // Without a connection they have to wait for one, and it will be announced.
            Some(at) if at <= now => {
                if let Some(load) = self.engine.market.icons() {
                    return Ok(Task::Icons(load));
                }
            }
            at => wait_until = wait_until.into_iter().chain(at).min(),
        }
        if state.waiting_until != limited_until {
            state.waiting_until = limited_until;
            self.shared.redraw_after(Duration::ZERO);
        }
        if limited_until.is_none() && self.failures > 0 && state.trade_problem.take().is_some() {
            self.shared.redraw_after(Duration::ZERO); // nothing is being tried any more
        }
        if let Some(at) = limited_until {
            wait_until = Some(wait_until.map_or(at, |t| t.min(at)));
        }
        Err(wait_until)
    }

    fn perform(&mut self, task: Task) {
        match task {
            Task::Price { id, version, stone, custom, settings } => {
                // Most answers need a request and take longer than this; those that do not would
                // only make the row flicker.
                self.shared.redraw_after(Duration::from_millis(60));
                let engine = &mut self.engine;
                let outcome = catch_unwind(AssertUnwindSafe(|| engine.price(&stone, custom, &settings)));
                let rates = engine.rates(&settings.league);
                let answer = match outcome {
                    Ok(Ok(result)) => (Some(result), None),
                    Ok(Err(stop)) => (stop.so_far.map(|r| *r), Some(stop.error)),
                    Err(_) => (None, Some(TradeError::Rejected("internal error".into()))),
                };
                self.finish(id, version, Conditions::new(&stone, custom, &settings), &settings.league, rates, answer);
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
                self.icons_at = None;
                let shared = self.shared.clone();
                std::thread::spawn(move || {
                    let (icons, complete) = load();
                    set_pictures(icons);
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
        rates: Rates,
        (result, error): (Option<PriceResult>, Option<TradeError>),
    ) {
        let now = Instant::now();
        let mut state = self.shared.lock();
        state.network = self.engine.market.network();
        if state.settings.league == league {
            state.set_rates(rates.clone());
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
                state.trade_problem = Some(format!("Trying again: {text}"));
                message = Some(text);
            }
            Some(TradeError::Rejected(text)) => {
                (self.failures, self.refusals) = (0, self.refusals + 1);
                state.trade_problem = None; // trade does answer, and the row tells about the rest
                failed = Some(text);
            }
            Some(TradeError::Refused(text)) => {
                (self.failures, self.refusals) = (0, self.refusals + 1);
                state.trade_problem = Some(text.clone());
                failed = Some(text);
            }
        }

        let settings = state.settings.clone();
        if let Some(entry) = state.entry(id, version) {
            // Half of an answer is better than none, but not than the previous price.
            let useful = |r: &PriceResult| finished || (entry.result.is_none() && r.estimate.price.is_some());
            if let Some(mut result) = result.filter(useful) {
                // The price settings may have changed while the request was on its way.
                result.estimate_again(&rates, &settings);
                entry.priced_at = Some(result.found_at);
                entry.result = Some(result);
                entry.conditions = Some(conditions);
            }
            if let Some(text) = message {
                entry.attempts += 1;
                if entry.attempts >= MAX_ATTEMPTS {
                    failed = Some(text);
                }
            }
            entry.not_before = not_before;
            entry.status = match failed.clone() {
                Some(text) => Status::Failed(text),
                None if not_before.is_some() => Status::Pending,
                None => Status::Done,
            };
        }
        if let Some(text) = failed.filter(|_| self.refusals >= 2) {
            for entry in state.entries.iter_mut().filter(|e| e.status == Status::Pending) {
                entry.status = Status::Failed(text.clone());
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
                self.leagues_at = None;
                let detected = choose_league(&mut state, leagues);
                let settings = state.settings.clone();
                drop(state);
                if detected {
                    let _ = settings.save(); // not worth a message: it will be detected again
                }
                return;
            }
            Ok(_) => "trade has no leagues right now".into(),
            Err(TradeError::Limited(until)) => {
                self.leagues_at = Some(until);
                return;
            }
            Err(TradeError::Temporary(text) | TradeError::Rejected(text) | TradeError::Refused(text)) => text,
        };
        // Refused requests are counted, so the next one is sent much later.
        self.league_failures += if refused { LEAGUE_PAUSES.len() } else { 1 };
        self.leagues_at = Some(Instant::now() + pause(&LEAGUE_PAUSES, self.league_failures - 1));
        if state.settings.league.is_empty() {
            state.trade_problem = Some(format!("Could not load the leagues: {problem}"));
        }
    }
}

fn pause(pauses: &[u64], failures: usize) -> Duration {
    Duration::from_secs(pauses[failures.min(pauses.len() - 1)])
}

/// Private leagues are not in the public list. Their names end like this: `Friends (PL12345)`.
pub fn is_private_league(name: &str) -> bool {
    let number = name.trim_end().strip_suffix(')').and_then(|n| n.rsplit_once("(PL"));
    number.is_some_and(|(_, digits)| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Keeps the saved league while it exists. Returns whether another one was chosen.
fn choose_league(state: &mut State, leagues: Vec<String>) -> bool {
    let saved = state.settings.league.clone();
    let keep = leagues.contains(&saved) || is_private_league(&saved);
    let permanent = ["Standard", "Hardcore", "HC ", "SSF", "Ruthless"];
    let current = leagues.iter().find(|l| !permanent.iter().any(|word| l.contains(word))).unwrap_or(&leagues[0]).clone();
    state.leagues = leagues;
    if state.settings.league.is_empty() {
        state.trade_problem = None;
    }
    if keep {
        return false;
    }
    if !saved.is_empty() {
        state.notify(format!("{saved} is over, now comparing in {current}"));
    }
    state.apply_settings(Settings { league: current, ..state.settings.clone() });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::RouteStatus;
    use crate::trade::{Listing, SearchResult};
    use serde_json::Value;
    use std::collections::VecDeque;

    fn text(name: &str) -> String {
        format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nPack Size: +20%\n")
    }

    fn names(s: &State) -> Vec<&str> {
        s.entries.iter().map(|e| e.stone.name.as_str()).collect()
    }

    /// Answers searches with the prepared errors first, and then with five listings.
    #[derive(Default)]
    struct Script {
        /// The answers to the first searches.
        errors: VecDeque<TradeError>,
        /// The rates do not load, and everybody asks for Divine Orbs.
        no_rates: bool,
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
            let listing = |id: &String| Listing {
                seller: id.clone(),
                amount: if self.no_rates { 1.0 } else { 10.0 },
                currency: if self.no_rates { "divine" } else { "exalted" }.into(),
                indexed: None,
                instant: true,
                corrupted: false,
                values: [90; 5],
            };
            Ok(ids.iter().map(listing).collect())
        }
        fn rates(&mut self, _: &str) -> Result<Rates, TradeError> {
            if self.no_rates {
                return Err(TradeError::Temporary("no connection".into()));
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
            self.icons.then(|| Box::new(|| (Vec::new(), false)) as LoadIcons)
        }
    }

    fn worker(errors: Vec<TradeError>, stones: &[&str]) -> Worker<Script> {
        let shared = Shared::new(Settings { league: "Standard".into(), ..Settings::default() });
        for stone in stones {
            assert!(shared.lock().add(&text(stone)));
        }
        let market = Script { errors: errors.into(), ..Script::default() };
        let mut worker = Worker::new(shared, Engine::new(market));
        worker.leagues_at = None;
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
    fn same_stone_is_added_once() {
        let mut s = State::default();
        assert!(s.add(&text("A")) && s.add(&text("B")) && s.add(&text("A")));
        assert_eq!(names(&s), ["B", "A"]);
        assert_eq!(s.selected, Some(1)); // pressing again shows the stone already in the list
        assert!(s.add(&(text("A") + "--------\nNote: ~b/o 3 exalted\n")));
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.entries[1].stone.note.as_deref(), Some("~b/o 3 exalted"));
        assert!(!s.add("not a waystone"));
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
        w.leagues_at = Some(Instant::now());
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
        w.leagues_at = Some(Instant::now());
        assert!(w.drain().is_some());
        w.engine.market.leagues.clear();
        w.shared.lock().check_proxies();
        assert_eq!(w.drain(), None);

        // Trade refuses the own connection, which counts as working, and then a list brings a proxy.
        w.engine.market.leagues = [Err(TradeError::Refused("trade answered 403".into()))].into();
        w.leagues_at = Some(Instant::now());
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
    }

    #[test]
    fn answer_for_a_removed_or_requeued_stone_is_dropped() {
        let w = &mut worker(vec![], &["A"]);
        let task = w.next().ok().unwrap();
        w.shared.lock().search_again(1, Some([0; 5]));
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
        assert!(!s.entries[0].is_outdated(&s.settings));

        // These stones have no Item Rarity, so nothing changes for them.
        let other = Settings { compare_by: vec!["pack".into()], ..s.settings.clone() };
        s.apply_settings(other);
        assert!(!s.entries[0].is_outdated(&s.settings));

        let loose = Settings { similarity: 70, ..s.settings.clone() };
        s.apply_settings(loose);
        assert!(s.entries[0].is_outdated(&s.settings) && s.entries[0].status == Status::Done);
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
        assert!(s.entries.iter().all(|e| e.status == Status::Done && !e.is_outdated(&s.settings)));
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
        let Ok(Task::Price { id, version, stone, settings, .. }) = task else { panic!("there must be a stone to price") };
        let nothing = {
            let mut result = w.engine.price(&stone, None, &settings).unwrap();
            result.listings.clear();
            result
        };
        let limited = TradeError::Limited(Instant::now() + Duration::from_secs(60));
        let conditions = Conditions::new(&stone, None, &settings);
        w.finish(id, version, conditions, "Standard", Rates::default(), (Some(nothing), Some(limited)));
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
    fn removed_stones_can_be_brought_back() {
        let mut s = State::default();
        for name in ["A", "B", "C"] {
            s.add(&text(name));
        }
        s.selected = Some(2);
        s.remove(2);
        assert_eq!((names(&s), s.selected), (vec!["C", "A"], Some(1)));
        s.undo();
        assert_eq!(names(&s), ["C", "B", "A"]);
        s.remove(1);
        assert_eq!((names(&s), s.selected), (vec!["C", "B"], Some(2))); // there is no next one
        s.undo();

        s.clear();
        assert!(s.entries.is_empty() && s.selected.is_none());
        s.add(&text("B"));
        s.undo();
        assert_eq!(names(&s), ["B", "C", "A"]); // the B added again is the newest

        s.clear();
        s.add(&text("D"));
        s.undo();
        assert_eq!(names(&s), ["D", "B", "C", "A"]);

        s.clear();
        s.dismiss_notice();
        s.undo();
        assert!(s.entries.is_empty());
    }

    #[test]
    fn league_is_detected_but_a_valid_choice_is_kept() {
        let list = || ["HC Runes", "Standard", "Hardcore", "Runes"].map(String::from).to_vec();
        for (saved, chosen, notice) in
            [("", "Runes", false), ("Old League", "Runes", true), ("Standard", "Standard", false), ("Us (PL123)", "Us (PL123)", false)]
        {
            let mut s = State { settings: Settings { league: saved.into(), ..Settings::default() }, ..State::default() };
            assert_eq!(choose_league(&mut s, list()), saved != chosen);
            assert_eq!((s.settings.league.as_str(), s.notice.is_some()), (chosen, notice));
        }
    }

    #[test]
    fn saved_league_is_used_while_the_list_does_not_load() {
        let mut w = worker(vec![], &["A"]);
        w.leagues_at = Some(Instant::now());
        w.engine.market.leagues = [Err(TradeError::Temporary("no connection".into()))].into();
        assert!(w.drain().is_some_and(|at| at > Instant::now() + Duration::from_secs(20)));
        assert_eq!(w.statuses(), [Status::Done]);
        assert!(w.shared.lock().trade_problem.is_none());
    }
}
