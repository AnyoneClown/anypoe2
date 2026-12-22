//! Стежить за лімітами trade за заголовками `X-Rate-Limit-*`.
//!
//! Ліміт рахується на IP, тому його ділять ця програма, Exiled Exchange 2 і браузер.
//! Тож 20% кожного ліміту завжди лишається вільним, а чужі запити вважаються
//! зробленими щойно (найгірший випадок).
//!
//! Час — секунди від довільного початку, щоб логіку можна було тестувати без очікування.

struct Rule {
    max: u32,
    period: f64,
    /// Скільки запитів у вікні зробили інші програми, станом на `seen_at`.
    foreign: u32,
    seen_at: f64,
}

impl Rule {
    fn allowed(&self) -> u32 {
        let reserve = ((self.max as f64 * 0.2).round() as u32).max(1);
        self.max.saturating_sub(reserve).max(1)
    }

    fn foreign_ends(&self) -> f64 {
        self.seen_at + self.period + PADDING
    }
}

const PADDING: f64 = 1.0;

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

    /// * `limits` — напр. `5:10:60,30:300:1800` (запитів : секунд : покарання)
    /// * `states` — напр. `3:10:0,23:300:0` (використано : секунд : залишок покарання)
    pub fn on_response(&mut self, now: f64, limits: &str, states: &str, retry_after: Option<u32>) {
        if let Some(seconds) = retry_after {
            self.block(now + seconds as f64);
        }
        let (limits, states) = (rows(limits), rows(states));
        if !limits.is_empty() && limits.len() == states.len() {
            let mut rules = Vec::new();
            for (limit, state) in limits.iter().zip(&states) {
                if state[2] > 0 {
                    self.block(now + state[2] as f64);
                }
                let period = limit[1] as f64;
                rules.push(Rule {
                    max: limit[0],
                    period,
                    foreign: state[0].saturating_sub(self.own_within(now, period)),
                    seen_at: now,
                });
            }
            self.rules = rules;
        }
        let longest = self.rules.iter().map(|r| r.period).fold(0.0, f64::max).max(3600.0);
        self.own.retain(|t| *t >= now - longest - PADDING);
    }

    pub fn block(&mut self, until: f64) {
        self.blocked_until = self.blocked_until.max(until);
    }

    /// Найближчий момент, коли можна безпечно надіслати ще один запит.
    pub fn next_allowed(&self, now: f64) -> f64 {
        let start = now.max(self.blocked_until);
        // Правила незалежні, тож момент має задовольняти всі одразу.
        let mut candidates = vec![start];
        for rule in &self.rules {
            candidates.push(rule.foreign_ends());
            candidates.extend(self.own.iter().map(|t| t + rule.period + PADDING));
        }
        candidates.retain(|t| *t >= start);
        candidates.sort_by(f64::total_cmp);
        let fits = |t: &f64| self.rules.iter().all(|r| self.fits(r, *t));
        candidates.iter().copied().find(fits).unwrap_or(start)
    }

    fn fits(&self, rule: &Rule, at: f64) -> bool {
        let foreign = if at < rule.foreign_ends() { rule.foreign } else { 0 };
        self.own_within(at, rule.period) + foreign < rule.allowed()
    }

    fn own_within(&self, at: f64, period: f64) -> u32 {
        self.own.iter().filter(|t| **t > at - period - PADDING && **t <= at).count() as u32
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

    // Справжні ліміти пошуку trade2, грудень 2026.
    const SEARCH: &str = "5:10:60,15:60:300,30:300:1800,600:21600:3600";

    #[test]
    fn first_request_is_immediate() {
        assert_eq!(RateGate::default().next_allowed(100.0), 100.0);
    }

    #[test]
    fn waits_out_requests_made_by_other_programs() {
        let mut gate = RateGate::default();
        gate.on_sent(0.0);
        // 23 із 30 за 5 хвилин: наш 1, чужих 22. Дозволено 24, тож ще один запит можна.
        gate.on_response(0.0, SEARCH, "1:10:0,1:60:0,23:300:0,78:21600:0", None);
        assert_eq!(gate.next_allowed(1.0), 1.0);
        gate.on_sent(1.0);
        gate.on_response(1.0, SEARCH, "2:10:0,2:60:0,24:300:0,79:21600:0", None);
        // Далі треба дочекатися кінця чужих запитів або свого першого.
        assert_eq!(gate.next_allowed(2.0), 301.0);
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
                assert!(count(period) as u32 <= max - 1, "{max} за {period} с, t={now}");
            }
            let state: Vec<String> = limits.iter().map(|(_, p)| format!("{}:{p}:0", count(*p))).collect();
            gate.on_response(now, SEARCH, &state.join(","), None);
        }
    }

    #[test]
    fn retry_after_and_active_penalty_block() {
        let mut gate = RateGate::default();
        gate.on_response(10.0, "", "", Some(60));
        assert_eq!(gate.next_allowed(11.0), 70.0);
        gate.on_response(10.0, "5:10:60", "6:10:55", None);
        gate.on_response(10.0, "5:10:60", "1:10:300", None);
        assert_eq!(gate.next_allowed(11.0), 310.0);
    }

    #[test]
    fn malformed_headers_are_ignored() {
        let mut gate = RateGate::default();
        gate.on_response(0.0, "abc,1:2", ":::", None);
        assert_eq!(gate.next_allowed(5.0), 5.0);
    }
}
