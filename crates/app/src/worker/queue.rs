//! The queue of items: which one comes next, what each of them waits for, and what is being asked already.

use crate::entry::{Entry, Status};
use crate::{LockedState, State};
use net::retry::pause;
use net::Kind;
use pricing::{Answer, Engine, Plan, Question, Unfinished, MOST_STEPS};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};
use trade::{Call, Market, Rates, TradeError};

/// Pauses after failed requests, in seconds: every next failure in a row waits longer.
pub(super) const RETRY_PAUSES: [u64; 5] = [2, 5, 15, 30, 60];
/// An item that cannot be priced after this many tries is not tried again by itself.
pub(super) const MAX_ATTEMPTS: usize = 5;
/// However many addresses there are, trade does not get more requests than this at the same time.
pub(super) const MOST_AT_ONCE: usize = 8;

/// Once a limit for this many seconds is used up, there may be no room in it for minutes.
const LONG: u32 = 300;

/// No address is asked again whether it is free sooner than this.
const MOMENT: Duration = Duration::from_millis(10);

/// What an item in the queue waits for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Waits {
    /// It can go on right now.
    #[default]
    Nothing,
    /// The answer to the question with this number.
    Answer(u64),
    /// The rates of the currencies, while they are being loaded for the first time.
    Rates,
    /// An address that may send such a request.
    Address(Kind),
    /// A search that the items of the list can do without. Only what is for sale waits for one.
    Spare,
    /// Room in the long limits for every search the next item may need. Only what can wait has to leave it free.
    Room,
    /// Any of the other items to get an answer: it may be enough for this one too, or make room for its question.
    Others,
}

/// A question that is on its way.
struct Asked {
    number: u64,
    question: Question,
    league: String,
    at: Instant,
}

#[derive(Default)]
pub(super) struct Queue {
    engine: Engine,
    asked: Vec<Asked>,
    last_number: u64,
    /// Until when no address may send a request: a search, and a fetch.
    full_until: [Option<Instant>; 2],
    /// Until when the long limits have no room for what can wait.
    room_at: Option<Instant>,
    /// The last answer was a good one. Until there is one, a single request at a time is enough to tell
    /// whether trade works.
    works: bool,
    /// Temporary failures in a row, and until when to stay silent because of them.
    failures: usize,
    pub(super) silent_until: Option<Instant>,
    /// How often the player had asked for something by then.
    asks: u64,
    /// Refused requests in a row. Whoever keeps sending them is let in even later.
    refusals: usize,
    failed_at: Option<Instant>,
}

impl Queue {
    /// The item to look at now.
    pub(super) fn next(&self, state: &State, now: Instant, spare: bool) -> Option<u64> {
        let is_ready = |waits: Waits| match waits {
            Waits::Nothing => true,
            Waits::Answer(_) | Waits::Rates => false,
            Waits::Address(kind) => self.address_at(state, kind).is_none_or(|at| at <= now),
            Waits::Spare => spare,
            Waits::Room => self.room_at.is_none_or(|at| at <= now),
            // The one it has waited for may have been removed, or has to wait itself.
            Waits::Others => self.asked.is_empty(),
        };
        in_order(state).filter(|e| is_ready(e.waits)).min_by_key(|e| e.waits == Waits::Others).map(|e| e.id)
    }

    /// When a request of this kind can be sent, if it is not now.
    fn address_at(&self, state: &State, kind: Kind) -> Option<Instant> {
        // Whoever presses the key during a long pause, or clicks to search for something, may know that the connection is
        // back, so it is tried once more after the shortest one.
        let soon = self.failed_at.filter(|_| state.asks != self.asks).map(|at| at + pause(&RETRY_PAUSES, 0));
        let silent_until = if soon.is_some() { self.silent_until.min(soon) } else { self.silent_until };
        self.full_until[kind as usize].max(silent_until)
    }

    /// When the first of the items that wait for an address or for room can go on.
    pub(super) fn free_at(&self, state: &State) -> Option<Instant> {
        let queued = state.everything().filter(|e| e.is_queued());
        let at = queued.filter_map(|e| match e.waits {
            Waits::Address(kind) => self.address_at(state, kind),
            Waits::Room => self.room_at,
            _ => None,
        });
        at.min()
    }

    /// Other addresses may be free now.
    pub(super) fn look_for_addresses(&mut self) {
        (self.full_until, self.room_at) = ([None; 2], None);
    }

    pub(super) fn forget_failures(&mut self) {
        (self.failures, self.silent_until) = (0, None);
    }

    /// There is nothing to do until `limited_until`.
    pub(super) fn rest(&mut self, state: &mut LockedState, limited_until: Option<Instant>) {
        // As long as something is on its way, the limit is not what everybody waits for.
        let shown = limited_until.filter(|_| self.asked.is_empty());
        if state.waiting_until != shown {
            state.waiting_until = shown;
        }
        if limited_until.is_none() && self.asked.is_empty() && self.failures > 0 {
            // Nothing is being tried any more, and the next item does not have to wait for its first try.
            self.forget_failures();
            if state.trade_problem.is_some() {
                state.trade_problem = None;
            }
        }
    }

    /// Forgets everything, and none of the items is tried again by itself: one of them may be to blame. The
    /// numbers of the questions go on, so an answer that is still on its way belongs to nobody.
    pub(super) fn start_over(&mut self, state: &mut State) {
        *self = Self { last_number: self.last_number, ..Self::default() };
        state.trade_problem = None;
        give_up(state, |_| true);
    }

    /// Works out the price of an item from what is known, or writes down what it has to wait for. If there is
    /// something to ask right now, the request is returned with the number of the question.
    pub(super) fn price(
        &mut self,
        state: &mut State,
        market: &mut impl Market,
        id: u64,
        rates: Option<&Rates>,
    ) -> Option<(u64, Call<Answer>)> {
        let step = catch_unwind(AssertUnwindSafe(|| self.go_on(state, market, id, rates)));
        step.unwrap_or_else(|_| {
            // Whatever is wrong with this item, the others are not to blame.
            give_up(state, |entry| entry.id == id);
            wake(state, Waits::Others);
            None
        })
    }

    fn go_on(&mut self, state: &mut State, market: &mut impl Market, id: u64, rates: Option<&Rates>) -> Option<(u64, Call<Answer>)> {
        let entry = state.find(id)?; // the player may have just removed it
        let (question, so_far) = match self.engine.price(&entry.item, entry.custom.as_deref(), &state.settings, rates) {
            Err(Unfinished { question, so_far }) => (question, so_far),
            Ok(result) => {
                let (entry, settings, _) = state.entry(id)?;
                entry.finish(result, settings);
                wake(state, Waits::Others);
                return None;
            }
        };
        let mut request = None;
        let waits = match question.map(|question| self.ask(state, market, id, question)) {
            None => Waits::Rates,
            Some(Err(waits)) => waits,
            Some(Ok(call)) => {
                request = Some((self.last_number, call));
                Waits::Answer(self.last_number)
            }
        };
        let (entry, settings, rates) = state.entry(id)?;
        entry.waits = waits;
        entry.so_far = so_far.map(|result| Box::new((*result, entry.conditions_now(settings))));
        match waits {
            Waits::Address(_) | Waits::Room => entry.stop(Status::Pending, settings, &rates),
            Waits::Others | Waits::Spare => {} // it goes on later, or it has not been started
            _ => entry.set_status(Status::Working),
        }
        request
    }

    /// Asks the question, unless there is something to wait for first.
    fn ask(&mut self, state: &State, market: &mut impl Market, id: u64, question: Question) -> Result<Call<Answer>, Waits> {
        if let Some(asked) = self.asked.iter().find(|a| self.engine.may_answer(&a.question, &question)) {
            return Err(Waits::Answer(asked.number));
        }
        let (kind, now) = (question.kind(), Instant::now());
        if self.address_at(state, kind).is_some_and(|at| at > now) {
            return Err(Waits::Address(kind));
        }
        let most = if self.works { MOST_AT_ONCE } else { 1 };
        let is_first = in_order(state).next().is_some_and(|e| e.id == id);
        if self.asked.len() >= most || !is_first && self.is_spared(state, market, id, &question) {
            return Err(Waits::Others);
        }
        if kind == Kind::Search && state.is_for_sale(id) && self.spare_at(market).is_some() {
            return Err(Waits::Spare);
        }
        if kind == Kind::Search && state.find(id).is_some_and(|entry| entry.can_wait) {
            self.room_at = market.room_at(LONG, MOST_STEPS);
            if self.room_at.is_some() {
                return Err(Waits::Room);
            }
        }
        let call = question.ask(market).map_err(|until| {
            self.full_until[kind as usize] = Some(until.max(now + MOMENT));
            Waits::Address(kind)
        })?;
        self.last_number += 1;
        self.asked.push(Asked { number: self.last_number, question, league: state.settings.league.clone(), at: now });
        Ok(call)
    }

    /// From when on there is a search left for what is for sale; `None`: right now. The next item the player copies
    /// needs a few of them at once, but in the shortest limit two are enough, because there are more in a few seconds.
    /// How many there are is known only after an answer, so the first one is sent anyway.
    pub(super) fn spare_at(&self, market: &impl Market) -> Option<Instant> {
        let room_at = || market.room_at(0, 3).max(market.room_at(60, MOST_STEPS));
        self.works.then(room_at).flatten()
    }

    /// Something waits for such a search.
    pub(super) fn waits_for_spare(&self, state: &State) -> bool {
        state.everything().any(|e| e.is_queued() && e.waits == Waits::Spare)
    }

    /// Whether this search has to wait although it could be sent. The number of searches is what a whole tab
    /// of items waits for, and another item may come to one that answers this question too: it takes a moment
    /// to find out. But with enough addresses to search for everything at once, nobody has to wait.
    ///
    /// The first item may need several searches, one after another, so the last free ones are kept for it.
    /// Without them it would have to wait for the limit, sometimes for minutes.
    fn is_spared(&self, state: &State, market: &impl Market, id: u64, question: &Question) -> bool {
        let queued = || state.everything().filter(|e| needs_search(e));
        let goes_on = |e: &&Entry| matches!(e.waits, Waits::Answer(_)) || e.status == Status::Working && e.waits == Waits::Nothing;
        let may_answer = |e: &Entry| Plan::new(&e.item, e.custom.as_deref(), &state.settings).may_answer(question);
        let free = market.free_searches();
        question.kind() == Kind::Search
            && (free < MOST_STEPS && !self.asked.is_empty()
                || free < queued().count() * MOST_STEPS && queued().filter(|e| e.id != id).filter(goes_on).any(may_answer))
    }

    /// The answer to a question has come, or it will not come any more.
    pub(super) fn hear(&mut self, state: &mut State, number: u64, answer: Result<Answer, TradeError>, now: Instant) {
        let Some(place) = self.asked.iter().position(|a| a.number == number) else { return };
        let asked = self.asked.remove(place);
        // Every answer tells how much of the limit is used up.
        (self.full_until[asked.question.kind() as usize], self.room_at) = (None, None);
        match answer {
            Ok(answer) => {
                (self.works, self.refusals) = (true, 0);
                // An answer that was on its way during a failure does not end the pause after it.
                if self.is_after_the_failure(&asked) {
                    self.forget_failures();
                    state.trade_problem = None;
                }
                self.engine.learn(asked.question, answer);
            }
            Err(error) if self.engine.is_harmless(&asked.question, &error) => {}
            Err(error) => self.fail(state, &asked, error, now),
        }
        wake(state, Waits::Answer(number));
        wake(state, Waits::Others);
    }

    /// Several requests that are on their way together may fail together, and that is one failure.
    fn is_after_the_failure(&self, asked: &Asked) -> bool {
        self.failed_at.is_none_or(|at| asked.at >= at)
    }

    /// Decides what happens to the items that wait for the answer, and to the queue.
    fn fail(&mut self, state: &mut State, asked: &Asked, error: TradeError, now: Instant) {
        let is_new = self.is_after_the_failure(asked);
        let mut problem = None;
        let mut failed = None;
        match error {
            TradeError::Limited(until) => self.full_until[asked.question.kind() as usize] = Some(until),
            TradeError::Temporary(text) => {
                // If the others have worked since then, it is a failure of its own all the same.
                if is_new || self.failures == 0 {
                    (self.silent_until, self.asks) = (Some(now + pause(&RETRY_PAUSES, self.failures)), state.asks);
                    self.failures += 1;
                }
                problem = Some(text);
            }
            TradeError::Rejected(text) => {
                // What was wrong with a search in another league says nothing about this one.
                self.refusals += (is_new && state.settings.league == asked.league) as usize;
                failed = Some(text); // trade does answer, and the row tells about the rest
            }
            TradeError::Refused(text) => {
                self.refusals += is_new as usize;
                (problem, failed) = (Some(text.clone()), Some(text));
            }
        }
        if problem.is_some() || failed.is_some() {
            (self.works, self.failed_at) = (false, Some(now));
            self.failures = if failed.is_some() { 0 } else { self.failures };
            state.trade_problem = problem.clone();
        }
        let stops = self.refusals >= 2;
        let rates = state.rates.unwrap_or_default();
        let (entries, settings) = state.everything_mut();
        for entry in entries.filter(|e| needs_search(e)) {
            if entry.waits == Waits::Answer(asked.number) {
                entry.attempts += problem.is_some() as usize;
                let reason = failed.as_ref().or(problem.as_ref().filter(|_| entry.attempts >= MAX_ATTEMPTS));
                entry.stop(reason.map_or(Status::Pending, |text| Status::Failed(text.clone())), settings, &rates);
            } else if stops && !matches!(entry.waits, Waits::Answer(_)) {
                entry.stop(Status::Failed(failed.clone().unwrap_or_default()), settings, &rates);
            }
        }
        if stops {
            self.refusals = 0;
        }
    }
}

/// It waits for its price, and for one that has to be searched for: see `goods` for the others.
fn needs_search(entry: &Entry) -> bool {
    entry.is_queued() && entry.item.good().is_none()
}

/// Everything that has to be searched for, the first one first: what the player waits for, then what is only priced again with
/// many others, and what is for sale after the whole list. The newest item comes before the others of its kind, because it is
/// the one the player is looking at.
fn in_order(state: &State) -> impl Iterator<Item = &Entry> {
    let list = |can_wait: bool| state.entries.iter().filter(move |e| e.can_wait == can_wait);
    list(false).chain(list(true)).chain(state.shop.wares.iter().map(|ware| &ware.entry)).filter(|e| needs_search(e))
}

/// There is a mistake in this program.
fn give_up(state: &mut State, is_affected: impl Fn(&Entry) -> bool) {
    let rates = state.rates.unwrap_or_default();
    let (entries, settings) = state.everything_mut();
    for entry in entries.filter(|entry| entry.is_queued() && is_affected(entry)) {
        entry.stop(Status::Failed("internal error".into()), settings, &rates);
    }
}

/// Whoever waits for this can go on.
fn wake(state: &mut State, waits: Waits) {
    state.everything_mut().0.filter(|e| e.waits == waits).for_each(|e| e.waits = Waits::Nothing);
}
