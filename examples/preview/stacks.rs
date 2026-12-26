//! Stacks of what is exchanged in the game, with made-up trades.

use app::{Shared, Status};
use pricing::{Conditions, PriceResult, Stack};
use std::sync::Arc;
use trade::{unix_now, Goods, History, Rates, Traded};

/// The class, the name and how many there are; what was paid for one in Exalted Orbs, Divine Orbs and Chaos Orbs, and
/// how many were exchanged for each of them.
type Example = (&'static str, &'static str, u32, [(f64, f64); 3]);

const STACKS: [Example; 6] = [
    ("Stackable Currency", "Chaos Orb", 340, [(10.7, 8120.0), (0.0364, 21400.0), (0.0, 0.0)]),
    ("Omen", "Omen of Dextral Exaltation", 3, [(1190.0, 14.0), (4.1, 212.0), (108.0, 35.0)]),
    ("Stackable Currency", "Orb of Alchemy", 48, [(0.4, 5300.0), (0.0, 0.0), (0.036, 1260.0)]),
    ("Stackable Currency", "Glassblower's Bauble", 7, [(0.06, 3.0), (0.0, 0.0), (0.0, 0.0)]),
    ("Stackable Currency", "Divine Orb", 1, [(294.0, 30200.0), (0.0, 0.0), (27.5, 21400.0)]),
    ("Omen", "Omen of Gambling", 2, [(0.0, 0.0); 3]),
];

/// The same trades in every hour of the last days, only that everything was a little cheaper before.
fn past(league: &str, rates: &Rates) -> History {
    let mut history = History::new(league);
    let hours: Vec<i64> = history.missing(unix_now()).collect();
    for (ago, hour) in (1..).zip(hours) {
        let ago = ago as f64;
        let part = 0.98 - 0.0075 * ago + 0.035 * (ago / 2.3).sin() + 0.025 * (ago / 0.9).cos();
        let mut goods = Goods::default();
        for (class, name, count, paid) in &STACKS {
            let item = item::parse(&text(class, name, *count)).unwrap();
            goods.add(
                item.good().unwrap().place,
                Traded::fixed(paid.map(|(_, amount)| amount), paid.map(|(price, amount)| price * amount * part)),
            );
        }
        history.add(hour, *rates, goods, unix_now());
    }
    history
}

fn text(class: &str, name: &str, count: u32) -> String {
    format!("Item Class: {class}\nRarity: Currency\n{name}\n--------\nStack Size: {count}/40\n")
}

pub(super) fn fill_stacks(shared: &Shared, rates: &Rates) {
    let mut state = shared.lock();
    let settings = state.settings.clone();
    for (class, name, count, paid) in STACKS.iter().rev() {
        assert!(state.add(&text(class, name, *count)), "{name}");
        let given = paid.map(|(_, amount)| amount);
        let got = paid.map(|(price, amount)| price * amount);
        let traded = Traded::fixed(given, got);
        let entry = state.entries.first_mut().unwrap();
        let result = PriceResult::exchanged(
            &entry.item,
            Stack { count: *count, traded, hours: 1, ..Stack::default() },
            rates,
            &settings,
            unix_now(),
        );
        let conditions = Conditions::new(&entry.item, None, &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
    }
    state.selected = state.entries.get(1).map(|entry| entry.id);
    let history = past(&settings.league, rates);
    state.learn_history(Arc::new(history));
}
