//! Keeps within the trade limits announced in the `X-Rate-Limit-*` headers.
//!
//! The limit is counted per IP address, so this program, Exiled Exchange 2 and the browser share
//! it. That is why a part of every limit is always left free, and why requests made by others are
//! tracked too: when the server has counted more than we sent, the extra ones are assumed to have
//! been made just now (the worst case).
//!
//! Time is in seconds from an arbitrary start, so the logic can be tested without waiting.

use std::time::Instant;

/// Added to every period: the clocks and the network delay are never exact.
const PADDING: f64 = 1.0;

struct Rule {
    max: u32,
    period: f64,
    /// When other programs made their requests, oldest first.
    foreign: Vec<f64>,
}

impl Rule {
    /// A fifth of the limit is left to other programs, but no more than 20 requests: the six-hour
    /// limit is so large that a fifth of it would only make the user wait for nothing.
    fn allowed(&self) -> usize {
        let reserve = (self.max / 5).clamp(1, 20);
        self.max.saturating_sub(reserve).max(1) as usize
    }

    fn window(&self) -> f64 {
        self.period + PADDING
    }
}

/// How much of one limit is used up.
#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub max: u32,
    pub period: u32,
    /// When each of the counted requests is forgotten. They are not counted here, so that the number
    /// stays right while nothing is sent.
    pub ends: Vec<Instant>,
}

impl Usage {
    pub fn used(&self, now: Instant) -> usize {
        self.ends.iter().filter(|end| **end > now).count()
    }

    /// From 0 to 1.
    pub fn part(&self, now: Instant) -> f32 {
        (self.used(now) as f32 / self.max.max(1) as f32).min(1.0)
    }
}

#[derive(Default)]
pub struct RateGate {
    own: Vec<f64>,
    rules: Vec<Rule>,
    blocked_until: f64,
}

impl RateGate {
    pub fn on_sent(&mut self, now: f64) {
        self.own.push(now);
    }

    /// The last request never reached the server, so it does not count.
    pub fn on_not_delivered(&mut self) {
        self.own.pop();
    }

    /// * `limits`: e.g. `5:10:60,30:300:1800` (requests : seconds : penalty)
    /// * `states`: e.g. `3:10:0,23:300:0` (used : seconds : penalty left)
    pub fn on_response(&mut self, now: f64, limits: &str, states: &str, retry_after: Option<u32>) {
        if let Some(seconds) = retry_after {
            self.block(now + seconds as f64 + PADDING);
        }
        let (limits, states) = (rows(limits), rows(states));
        if !limits.is_empty() && limits.len() == states.len() {
            let mut old = std::mem::take(&mut self.rules);
            for (i, ([max, period, _], [used, _, penalty])) in limits.into_iter().zip(states).enumerate() {
                if penalty > 0 {
                    self.block(now + penalty as f64 + PADDING);
                }
                let known = old.get_mut(i).filter(|r| r.period == period as f64).map(|r| std::mem::take(&mut r.foreign));
                let mut rule = Rule { max, period: period as f64, foreign: known.unwrap_or_default() };
                rule.foreign.retain(|t| *t > now - rule.period - PADDING);
                let foreign = (used as usize).saturating_sub(self.own_since(now - rule.window()));
                if rule.foreign.len() > foreign {
                    // The server has already forgotten the oldest ones.
                    rule.foreign.drain(..rule.foreign.len() - foreign);
                }
                rule.foreign.resize(foreign, now);
                self.rules.push(rule);
            }
        }
        let longest = self.rules.iter().map(Rule::window).fold(3600.0, f64::max);
        self.own.retain(|t| *t > now - longest);
    }

    pub fn block(&mut self, until: f64) {
        self.blocked_until = self.blocked_until.max(until);
    }

    /// The earliest moment when one more request is safe.
    pub fn next_allowed(&self, now: f64) -> f64 {
        let start = now.max(self.blocked_until);
        // No request is ever dated in the future, so a rule that is satisfied stays satisfied.
        self.rules.iter().map(|rule| self.free_at(rule, start)).fold(start, f64::max)
    }

    fn free_at(&self, rule: &Rule, start: f64) -> f64 {
        let since = start - rule.window();
        let mut counted: Vec<f64> = self.own.iter().chain(&rule.foreign).copied().filter(|t| *t > since).collect();
        if counted.len() < rule.allowed() {
            return start;
        }
        counted.sort_by(f64::total_cmp);
        // Once this one expires, one place is free.
        counted[counted.len() - rule.allowed()] + rule.window()
    }

    fn own_since(&self, since: f64) -> usize {
        self.own.iter().filter(|t| **t > since).count()
    }

    /// How much of the tightest limit is used up, from 0 to 1.
    pub fn load(&self, now: f64) -> f64 {
        let count = |r: &Rule| self.own_since(now - r.window()) + r.foreign.iter().filter(|t| **t > now - r.window()).count();
        self.rules.iter().map(|r| count(r) as f64 / r.allowed() as f64).fold(0.0, f64::max)
    }

    /// `instant` turns seconds into a moment.
    pub fn usage(&self, now: f64, instant: impl Fn(f64) -> Instant) -> Vec<Usage> {
        let ends = |r: &Rule| {
            let counted = self.own.iter().chain(&r.foreign).filter(|t| **t > now - r.period);
            counted.map(|t| instant(t + r.period)).collect()
        };
        self.rules.iter().map(|r| Usage { max: r.max, period: r.period as u32, ends: ends(r) }).collect()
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
mod tests {
    use super::*;
    use std::time::Duration;

    /// How much is used up at a moment, for every rule.
    fn used(gate: &RateGate, now: f64) -> Vec<usize> {
        let start = Instant::now();
        let instant = |seconds: f64| start + Duration::from_secs_f64(seconds);
        gate.usage(now, instant).iter().map(|u| u.used(instant(now))).collect()
    }

    // Real trade2 search limits, December 2026.
    const SEARCH: &str = "5:10:60,15:60:300,30:300:1800,600:21600:3600";

    #[test]
    fn first_request_is_immediate() {
        assert_eq!(RateGate::default().next_allowed(100.0), 100.0);
    }

    #[test]
    fn waits_out_requests_made_by_other_programs() {
        let mut gate = RateGate::default();
        gate.on_sent(0.0);
        // 23 of 30 in 5 minutes: 1 is ours, 22 are not. 24 are allowed, so one more is fine.
        gate.on_response(0.0, SEARCH, "1:10:0,1:60:0,23:300:0,78:21600:0", None);
        assert_eq!(gate.next_allowed(1.0), 1.0);
        gate.on_sent(1.0);
        gate.on_response(1.0, SEARCH, "2:10:0,2:60:0,24:300:0,79:21600:0", None);
        // Now it has to wait for its own first request or the foreign ones to expire.
        assert_eq!(gate.next_allowed(2.0), 301.0);
        assert_eq!(used(&gate, 2.0), [2, 2, 24, 79]);
        // What was counted once is forgotten by itself, without another request.
        let (start, seconds) = (Instant::now(), Duration::from_secs_f64);
        let usage = gate.usage(2.0, |t| start + seconds(t));
        let after = |t: f64| usage.iter().map(|u| u.used(start + seconds(t))).collect::<Vec<_>>();
        assert_eq!((after(10.5), after(400.0)), (vec![1, 2, 24, 79], vec![0, 0, 0, 79]));
    }

    #[test]
    fn foreign_requests_keep_their_first_seen_time() {
        let mut gate = RateGate::default();
        gate.on_response(0.0, "10:100:60", "7:100:0", None);
        gate.on_sent(50.0);
        gate.on_response(50.0, "10:100:60", "8:100:0", None);
        // The seven were seen at 0, so they are gone at 101, not at 151.
        assert_eq!(gate.next_allowed(51.0), 101.0);
        // Another program has just sent two more.
        gate.on_sent(102.0);
        gate.on_response(102.0, "10:100:60", "4:100:0", None);
        assert_eq!(used(&gate, 102.0), [4]);
    }

    #[test]
    fn a_heavy_day_does_not_stop_the_program() {
        let mut gate = RateGate::default();
        gate.on_response(0.0, "600:21600:3600", "481:21600:0", None);
        assert_eq!(gate.next_allowed(1.0), 1.0);
        gate.on_response(2.0, "600:21600:3600", "580:21600:0", None);
        assert!(gate.next_allowed(3.0) > 3.0);
    }

    #[test]
    fn long_run_never_exceeds_any_limit() {
        let limits = [(5u32, 10.0), (15, 60.0), (30, 300.0), (600, 21600.0)];
        let mut gate = RateGate::default();
        let mut sent: Vec<f64> = Vec::new();
        let mut now = 0.0;
        for _ in 0..700 {
            now = gate.next_allowed(now);
            sent.push(now);
            gate.on_sent(now);
            let count = |p: f64| sent.iter().filter(|t| **t > now - p).count();
            for (max, period) in limits {
                assert!((count(period) as u32) < max, "{max} per {period} s, t={now}");
            }
            let state: Vec<String> = limits.iter().map(|(_, p)| format!("{}:{p}:0", count(*p))).collect();
            gate.on_response(now, SEARCH, &state.join(","), None);
        }
    }

    #[test]
    fn retry_after_and_active_penalty_block() {
        let mut gate = RateGate::default();
        gate.on_response(10.0, "", "", Some(60));
        assert_eq!(gate.next_allowed(11.0), 71.0);
        gate.on_response(10.0, "5:10:60", "6:10:55", None);
        gate.on_response(10.0, "5:10:60", "1:10:300", None);
        assert_eq!(gate.next_allowed(11.0), 311.0);
    }

    #[test]
    fn undelivered_requests_do_not_count() {
        let mut gate = RateGate::default();
        gate.on_response(0.0, "2:10:60", "0:10:0", None);
        gate.on_sent(1.0);
        assert_eq!(gate.next_allowed(1.0), 12.0);
        gate.on_not_delivered();
        assert_eq!(gate.next_allowed(1.0), 1.0);
    }

    #[test]
    fn malformed_headers_are_ignored() {
        let mut gate = RateGate::default();
        gate.on_response(0.0, "abc,1:2", ":::", None);
        assert_eq!(gate.next_allowed(5.0), 5.0);
    }
}
