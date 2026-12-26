//! The last seven days of the exchange are read beside everything else.

use super::*;
use std::collections::HashSet;
use trade::Traded;

const OMEN: &str = "Item Class: Omen\nRarity: Currency\nOmen of Chance\n--------\nStack Size: 10/10\n";

fn place() -> usize {
    item::parse(OMEN).unwrap().good().unwrap().place
}

/// In every hour most is paid in Chaos Orbs: 20 ex for one. It costs only 15 ex in Exalted Orbs.
fn hour(_: i64) -> Past {
    let mut goods = Goods::default();
    goods.add(place(), Traded::fixed([100.0, 0.0, 200.0], [1500.0, 0.0, 400.0]));
    Ok((Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]), goods))
}

/// The same, but now more is paid in Exalted Orbs.
fn worker_with_omens() -> Worker<Script> {
    let mut w = worker(vec![], &[]);
    let mut goods = Goods::default();
    goods.add(place(), Traded::fixed([400.0, 0.0, 200.0], [6000.0, 0.0, 400.0]));
    w.market.goods = vec![Ok(goods)];
    w.market.past = Some(hour);
    w
}

fn price(w: &Worker<Script>) -> Option<f64> {
    w.shared.lock().entries[0].price_ex()
}

fn is_known(w: &Worker<Script>) -> bool {
    w.shared.lock().history().is_some()
}

#[test]
fn the_last_days_are_read_once_and_saved() {
    let mut w = worker_with_omens();
    let saved = Arc::new(Mutex::new(Vec::new()));
    let file = saved.clone();
    w.shared.save_history_with(move |text| {
        file.lock().unwrap().push(text.to_string());
        Ok(())
    });
    assert!(w.shared.lock().add(&text("A")));
    w.drain();
    assert!(w.market.past_hours.is_empty(), "a waystone needs none");
    for _ in 0..2 {
        assert!(w.shared.lock().add(OMEN));
        w.drain();
        assert_eq!((w.market.past_hours.len(), saved.lock().unwrap().len(), is_known(&w)), (42, 1, true));
    }
    assert_eq!(w.market.past_hours.iter().collect::<HashSet<_>>().len(), 42);
    // The next start has them already.
    let mut next = worker_with_omens();
    next.shared.restore_history(&saved.lock().unwrap()[0]);
    assert!(next.shared.lock().add(OMEN));
    next.drain();
    assert_eq!((next.market.past_hours.len(), is_known(&next)), (0, true));
    // Those of another league are of no use there.
    next.shared.lock().settings.league = "Hardcore".into();
    assert!(!is_known(&next));
    next.drain();
    assert_eq!((next.market.past_hours.len(), is_known(&next)), (42, true));
}

#[test]
fn no_price_waits_for_the_last_days() {
    let mut w = worker_with_omens();
    assert!(w.shared.lock().add(OMEN));
    let answers = hold(&mut w);
    w.drain();
    answers.take().into_iter().for_each(|answer| answer()); // the rates, and the first hours of the last days
    w.drain();
    let mut sent = answers.take();
    assert_eq!(sent.len(), 5, "four hours of the last days and the one for the price, which was sent first");
    sent.remove(0)();
    w.drain();
    assert_eq!((price(&w), is_known(&w)), (Some(150.0), false));
    // Then the usual currency is known, and it is another one.
    w.run = Box::new(|job| job());
    sent.into_iter().for_each(|answer| answer());
    w.drain();
    assert_eq!((price(&w), is_known(&w)), (Some(200.0), true));
}

#[test]
fn the_player_is_told_when_the_last_days_do_not_load() {
    let mut w = worker_with_omens();
    w.market.past = Some(|_| Err(TradeError::Temporary("no connection".into())));
    assert!(w.shared.lock().add(OMEN));
    for tries in 1..=3 {
        assert!(!w.shared.lock().history_failed);
        assert!(w.drain().is_some());
        assert_eq!(w.market.past_hours.len(), tries);
        w.past.skip_pause();
    }
    assert!(w.shared.lock().history_failed && price(&w) == Some(150.0));
    // An hour that cannot be read is a gap, and nobody asks for it again.
    w.market.past = Some(|began| if began % 7 == 0 { Err(TradeError::Rejected("unreadable".into())) } else { hour(began) });
    w.market.past_hours.clear();
    w.drain();
    assert!(!w.shared.lock().history_failed && is_known(&w) && w.market.past_hours.len() == 42);
}
