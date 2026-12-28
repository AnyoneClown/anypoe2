//! The thread that decides what to ask the market, and when: the prices of the items, and everything else
//! that comes from the network.
//!
//! It never waits for an answer. Every request runs in a thread of its own and brings back [`News`], and
//! this thread sleeps until there are any. So many items are priced at the same time, but every decision is
//! made here, one after another.

mod goods;
mod past;
mod queue;
mod rates;
mod shop;
#[cfg(test)]
mod tests;

pub(super) use goods::valid_until;
pub(super) use queue::Waits;

use super::leagues::{choose_league, is_over};
use super::shop::Check;
use super::{LockedState, Shared, State};
use goods::KnownGoods;
use net::retry::{pause, Retry};
use net::{Connection, Health};
use past::KnownPast;
use pricing::Answer;
use queue::Queue;
use rates::KnownRates;
use settings::Settings;
use shop::{Page, Request, ShopCheck};
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use trade::{unix_now, Call, Goods, LoadIcons, Market, Rates, TradeClient, TradeError};

/// Pauses after every failed attempt to load the pictures of the currencies and tablets, in seconds.
const ICON_PAUSES: [u64; 3] = [20, 120, 600];
const LEAGUE_PAUSES: [u64; 4] = [30, 60, 300, 900];
/// The same if the player adds an item meanwhile, and there is no league to price it in.
const LEAGUE_PAUSE: Duration = Duration::from_secs(5);
/// How often to look for a new league, or for one that is over, once the list is known.
const LEAGUES_EVERY: Duration = Duration::from_secs(3600);

/// Works for as long as the program is open, even if there is a mistake in it.
pub fn run_worker(shared: Arc<Shared>) {
    let mut worker = Worker::new(shared, TradeClient::default());
    while catch_unwind(AssertUnwindSafe(|| worker.work())).is_err() {
        worker.start_over();
        sleep(Duration::from_secs(1)); // the same may happen again at once
    }
}

/// What a thread that was sent for something brings back.
pub(super) enum News {
    /// The answer to the question with this number.
    Answer {
        number: u64,
        answer: Result<Answer, TradeError>,
    },
    Rates {
        league: String,
        answer: Box<Result<Rates, TradeError>>,
    },
    /// What was exchanged in the game during this hour.
    Goods {
        hour: i64,
        answer: Result<Goods, TradeError>,
    },
    /// The same for an hour of the last days, with the rates of that time.
    Past {
        league: String,
        hour: i64,
        answer: Box<Result<(Rates, Goods), TradeError>>,
    },
    /// The answer to a question about the shop.
    Shop {
        number: u64,
        answer: Result<Page, TradeError>,
    },
    Leagues(Result<Vec<String>, TradeError>),
    /// Whether there are pictures of all currencies and tablets now.
    Pictures(bool),
    /// An address has been checked, or a list of proxies has been read.
    Network,
}

enum Task {
    /// The item with this number.
    Price(u64),
    Rates(String),
    /// An hour of the exchange.
    Goods(String, i64),
    /// One of the last days, for the history of the prices.
    Past(String, i64),
    /// The history is complete, and the next start of the program should have it.
    SaveHistory,
    Shop(u64, Request),
    Leagues,
    /// Another league was chosen, and the next start of the program should know it.
    SaveSettings,
    /// Use other addresses, or check all of them again.
    Connect(Connection),
    CheckProxies,
    Icons(LoadIcons),
}

/// Something that takes a while.
type Job = Box<dyn FnOnce() + Send>;

struct Worker<M> {
    shared: Arc<Shared>,
    market: M,
    queue: Queue,
    rates: KnownRates,
    goods: KnownGoods,
    past: KnownPast,
    shop: ShopCheck,
    /// Which state everybody who shows it has been told about.
    shown: u64,
    /// The addresses in use, and whether any of them has worked the last time.
    connection: Connection,
    connected: bool,
    /// The same about the proxies alone. The own connection may count as working although trade
    /// refuses it, and then it takes a proxy to go on.
    proxies_work: bool,
    /// The pictures of the currencies and tablets. While they are being loaded, nothing is due.
    icons: Retry,
    icons_failed: Option<Instant>,
    loads_icons: bool,
    /// The goods whose pictures were asked for. Not all of them have one.
    pictured: BTreeSet<&'static str>,
    /// The list of leagues. The same is true for it.
    leagues: Retry,
    leagues_asked: bool,
    /// It has come once, so nobody waits for the next one.
    leagues_known: bool,
    /// When it did not load the last time, and how often the player had asked for something by then. Nothing if trade has
    /// refused it: then the player cannot make it sooner.
    leagues_failed: Option<(Instant, u64)>,
    /// The last one was without the league that is compared in.
    league_missed: bool,
    settings_changed: bool,
    /// Runs something in a thread of its own; replaced in tests.
    run: Box<dyn Fn(Job)>,
}

impl<M: Market> Worker<M> {
    fn new(shared: Arc<Shared>, market: M) -> Self {
        Self {
            shared,
            market,
            queue: Queue::default(),
            rates: KnownRates::default(),
            goods: KnownGoods::default(),
            past: KnownPast::default(),
            shop: ShopCheck::default(),
            shown: 0,
            connection: Settings::default().connection(),
            connected: true,
            proxies_work: false,
            icons: Retry::new(&ICON_PAUSES),
            icons_failed: None,
            loads_icons: false,
            pictured: BTreeSet::new(),
            leagues: Retry::new(&LEAGUE_PAUSES),
            leagues_asked: false,
            leagues_known: false,
            leagues_failed: None,
            league_missed: false,
            settings_changed: false,
            run: Box::new(|job| drop(spawn(job))),
        }
    }

    fn work(&mut self) {
        loop {
            let task = self.wait_for_task();
            self.perform(task);
        }
    }

    /// Nobody knows what is still right after a mistake, so everything is forgotten. Only the market stays: it
    /// knows how much of the limits is used up.
    fn start_over(&mut self) {
        (self.rates, self.leagues) = (KnownRates::default(), Retry::new(&LEAGUE_PAUSES));
        (self.leagues_asked, self.leagues_known, self.league_missed) = (false, false, false);
        self.leagues_failed = None;
        (self.icons, self.goods) = (Retry::new(&ICON_PAUSES), KnownGoods::default());
        (self.icons_failed, self.loads_icons, self.pictured) = (None, false, BTreeSet::new());
        (self.past, self.shop) = (KnownPast::default(), ShopCheck::default());
        let mut state = self.shared.lock();
        self.queue.start_over(&mut state);
        if state.shop.check == Check::Running {
            state.shop.check = Check::Failed("internal error".into());
        }
        drop(state);
        self.shared.show();
    }

    /// Sends a request and lets its answer come back as news.
    fn send<T: 'static>(&self, call: Call<T>, news: impl FnOnce(Result<T, TradeError>) -> News + Send + 'static) {
        let shared = self.shared.clone();
        (self.run)(Box::new(move || {
            // Whoever waits for the answer must get one, whatever happens here.
            let answer = catch_unwind(AssertUnwindSafe(call));
            shared.tell(news(answer.unwrap_or_else(|_| Err(TradeError::Rejected("internal error".into())))));
        }));
    }

    fn wait_for_task(&mut self) -> Task {
        let shared = self.shared.clone();
        let mut state = shared.lock();
        loop {
            // Whatever changes the queue holds this same lock, so no change can slip in between.
            let wait_until = match self.next_task(&mut state, Instant::now()) {
                Ok(task) => return task,
                Err(until) => until,
            };
            state = shared.wait(state, wait_until);
        }
    }

    /// The next thing to do, or until when there is nothing (`None`: until something changes). Most tasks
    /// only send a thread for something, so none of them holds up the next one.
    ///
    /// Everything that is written to the state counts as a change of it, so without a reason nothing is.
    fn next_task(&mut self, state: &mut LockedState, now: Instant) -> Result<Task, Option<Instant>> {
        if !state.news.is_empty() {
            for news in std::mem::take(&mut state.news) {
                self.hear(state, news, now);
            }
        }
        if std::mem::take(&mut self.settings_changed) {
            return Ok(Task::SaveSettings);
        }
        if std::mem::take(&mut self.past.is_new) {
            return Ok(Task::SaveHistory);
        }
        let connection = state.settings.connection();
        if connection != self.connection || state.check_proxies {
            state.check_proxies = false;
            return Ok(Task::Connect(connection));
        }
        let next_check = self.market.next_check();
        if next_check.is_some_and(|at| at <= now) {
            return Ok(Task::CheckProxies);
        }
        // Without a connection they have to wait for one, and it will be announced.
        if let Some(load) = self.pictures(state, now) {
            return Ok(Task::Icons(load));
        }
        let is_asked = |asks: u64| state.settings.league.is_empty() && state.asks != asks;
        if let Some((failed_at, _)) = self.leagues_failed.filter(|(_, asks)| is_asked(*asks)) {
            self.leagues.at = self.leagues.at.map(|at| at.min(failed_at + LEAGUE_PAUSE));
        }
        if self.leagues.is_due(now) {
            return Ok(Task::Leagues);
        }
        let next_icons = self.icons.at.filter(|at| *at > now);
        let mut wait_until = self.leagues.at.into_iter().chain(next_check).chain(next_icons).min();
        let mut limited_until = None;
        // The saved league may be over, so the list comes first, unless it does not load.
        if !state.settings.league.is_empty() && (self.leagues_known || !self.leagues_asked || self.leagues.has_failed()) {
            if self.rates.are_due(state, now) {
                return Ok(Task::Rates(state.settings.league.clone()));
            }
            // Another league was chosen and this one again, before anybody has looked.
            if let Some(rates) = self.rates.known(&state.settings.league).filter(|_| state.rates.is_none()) {
                state.set_rates(rates);
            }
            if self.rates.known(&state.settings.league).is_some() {
                if let Some(hour) = self.goods.next(state, now, unix_now()) {
                    return Ok(Task::Goods(state.settings.league.clone(), hour));
                }
            }
            if let Some(hour) = self.past.next(state, now, unix_now()) {
                return Ok(Task::Past(state.settings.league.clone(), hour));
            }
            // Only what is for sale needs it.
            let is_wanted = state.shop.check == Check::Wanted || self.shop.wants_search() || self.queue.waits_for_spare(state);
            let spare_at = if is_wanted { self.queue.spare_at(&self.market) } else { None };
            if let Some(id) = self.queue.next(state, now, spare_at.is_none()) {
                return Ok(Task::Price(id));
            }
            if let Some((number, request)) = self.shop.next(state, now, spare_at.is_none()) {
                return Ok(Task::Shop(number, request));
            }
            limited_until = self.queue.free_at(state);
            wait_until = wait_until
                .into_iter()
                .chain(limited_until)
                .chain(self.rates.next_try())
                .chain(self.goods.retry_at.filter(|at| *at > now))
                .chain(self.past.retry_at.filter(|at| *at > now))
                .chain(self.shop.retry_at.filter(|at| *at > now))
                .chain(spare_at)
                .min();
        }
        self.queue.rest(state, limited_until);
        // Many small steps may have led here, and nobody has to look at each of them.
        if std::mem::replace(&mut self.shown, state.revision()) != state.revision() {
            self.shared.show();
        }
        Err(wait_until)
    }

    /// The pictures that are due: the usual ones, and those of the stacks and the rare items in the list.
    fn pictures(&mut self, state: &State, now: Instant) -> Option<LoadIcons> {
        if self.loads_icons {
            return None;
        }
        let names = state.entries.iter().filter_map(|entry| entry.item.picture());
        let missing: BTreeSet<_> = names.filter(|name| pictures::picture(name).is_none()).collect();
        if !missing.is_subset(&self.pictured) {
            // A new one does not wait as long as those that have failed again and again. But when nothing loads, not every item
            // the player adds makes a try of its own.
            let soon = self.icons_failed.map_or(now, |at| at + pause(&ICON_PAUSES, 0));
            self.icons.at = Some(self.icons.at.map_or(soon, |at| at.min(soon)));
        }
        if !self.icons.is_due(now) {
            return None;
        }
        let load = self.market.icons(missing.iter().copied().collect())?;
        self.pictured.extend(missing);
        self.loads_icons = true;
        Some(load)
    }

    fn hear(&mut self, state: &mut State, news: News, now: Instant) {
        match news {
            News::Answer { number, answer } => {
                self.queue.hear(state, number, answer, now);
                state.network = self.market.network();
            }
            News::Rates { league, answer } => self.rates.hear(state, &league, *answer, now),
            News::Goods { hour, answer } => self.goods.hear(state, hour, answer, now, unix_now()),
            News::Past { league, hour, answer } => self.past.hear(state, &league, hour, *answer, now, unix_now()),
            News::Shop { number, answer } => {
                if let Some(found) = self.shop.hear(state, number, answer, now, unix_now()) {
                    state.learn_shop(found);
                }
                state.network = self.market.network();
            }
            News::Leagues(answer) => self.hear_leagues(state, answer, now),
            News::Pictures(complete) => {
                self.loads_icons = false;
                if complete {
                    // What has failed before does not count any more.
                    (self.icons, self.icons_failed) = (Retry::new(&ICON_PAUSES), None);
                    self.icons.at = None;
                } else {
                    self.icons.fails(now);
                    self.icons_failed = Some(now);
                }
            }
            News::Network => {
                state.network = self.market.network();
                // Whatever the queue is waiting for, another address may be free. The pause after a failure is
                // kept all the same.
                self.queue.look_for_addresses();
                let working = || state.network.routes.iter().filter(|r| r.health == Health::Works);
                let (connected, proxies_work) = (working().next().is_some(), working().any(|r| !r.source.is_empty()));
                if connected && !self.connected || proxies_work && !self.proxies_work {
                    self.skip_pauses(now);
                }
                (self.connected, self.proxies_work) = (connected, proxies_work);
            }
        }
    }

    /// There is a new connection, so what has failed before may work now.
    fn skip_pauses(&mut self, now: Instant) {
        if !self.leagues_known || self.leagues.has_failed() {
            self.leagues.start_over(now);
        }
        self.rates.skip_pause(now);
        self.goods.skip_pause();
        self.past.skip_pause();
    }

    fn hear_leagues(&mut self, state: &mut State, answer: Result<Vec<String>, TradeError>, now: Instant) {
        (self.leagues_asked, self.leagues_failed) = (false, None);
        let refused = matches!(answer, Err(TradeError::Refused(_)));
        let problem = match answer {
            Ok(leagues) if !leagues.is_empty() => {
                self.leagues = Retry::new(&LEAGUE_PAUSES);
                // Another league empties the shop and has everything priced again. One odd answer is no reason for that.
                self.league_missed = self.leagues_known && !self.league_missed && is_over(state, &leagues);
                if self.league_missed {
                    self.leagues.at = Some(now + Duration::from_secs(LEAGUE_PAUSES[0]));
                    return;
                }
                self.settings_changed |= choose_league(state, leagues);
                self.leagues_known = true;
                self.leagues.at = Some(now + LEAGUES_EVERY);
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
        failed(&mut self.leagues, now);
        self.leagues_failed = (!refused).then_some((now, state.asks));
        if state.settings.league.is_empty() {
            state.trade_problem = Some(format!("Could not load the leagues: {problem}"));
        }
    }

    fn perform(&mut self, task: Task) {
        match task {
            Task::Price(id) => {
                let request = {
                    let mut state = self.shared.lock();
                    // While they are being loaded for the first time, those of an earlier run of the program will do.
                    let rates = self.rates.known(&state.settings.league).or(state.rates.filter(Rates::is_complete));
                    self.queue.price(&mut state, &mut self.market, id, rates.as_ref())
                };
                if let Some((number, call)) = request {
                    self.send(call, move |answer| News::Answer { number, answer });
                }
            }
            Task::Rates(league) => {
                let call = self.market.rates(&league);
                self.send(call, move |answer| News::Rates { league, answer: Box::new(answer) });
            }
            Task::Goods(league, hour) => {
                let call = self.market.goods(&league, hour);
                self.send(call, move |answer| News::Goods { hour, answer });
            }
            Task::Past(league, hour) => {
                if let Some(call) = self.market.past(&league, hour) {
                    self.send(call, move |answer| News::Past { league, hour, answer: Box::new(answer) });
                }
            }
            Task::SaveHistory => {
                let shared = self.shared.clone();
                (self.run)(Box::new(move || drop(shared.save_history()))); // it can be loaded again
            }
            Task::Shop(number, request) => match request.ask(&mut self.market) {
                Ok(call) => self.send(call, move |answer| News::Shop { number, answer }),
                Err(until) => self.shop.put_off(until),
            },
            Task::Leagues => {
                (self.leagues.at, self.leagues_asked) = (None, true);
                let call = self.market.leagues();
                self.send(call, News::Leagues);
            }
            Task::SaveSettings => {
                let shared = self.shared.clone();
                (self.run)(Box::new(move || drop(shared.save_settings()))); // not worth a message: it will be detected again
            }
            Task::Connect(connection) => {
                if self.connection == connection {
                    self.market.check_all();
                } else {
                    self.market.connect(&connection);
                    self.connection = connection;
                }
                // Whatever the queue is waiting for, a new address does not have to.
                self.queue.forget_failures();
                self.skip_pauses(Instant::now());
                self.shared.lock().trade_problem = None;
                self.shared.tell(News::Network);
            }
            Task::Icons(load) => {
                self.icons.at = None;
                let shared = self.shared.clone();
                (self.run)(Box::new(move || {
                    // The panel waits for them, so it must hear of the end in any case.
                    let complete = catch_unwind(AssertUnwindSafe(|| {
                        let (icons, complete) = load(&pictures::recall);
                        pictures::keep(icons);
                        complete
                    }));
                    pictures::stop_waiting();
                    shared.tell(News::Pictures(complete.unwrap_or(false)));
                }));
            }
            Task::CheckProxies => {
                for check in self.market.checks() {
                    let shared = self.shared.clone();
                    (self.run)(Box::new(move || {
                        check();
                        shared.tell(News::Network);
                    }));
                }
                self.shared.tell(News::Network);
            }
        }
    }
}
