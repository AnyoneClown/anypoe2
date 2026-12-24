//! Many different items, and answers that come in any order, late, or not at all.

use super::*;
use item::Item;
use pricing::testing::{listing, properties, rates, World};
use pricing::{price_now, Engine, Price};

/// Two of them do not hold anybody up. After a change of the worker, try more: `SEEDS=500 cargo test -p app storm`.
fn seeds() -> std::ops::RangeInclusive<u64> {
    1..=std::env::var("SEEDS").map_or(2, |count| count.parse().unwrap())
}

/// The same numbers for the same seed.
struct Luck(u64);

impl Luck {
    fn below(&mut self, limit: usize) -> usize {
        for shift in [13, -7, 17] {
            self.0 ^= if shift > 0 { self.0 << shift } else { self.0 >> -shift };
        }
        (self.0 % limit as u64) as usize
    }

    fn values(&mut self) -> [i32; 5] {
        std::array::from_fn(|_| [0, 20 + self.below(40) as i32][self.below(2)])
    }
}

/// Trade on a bad day.
struct Storm {
    world: World,
    luck: Luck,
    /// How many searches can still be sent.
    free: usize,
    fails: bool,
}

impl Storm {
    fn new(seed: u64) -> Self {
        let mut luck = Luck(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let listings = (0..400).map(|n| {
            // Some have put up a lot, and it is cheap.
            let seller = if luck.below(4) == 0 { "Many".into() } else { format!("Seller{n}") };
            let (values, luxury) = (luck.values(), luck.below(60) as f64);
            let price = values.iter().sum::<i32>() as f64 / 10.0 + if seller == "Many" { 1.0 } else { luxury };
            Listing { values: properties(values), ..listing(&seller, price.round() + 1.0, ["exalted", "chaos"][n % 2]) }
        });
        Self { world: World { listings: listings.collect(), ..World::default() }, luck, free: usize::MAX, fails: false }
    }

    fn stone(&mut self) -> String {
        let [rarity, pack, rare, ..] = self.luck.values();
        let tier = 14 + self.luck.below(2);
        format!(
            "Item Class: Waystones\nRarity: Rare\nStone {}\nWaystone (Tier {tier})\n--------\nItem Rarity: +{rarity}%\nPack Size: +{pack}%\nMonster Rarity: +{rare}%\n",
            self.luck.below(1000)
        )
    }

    fn fail<T: Send + 'static>(&mut self) -> Option<Result<Call<T>, Instant>> {
        let error = |error| Some(Ok(Box::new(|| Err(error)) as Call<T>));
        match self.luck.below(if self.fails { 12 } else { 1 }) {
            1 => error(TradeError::Temporary("no connection".into())),
            2 => error(TradeError::Limited(Instant::now() + Duration::from_secs(60))),
            _ => None,
        }
    }
}

impl Market for Storm {
    fn leagues(&mut self) -> Call<Vec<String>> {
        self.world.leagues()
    }
    fn search(&mut self, league: &str, query: &Value) -> Result<Call<SearchResult>, Instant> {
        self.free = self.free.checked_sub(1).ok_or(Instant::now() + Duration::from_secs(60))?;
        self.fail().unwrap_or_else(|| self.world.search(league, query))
    }
    fn fetch(&mut self, search_id: &str, ids: &[String]) -> Result<Call<Vec<Listing>>, Instant> {
        self.fail().unwrap_or_else(|| self.world.fetch(search_id, ids))
    }
    fn rates(&mut self, league: &str) -> Call<Rates> {
        self.world.rates(league)
    }
    fn free_searches(&self) -> usize {
        self.free
    }
    fn room_at(&self, _: u32, searches: usize) -> Option<Instant> {
        (self.free < searches).then(|| Instant::now() + Duration::from_secs(60))
    }
}

fn price(price: &Price) -> (u32, String) {
    (price.amount, price.currency.clone())
}

/// What an item costs when nothing else is asked about.
fn price_alone(storm: &Storm, item: &Item, settings: &Settings) -> Option<(u32, String)> {
    let mut world = World { listings: storm.world.listings.clone(), ..World::default() };
    let result = price_now(&mut Engine::default(), &mut world, item, None, settings, &rates()).unwrap();
    result.estimate.price.as_ref().map(price)
}

#[test]
fn everything_gets_its_price_whatever_happens() {
    for seed in seeds() {
        let mut storm = Storm::new(seed);
        let mut luck = Luck(seed);
        (storm.free, storm.fails) = (3, true);
        let shared = Shared::new(Settings { league: "Standard".into(), ..Settings::default() });
        let mut w = Worker::new(shared, storm);
        w.leagues.at = None;
        let answers = hold(&mut w);
        for _ in 0..400 {
            match luck.below(12) {
                0 | 1 => {
                    let stone = w.market.stone();
                    assert!(w.shared.lock().add(&stone));
                }
                2 => {
                    let mut state = w.shared.lock();
                    if let Some(id) = state.selected {
                        state.remove(id);
                    }
                }
                3 => w.shared.lock().undo(),
                4 => w.shared.lock().reprice(),
                5 => {
                    w.market.free += 1;
                    w.stop_waiting();
                }
                _ if !answers.borrow().is_empty() => {
                    let count = answers.borrow().len();
                    let answer = answers.borrow_mut().swap_remove(luck.below(count));
                    answer();
                }
                _ => {}
            }
            w.drain();
            assert!(answers.borrow().len() <= MOST_AT_ONCE + 1, "together with the rates");
            let waits = w.shared.lock().entries.iter().any(|e| e.is_queued());
            let limited = w.shared.lock().waiting_until.is_some();
            assert!(!waits || limited || !answers.borrow().is_empty(), "nothing would wake it: {:?}", w.statuses());
        }
        (w.market.free, w.market.fails) = (usize::MAX, false);
        for _ in 0..3 {
            w.stop_waiting();
            w.drain();
            while !answers.borrow().is_empty() {
                answers.take().into_iter().for_each(|answer| answer());
                w.drain();
            }
            w.shared.lock().reprice();
        }
        let state = w.shared.lock();
        for entry in &state.entries {
            let result = entry.result.as_ref().unwrap();
            let alone = price_alone(&w.market, &entry.item, &state.settings);
            assert_eq!((&entry.status, result.estimate.price.is_some()), (&Status::Done, alone.is_some()));
            // An answer taken from a wider search of another item shows more listings or fewer, so what looks like
            // bait may be different.
            if result.total.is_some() && result.stage == 0 {
                assert_eq!(result.estimate.price.as_ref().map(price), alone, "seed {seed}, {}", entry.item.name);
            }
        }
    }
}

#[test]
fn hardly_any_search_is_sent_that_would_not_be_needed_one_by_one() {
    let (mut together, mut one_by_one) = (0, 0);
    for seed in seeds() {
        let mut storm = Storm::new(seed);
        storm.free = 1000;
        let stones: Vec<String> = (0..25).map(|_| storm.stone()).collect();
        let shared = Shared::new(Settings { league: "Standard".into(), ..Settings::default() });
        stones.iter().for_each(|stone| assert!(shared.lock().add(stone)));
        let mut world = World { listings: storm.world.listings.clone(), ..World::default() };
        let mut engine = Engine::default();
        {
            let state = shared.lock();
            for entry in &state.entries {
                price_now(&mut engine, &mut world, &entry.item, None, &state.settings, &rates()).unwrap();
            }
        }
        storm.free = 90;
        let mut w = Worker::new(shared, storm);
        w.leagues.at = None;
        let answers = hold(&mut w);
        let mut luck = Luck(seed);
        w.drain();
        while !answers.borrow().is_empty() {
            let count = answers.borrow().len();
            let answer = answers.borrow_mut().swap_remove(luck.below(count));
            answer();
            w.drain();
        }
        assert!(w.statuses().iter().all(|s| *s == Status::Done));
        together += w.market.world.searches;
        one_by_one += world.searches;
    }
    // Now and then the order alone makes a difference of one.
    assert!(together <= one_by_one + one_by_one / 20, "{together} together, {one_by_one} one by one");
}
