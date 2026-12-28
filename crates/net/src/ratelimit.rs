//! Keeps within the trade limits announced in the `X-Rate-Limit-*` headers.
//!
//! The limit is counted per IP address, so this program, Exiled Exchange 2 and the browser share
//! it. That is why a part of every limit is always left free, and why requests made by others are
//! tracked too: when the server has counted more than we sent, the extra ones are assumed to have
//! been made just now (the worst case).
//!
//! Several requests may be on their way at once. The server counts each of them at some moment before
//! it answers, and nobody knows at which one, so the worst one is assumed everywhere. No limit is
//! exceeded then, however long the answers take and in whatever order they come, as long as the
//! others leave us our reserve. `ratelimit/simulation.rs` plays this through.
//!
//! The server does not tell everything: it may complain although all its numbers were kept. How many requests that
//! were is remembered, and for some hours fewer are sent.
//!
//! Time is in seconds from an arbitrary start, so the logic can be tested without waiting.

use std::time::Instant;

/// Added to every period: the clocks and the network delay are never exact.
const PADDING: f64 = 1.0;

/// How long the numbers of the server are relied on. After that, another program may have used the
/// address in the meantime.
const FRESH: f64 = 10.0;

/// A limit for so long is too large to be used up by others while the server tells nothing.
const LONG: f64 = 3600.0;

/// How long only one request at a time is sent after the server has complained. More than one address in the
/// settings may lead to the same one, or something here is not as it seems.
const CAREFUL: f64 = 3600.0;

/// How long a limit the server has not told is kept as it was found out, and how long it takes after that until it is
/// forgotten little by little.
const LEARNED: f64 = 2.0 * 3600.0;
const FORGOTTEN: f64 = 4.0 * 3600.0;

/// A limit the server has not told, found out by its complaint.
struct Learned {
    /// The rule it belongs to.
    period: f64,
    most: usize,
    since: f64,
}

impl Learned {
    /// How many requests are allowed now where the server tells of `allowed`. This never becomes less by itself.
    fn allowed(&self, allowed: usize, now: f64) -> usize {
        let forgotten = ((now - self.since - LEARNED) / FORGOTTEN).clamp(0.0, 1.0);
        allowed.min(self.most + (allowed.saturating_sub(self.most) as f64 * forgotten) as usize)
    }
}

struct Rule {
    max: u32,
    period: f64,
    /// The highest number the server has told since the last moment when nothing was on its way. The
    /// answers may come in another order than the server has counted the requests.
    told: usize,
    /// When other programs made their requests, oldest first.
    foreign: Vec<f64>,
}

impl Rule {
    /// A fifth of the limit is left to other programs, but no more than 20 requests: the six-hour
    /// limit is so large that a fifth of it would only make the user wait for nothing.
    fn reserve(&self) -> usize {
        (self.max / 5).clamp(1, 20) as usize
    }

    fn allowed(&self) -> usize {
        (self.max as usize).saturating_sub(self.reserve()).max(1)
    }

    fn window(&self) -> f64 {
        self.period + PADDING
    }

    /// The first moment from `start` on when fewer than `limit` of these requests count.
    fn free_at(&self, start: f64, limit: usize, requests: impl Iterator<Item = f64>) -> f64 {
        let mut counted: Vec<f64> = requests.filter(|t| *t > start - self.window()).collect();
        if counted.len() < limit {
            return start;
        }
        counted.sort_by(f64::total_cmp);
        // Once this one expires, one place is free.
        counted[counted.len() - limit] + self.window()
    }
}

/// How much of one limit is used up.
#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub max: u32,
    /// How many of them are sent before the address has to wait. The rest is kept free.
    pub allowed: u32,
    pub period: u32,
    /// When each of the counted requests is forgotten. They are not counted here, so that the number
    /// stays right while nothing is sent.
    pub ends: Vec<Instant>,
}

impl Usage {
    pub fn used(&self, now: Instant) -> usize {
        self.ends.iter().filter(|end| **end > now).count()
    }

    /// From 0 to 1, where nothing more is sent.
    pub fn part(&self, now: Instant) -> f32 {
        (self.used(now) as f32 / self.allowed.max(1) as f32).min(1.0)
    }
}

/// Tells one request on its way from the others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ticket(u64);

/// One of our requests.
struct Own {
    ticket: Ticket,
    sent: f64,
    /// The server has counted it by then, if at all. Infinity as long as it is on its way, because
    /// until it is answered, that may happen at any moment.
    counted: f64,
    /// Its answer has told how much is used, so it is a part of that number.
    told: bool,
}

/// When one more request is safe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    Now,
    At(f64),
    /// Only when something that is on its way has come to an end.
    AfterAnswer,
}

#[derive(Default)]
pub struct RateGate {
    own: Vec<Own>,
    tickets: u64,
    /// Empty until the server has told its limits.
    rules: Vec<Rule>,
    /// When the request was sent whose answer has told the latest numbers. They may be as old as that.
    heard: f64,
    blocked_until: f64,
    careful_until: f64,
    /// At most one for every period.
    learned: Vec<Learned>,
}

impl RateGate {
    /// What becomes of the request has to be told with the ticket: `on_response`, `on_lost` or
    /// `on_not_delivered`.
    pub fn on_sent(&mut self, now: f64) -> Ticket {
        if self.is_quiet() {
            self.rules.iter_mut().for_each(|rule| rule.told = 0);
        }
        self.tickets += 1;
        let ticket = Ticket(self.tickets);
        self.own.push(Own { ticket, sent: now, counted: f64::INFINITY, told: false });
        ticket
    }

    /// The request never reached the server, so it does not count.
    pub fn on_not_delivered(&mut self, ticket: Ticket) {
        self.own.retain(|own| own.ticket != ticket);
    }

    /// No answer will come any more, and nobody knows whether the server has counted the request.
    pub fn on_lost(&mut self, ticket: Ticket, now: f64) {
        self.own.iter_mut().filter(|own| own.ticket == ticket).for_each(|own| own.counted = now);
        if self.rules.is_empty() {
            // How many may get lost is not known either.
            self.block(now + FRESH + PADDING);
        }
    }

    /// * `limits`: e.g. `5:10:60,30:300:1800` (requests : seconds : penalty)
    /// * `states`: e.g. `3:10:0,23:300:0` (used : seconds : penalty left)
    pub fn on_response(&mut self, ticket: Ticket, now: f64, limits: &str, states: &str, retry_after: Option<u32>) {
        // Those that were sent before a complaint was heard are refused because of the same thing.
        let is_news = self.own.iter().any(|own| own.ticket == ticket && own.sent >= self.blocked_until);
        if let Some(seconds) = retry_after {
            self.block(now + seconds as f64 + PADDING);
            self.careful_until = self.blocked_until + CAREFUL;
        }
        let (limits, states) = (rows(limits), rows(states));
        let told = !limits.is_empty() && limits.len() == states.len();
        let is_used_up = told && limits.iter().zip(&states).any(|([max, ..], [used, ..])| used >= max);
        let punished = states.iter().find(|[.., penalty]| told && *penalty > 0).map(|[_, period, _]| *period as f64);
        for own in self.own.iter_mut().filter(|own| own.ticket == ticket) {
            // It was counted before it was answered, so with the padding this is late enough.
            (own.counted, own.told) = (own.sent.max(now - PADDING), told);
            if told {
                self.heard = self.heard.max(own.sent);
            }
        }
        if told {
            let mut old = std::mem::take(&mut self.rules);
            for (i, ([max, period, _], [used, _, penalty])) in limits.into_iter().zip(states).enumerate() {
                if penalty > 0 {
                    self.block(now + penalty as f64 + PADDING);
                }
                let period = period as f64;
                let window = period + PADDING;
                let known = old.get_mut(i).filter(|r| r.period == period).map(|r| (r.told, std::mem::take(&mut r.foreign)));
                let (told, foreign) = known.unwrap_or_default();
                let mut rule = Rule { max, period, told: told.max(used as usize), foreign };
                rule.foreign.retain(|t| *t > now - window);
                // Those that may still be missing in the number, or be forgotten already, are not taken
                // off: a foreign one could hide behind them.
                let ours = self.own.iter().filter(|own| own.told && own.sent > now - period).count();
                let foreign = rule.told.saturating_sub(ours);
                if rule.foreign.len() > foreign {
                    // The server has already forgotten the oldest ones.
                    rule.foreign.drain(..rule.foreign.len() - foreign);
                }
                rule.foreign.resize(foreign, now);
                self.rules.push(rule);
            }
        }
        if is_news && !is_used_up && (retry_after.is_some() || punished.is_some()) {
            self.learn(now, punished);
        }
        let longest = self.rules.iter().map(Rule::window).fold(3600.0, f64::max);
        self.own.retain(|own| own.counted > now - longest);
    }

    /// The server complains although nothing it has told is used up, so there is a limit it does not tell. It belongs
    /// to the period the server complains about, if it says so, and otherwise to the longest one: this comes after
    /// some minutes and not after a few seconds. But not to one of many hours, or a mistake would last as long.
    fn learn(&mut self, now: f64, punished: Option<f64>) {
        let periods = || self.rules.iter().map(|rule| rule.period).filter(|period| *period <= LONG);
        let period = periods().find(|period| Some(*period) == punished).or(periods().max_by(f64::total_cmp));
        let Some(rule) = self.rules.iter().find(|rule| Some(rule.period) == period) else { return };
        // Those that are on their way may not have been counted yet.
        let own = self.own.iter().map(|own| own.counted).filter(|t| t.is_finite());
        let count = own.chain(rule.foreign.iter().copied()).filter(|t| *t > now - rule.window()).count();
        if count < 2 {
            return; // nobody has sent anything before that, so the complaint is about something older
        }
        let (allowed, period) = (self.allowed(rule, now), rule.period);
        // It may have been another program that nobody knows of, and then the count says little. So one complaint takes
        // away no more than half, and if that was not enough, the next one takes away more.
        let most = (count * 3 / 4).min(allowed.saturating_sub(1)).max(allowed / 2).max(1);
        self.learned.retain(|learned| learned.period != period);
        self.learned.push(Learned { period, most, since: now });
    }

    /// How many requests we may send within the period of this rule. It is never more than the server tells.
    fn allowed(&self, rule: &Rule, now: f64) -> usize {
        let learned = self.learned.iter().find(|learned| learned.period == rule.period);
        learned.map_or(rule.allowed(), |learned| learned.allowed(rule.allowed(), now))
    }

    pub fn block(&mut self, until: f64) {
        self.blocked_until = self.blocked_until.max(until);
    }

    fn is_quiet(&self) -> bool {
        self.own.iter().all(|own| own.counted.is_finite())
    }

    /// The earliest moment when one more request is safe.
    pub fn next_allowed(&self, now: f64) -> Next {
        if now < self.careful_until && !self.is_quiet() {
            return Next::AfterAnswer;
        }
        let start = now.max(self.blocked_until);
        let own = || self.own.iter().map(|own| own.counted);
        // No request is ever dated in the future, so a rule that is satisfied stays satisfied.
        let latest = |start: f64, free_at: &dyn Fn(&Rule) -> f64| self.rules.iter().map(free_at).fold(start, f64::max);
        // A foreign request that should be gone by now may have been followed by another one, and only
        // the next number will tell. So until then none of them is gone.
        let foreign = |rule: &Rule| std::iter::repeat_n(f64::INFINITY, rule.foreign.len());
        let mut at = latest(start, &|rule| rule.free_at(start, self.allowed(rule, now), own().chain(foreign(rule))));
        let fresh_until = if self.rules.is_empty() { 0.0 } else { self.heard + FRESH };
        if at >= fresh_until {
            // The numbers are too old for that. A single request finds out, and the others follow it.
            if !self.is_quiet() {
                return Next::AfterAnswer;
            }
            let start = start.max(fresh_until);
            at = latest(start, &|rule| {
                let foreign = rule.foreign.iter().copied();
                let free_at = rule.free_at(start, self.allowed(rule, now), own().chain(foreign));
                if rule.period > LONG {
                    return free_at;
                }
                // Those that got lost may have used what the others have left us.
                let lost = self.own.iter().filter(|own| !own.told && own.counted > self.heard).map(|own| own.counted);
                free_at.max(rule.free_at(start, rule.reserve(), lost))
            });
        }
        if at > now {
            Next::At(at)
        } else {
            Next::Now
        }
    }

    fn count(&self, rule: &Rule, now: f64) -> usize {
        self.own.iter().map(|own| own.counted).chain(rule.foreign.iter().copied()).filter(|t| *t > now - rule.window()).count()
    }

    /// How much of the tightest limit is used up, from 0 to 1.
    pub fn load(&self, now: f64) -> f64 {
        self.rules.iter().map(|rule| self.count(rule, now) as f64 / self.allowed(rule, now) as f64).fold(0.0, f64::max)
    }

    /// How many requests the limits have room for. That is not how many may be sent at once: while the
    /// numbers are old, a single one has to find out first.
    pub fn free(&self, now: f64) -> usize {
        if self.blocked_until > now {
            return 0;
        }
        let free = |rule: &Rule| self.allowed(rule, now).saturating_sub(self.count(rule, now));
        self.rules.iter().map(free).min().unwrap_or(self.is_quiet() as usize)
    }

    /// When the limits for at least `period` seconds have room for one more request, for two, and so on up to `count`,
    /// if nothing else is sent in the meantime. A limit that nobody knows of yet is not in the way.
    pub fn room(&self, now: f64, period: f64, count: usize) -> impl Iterator<Item = f64> + '_ {
        let start = now.max(self.blocked_until);
        (0..count).map(move |others| {
            let free_at = |rule: &Rule| {
                // One that is on its way counts as if it was counted now.
                let counted = self.own.iter().map(|own| own.counted.min(now)).chain(rule.foreign.iter().copied());
                // A limit smaller than that never has more room than when nothing of it is used up.
                rule.free_at(start, self.allowed(rule, now).saturating_sub(others).max(1), counted)
            };
            self.rules.iter().filter(|rule| rule.period >= period).map(free_at).fold(start, f64::max)
        })
    }

    /// `instant` turns seconds into a moment.
    pub fn usage(&self, now: f64, instant: impl Fn(f64) -> Instant) -> Vec<Usage> {
        let ends = |r: &Rule| {
            // One that is on its way counts as if it was counted now.
            let counted = self.own.iter().map(|own| own.counted.min(now)).chain(r.foreign.iter().copied());
            counted.filter(|t| *t > now - r.period).map(|t| instant(t + r.period)).collect()
        };
        let usage = |r: &Rule| Usage { max: r.max, allowed: self.allowed(r, now) as u32, period: r.period as u32, ends: ends(r) };
        self.rules.iter().map(usage).collect()
    }
}

fn rows(header: &str) -> Vec<[u32; 3]> {
    header
        .split(',')
        .filter_map(|part| {
            let mut bits = part.trim().split(':').map(|b| b.parse::<u32>().ok());
            Some([bits.next()??, bits.next()??, bits.next()??])
        })
        .collect()
}

#[cfg(test)]
mod simulation;
#[cfg(test)]
mod tests;
