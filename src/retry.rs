//! Pauses between attempts, longer after every failure in a row.

use std::time::{Duration, Instant};

/// `pauses` are in seconds. The last one is used for all further failures.
pub fn pause(pauses: &[u64], failures: usize) -> Duration {
    Duration::from_secs(pauses[failures.min(pauses.len() - 1)])
}

/// Something that is needed once and is tried until it succeeds.
pub struct Retry {
    pauses: &'static [u64],
    /// When to try next; `None` when there is nothing more to try.
    pub at: Option<Instant>,
    failures: usize,
}

impl Retry {
    /// The first attempt is due at once.
    pub fn new(pauses: &'static [u64]) -> Self {
        Self { pauses, at: Some(Instant::now()), failures: 0 }
    }

    pub fn is_due(&self, now: Instant) -> bool {
        self.at.is_some_and(|at| at <= now)
    }

    pub fn has_failed(&self) -> bool {
        self.failures > 0
    }

    pub fn fails(&mut self, now: Instant) {
        self.at = Some(now + pause(self.pauses, self.failures));
        self.failures += 1;
    }

    /// The next attempts are as far from each other as possible.
    pub fn fails_badly(&mut self, now: Instant) {
        self.failures = self.failures.max(self.pauses.len() - 1);
        self.fails(now);
    }

    /// What made the attempts fail may be gone.
    pub fn start_over(&mut self, now: Instant) {
        if self.at.is_some() {
            (self.at, self.failures) = (Some(now), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_grow_up_to_the_last_one() {
        let now = Instant::now();
        let mut retry = Retry::new(&[1, 5, 60]);
        type Step = fn(&mut Retry, Instant);
        let steps: [(Step, u64); 8] = [
            (Retry::fails, 1),
            (Retry::fails, 5),
            (Retry::fails, 60),
            (Retry::fails, 60),
            (Retry::start_over, 0),
            (Retry::fails, 1),
            (Retry::fails_badly, 60),
            (Retry::fails, 60),
        ];
        for (step, seconds) in steps {
            step(&mut retry, now);
            assert_eq!(retry.at, Some(now + Duration::from_secs(seconds)));
        }
        retry.at = None;
        retry.start_over(now);
        assert!(!retry.is_due(now));
    }
}
