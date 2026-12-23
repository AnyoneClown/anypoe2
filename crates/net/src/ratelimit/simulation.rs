//! Plays the program against a made-up trade site, with everything that can go wrong on the way, and
//! checks that the site never counts more requests than it allows.

use super::*;

/// The limits of the search: requests, seconds, and how many of the requests are left to other programs.
const RULES: [(usize, f64, usize); 4] = [(5, 10.0, 1), (15, 60.0, 3), (30, 300.0, 6), (600, 21600.0, 20)];
const LIMITS: &str = "5:10:60,15:60:300,30:300:1800,600:21600:3600";
const MINUTES: f64 = 3.0;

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
    /// What the server has told when it counted the request.
    state: String,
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
}

/// How many of these moments, which are in order, are later than that one.
fn later(times: &[f64], than: f64) -> usize {
    times.len() - times.partition_point(|t| *t <= than)
}

impl World {
    fn new(seed: u64) -> Self {
        let (dice, gate, known) = (Dice(seed), RateGate::default(), f64::NEG_INFINITY);
        let (all, others, on_way) = (Vec::new(), Vec::new(), Vec::new());
        Self { seed, dice, gate, now: 0.0, all, others, on_way, known, sent: 0, most: 0 }
    }

    /// The program sends a request whenever the gate lets it, except for a few breaks. The others do the same,
    /// but at random moments.
    fn play(&mut self) {
        let (mut next, mut next_other) = (0.0, 0.0);
        while self.now < MINUTES * 60.0 {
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
                self.on_way[i].state = self.count();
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
        self.on_way.push(Request { ticket, end, ends, counts, state: String::new() });
        (self.sent, self.most) = (self.sent + 1, self.most.max(self.on_way.len()));
    }

    fn end(&mut self, place: usize) {
        let Request { ticket, end, counts, state, .. } = self.on_way.swap_remove(place);
        match end {
            End::Answered => {
                self.gate.on_response(ticket, self.now, LIMITS, &state, None);
                self.known = self.known.max(counts);
            }
            End::NotDelivered => self.gate.on_not_delivered(ticket),
            End::Lost => self.gate.on_lost(ticket, self.now),
        }
    }

    /// The server counts one more request and tells how much is used up.
    fn count(&mut self) -> String {
        self.all.push(self.now);
        let used = RULES.map(|(max, period, _)| {
            let used = later(&self.all, self.now - period);
            assert!(used <= max, "{used} of {max} requests in {period} s, seed {}", self.seed);
            format!("{used}:{period}:0")
        });
        used.join(",")
    }

    /// The others respect the limits as we do, and what we cannot know of is less than what is left for them.
    fn others_may(&self) -> bool {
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
