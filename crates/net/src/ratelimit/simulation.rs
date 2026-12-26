//! Plays the program against a made-up trade site, with everything that can go wrong on the way, and
//! checks that the site never counts more requests than it allows.

use super::*;

/// The limits of the search: requests, seconds, and how many of the requests are left to other programs.
const RULES: [(usize, f64, usize); 4] = [(5, 10.0, 1), (15, 60.0, 3), (30, 300.0, 6), (600, 21600.0, 20)];
const LIMITS: &str = "5:10:60,15:60:300,30:300:1800,600:21600:3600";
const MINUTES: f64 = 3.0;
/// For how many seconds the site blocks whoever exceeds the limit it does not tell.
const PENALTY: f64 = 600.0;

/// After a change of the gate, try many more: `SEEDS=20000 cargo test --profile quick -p net simulation`.
fn seeds() -> std::ops::Range<u64> {
    0..std::env::var("SEEDS").map_or(100, |count| count.parse().unwrap())
}

#[test]
fn no_limit_is_ever_exceeded() {
    let (mut sent, mut most) = (0, 0);
    for seed in seeds() {
        let mut world = World::new(seed);
        world.play();
        (sent, most) = (sent + world.sent, most.max(world.most));
    }
    // It would be easy to stay within the limits by sending nothing.
    assert!(sent > seeds().count() * 8 && most == 3, "{sent} sent, at most {most} at once");
}

/// The same with a limit that the site does not tell, for three hours: nothing else is exceeded, and it soon knows better
/// than to have itself blocked.
#[test]
fn a_limit_that_is_not_told_is_kept_all_the_same() {
    for seed in seeds().step_by(50) {
        let mut world = World { hidden: 20, minutes: 180.0, ..World::new(seed) };
        world.play();
        assert!(world.complaints <= 2 && world.sent > 150, "seed {seed}: {} complaints, {} sent", world.complaints, world.sent);
    }
}

/// The player always has something to price. Before anything was learned from a complaint, there were 16 of them in three
/// hours with a limit of 20 or 22, one after every 20 or 22 searches.
#[test]
fn whoever_prices_all_the_time_is_hardly_ever_blocked() {
    let play = |hidden: usize| {
        let mut world = World { hidden, ..World::new(0) };
        let (mut good, mut now) = (0, 0.0);
        while now < 3.0 * 3600.0 {
            if let Next::At(at) = world.gate.next_allowed(now) {
                now = at;
                continue;
            }
            let ticket = world.gate.on_sent(now);
            world.now = now;
            let (state, is_refused) = world.count();
            world.gate.on_response(ticket, now, LIMITS, &state, is_refused.then_some(PENALTY as u32));
            good += !is_refused as usize;
            now += 0.3;
        }
        (good, world.complaints)
    };
    assert_eq!([20, 22, 24].map(play), [(537, 1), (579, 1), (580, 0)]);
}

/// Random numbers, but the same ones in every run.
struct Dice(u64);

impl Dice {
    /// From 0 to 1.
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[derive(PartialEq)]
enum End {
    Answered,
    NotDelivered,
    Lost,
}

struct Request {
    ticket: Ticket,
    end: End,
    ends: f64,
    /// When the server counts it. Infinity if it never gets there.
    counts: f64,
    /// What the server has told when it counted the request, and whether it has refused it.
    state: String,
    is_refused: bool,
}

struct World {
    seed: u64,
    dice: Dice,
    gate: RateGate,
    now: f64,
    /// When the server has counted the requests of everybody, and those of the others.
    all: Vec<f64>,
    others: Vec<f64>,
    on_way: Vec<Request>,
    /// When the server has counted the newest request whose answer has arrived.
    known: f64,
    sent: usize,
    /// How many were on their way at once.
    most: usize,
    minutes: f64,
    /// A limit for five minutes that the site does not tell, until when it blocks everybody, and how often it has begun to.
    hidden: usize,
    blocked_until: f64,
    complaints: usize,
}

/// How many of these moments, which are in order, are later than that one.
fn later(times: &[f64], than: f64) -> usize {
    times.len() - times.partition_point(|t| *t <= than)
}

impl World {
    fn new(seed: u64) -> Self {
        let (dice, gate, known) = (Dice(seed), RateGate::default(), f64::NEG_INFINITY);
        let (all, others, on_way) = (Vec::new(), Vec::new(), Vec::new());
        let (sent, most, complaints) = (0, 0, 0);
        let (now, minutes, hidden, blocked_until) = (0.0, MINUTES, usize::MAX, 0.0);
        Self { seed, dice, gate, now, all, others, on_way, known, sent, most, minutes, hidden, blocked_until, complaints }
    }

    /// The program sends a request whenever the gate lets it, except for a few breaks. The others do the same,
    /// but at random moments.
    fn play(&mut self) {
        let (mut next, mut next_other) = (0.0, 0.0);
        while self.now < self.minutes * 60.0 {
            let mut wake = next;
            while next <= self.now {
                match self.gate.next_allowed(self.now) {
                    Next::Now => self.send(),
                    Next::At(at) => {
                        wake = at;
                        break;
                    }
                    Next::AfterAnswer => {
                        assert!(!self.on_way.is_empty(), "waits for nothing, seed {}", self.seed);
                        wake = f64::INFINITY;
                        break;
                    }
                }
                if self.dice.roll() < 0.05 {
                    next = self.now + 60.0 * self.dice.roll();
                    wake = next;
                }
            }
            let events = self.on_way.iter().map(|r| if r.counts > self.now { r.counts.min(r.ends) } else { r.ends });
            self.now = events.chain([wake, next_other]).fold(f64::INFINITY, f64::min);
            if self.now == next_other {
                if self.others_may() {
                    self.count();
                    self.others.push(self.now);
                }
                next_other = self.now + self.dice.roll() * if self.dice.roll() < 0.7 { 1.0 } else { 5.0 };
            }
            if let Some(i) = self.on_way.iter().position(|r| r.counts == self.now) {
                (self.on_way[i].state, self.on_way[i].is_refused) = self.count();
            }
            if let Some(i) = self.on_way.iter().position(|r| r.ends == self.now) {
                self.end(i);
            }
        }
    }

    fn send(&mut self) {
        let ticket = self.gate.on_sent(self.now);
        // From 0.05 to 15 s, and it is counted somewhere on the way.
        let ends = self.now + 0.05 * 300f64.powf(self.dice.roll());
        let counts = self.now + (ends - self.now) * self.dice.roll();
        let (end, counts) = match self.dice.roll() {
            r if r < 0.5 => (End::Answered, counts),
            r if r < 0.6 => (End::Lost, counts),
            r if r < 0.65 => (End::Lost, f64::INFINITY),
            _ => (End::NotDelivered, f64::INFINITY),
        };
        self.on_way.push(Request { ticket, end, ends, counts, state: String::new(), is_refused: false });
        (self.sent, self.most) = (self.sent + 1, self.most.max(self.on_way.len()));
    }

    fn end(&mut self, place: usize) {
        let Request { ticket, end, counts, state, is_refused, .. } = self.on_way.swap_remove(place);
        match end {
            End::Answered => {
                self.gate.on_response(ticket, self.now, LIMITS, &state, is_refused.then_some(PENALTY as u32));
                self.known = self.known.max(counts);
            }
            End::NotDelivered => self.gate.on_not_delivered(ticket),
            End::Lost => self.gate.on_lost(ticket, self.now),
        }
    }

    /// The server counts one more request, also one that it refuses, and tells how much is used up.
    fn count(&mut self) -> (String, bool) {
        self.all.push(self.now);
        let used = RULES.map(|(max, period, _)| {
            let used = later(&self.all, self.now - period);
            assert!(used <= max, "{used} of {max} requests in {period} s, seed {}", self.seed);
            format!("{used}:{period}:0")
        });
        let is_refused = self.now < self.blocked_until || later(&self.all, self.now - 300.0) > self.hidden;
        if is_refused {
            self.complaints += (self.now >= self.blocked_until) as usize;
            self.blocked_until = self.blocked_until.max(self.now + PENALTY);
        }
        (used.join(","), is_refused)
    }

    /// The others respect the limits as we do, and what we cannot know of is less than what is left for them.
    fn others_may(&self) -> bool {
        // Nor do they get the address blocked all by themselves, because nobody could do anything about that.
        if self.now < self.blocked_until || later(&self.all, self.now - 300.0) >= self.hidden / 2 {
            return false;
        }
        // We know of everything up to a number that is not too old, or that is about to arrive.
        let counted = self.on_way.iter().filter(|r| r.end == End::Answered && r.counts <= self.now).map(|r| r.counts);
        let is_fresh = self.known > self.now - FRESH;
        let since = counted.filter(|t| *t > self.known).chain(is_fresh.then_some(self.known)).fold(f64::INFINITY, f64::min);
        let coming = self.on_way.iter().filter(|r| r.counts > self.now && r.counts.is_finite()).count();
        RULES.iter().all(|(max, period, reserve)| {
            let start = self.now - period;
            later(&self.others, since.max(start)) < *reserve && later(&self.all, start) + coming < max - reserve
        })
    }
}
