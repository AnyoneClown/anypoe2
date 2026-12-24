//! What is exchanged in the game is priced beside the queue, and without a search.

use super::*;
use crate::worker::goods::HOUR;

const CHANCE: &str = "Metadata/Items/Currency/OmenOnChanceNotDestroy";
const RUNE: &str = "Metadata/Items/SoulCores/RuneDexterity";

fn stack(name: &str, count: u32) -> String {
    format!("Item Class: Omen\nRarity: Currency\n{name}\n--------\nStack Size: {count}/10\n")
}

/// So many were exchanged in an hour, for so many Exalted Orbs.
fn hour(values: &[(&str, f64, f64)]) -> Result<Goods, TradeError> {
    let place = |id: &str| item::good::place_of(id).unwrap();
    Ok(Goods::fixed(&values.iter().map(|(id, given, got)| (place(id), *given, *got)).collect::<Vec<_>>()))
}

fn prices(w: &Worker<Script>) -> Vec<Option<f64>> {
    w.shared.lock().entries.iter().map(|e| e.price_ex()).collect()
}

#[test]
fn a_stack_is_priced_without_a_search() {
    let mut w = worker(vec![], &[]);
    w.market.goods = vec![hour(&[(CHANCE, 10.0, 500.0), (RUNE, 100.0, 20.0)])];
    w.market.free_searches = Some(0);
    for text in [stack("Omen of Chance", 3), stack("Adept Rune", 5), stack("Divine Orb", 2)] {
        assert!(w.shared.lock().add(&text));
    }
    // Nobody has exchanged a Divine Orb here, but its rate is known.
    w.drain();
    assert_eq!(prices(&w), [Some(600.0), Some(1.0), Some(150.0)]);
    assert!(w.statuses().iter().all(|s| *s == Status::Done));
    assert!(w.market.searches.is_empty());
}

#[test]
fn what_is_exchanged_seldom_is_looked_for_in_older_hours() {
    let mut w = worker(vec![], &[]);
    let few = || hour(&[(CHANCE, 2.0, 100.0)]);
    w.market.goods = vec![few(), few(), Err(TradeError::Rejected("not there".into())), few(), few()];
    assert!(w.shared.lock().add(&stack("Omen of Chance", 1)));
    w.drain();
    assert_eq!((prices(&w), w.market.hours.len()), (vec![Some(50.0)], 4));
    assert!(w.market.hours.windows(2).all(|two| two[0] - two[1] == HOUR), "each of them is asked for once");
    // Another one of them needs nothing new, and what nobody has exchanged has no price in the end.
    assert!(w.shared.lock().add(&stack("Omen of Chance", 4)));
    w.drain();
    assert_eq!((prices(&w), w.market.hours.len()), (vec![Some(200.0), Some(50.0)], 4));
    assert!(w.shared.lock().add(&stack("Adept Rune", 4)));
    w.drain();
    assert_eq!((prices(&w)[0], w.statuses()[0].clone(), w.market.hours.len()), (None, Status::Done, 12));
}

#[test]
fn stacks_and_waystones_do_not_wait_for_each_other() {
    let mut w = worker(vec![], &["A"]);
    w.market.goods = vec![hour(&[(CHANCE, 10.0, 500.0)])];
    // The search is refused twice, so the queue stops, and that is not about the stack.
    assert!(w.shared.lock().add(&stack("Omen of Chance", 1)));
    let answers = hold(&mut w);
    w.drain();
    answers.take().into_iter().for_each(|answer| answer()); // the rates and the search
    w.drain();
    let sent = answers.take();
    assert_eq!(sent.len(), 2, "a page of listings and an hour of the exchange");
    sent.into_iter().rev().for_each(|answer| answer());
    w.drain();
    assert_eq!(prices(&w), [Some(50.0), Some(10.0)]);
}

#[test]
fn a_failure_of_the_exchange_is_tried_again_and_then_told() {
    let mut w = worker(vec![], &[]);
    let failure = || Err(TradeError::Temporary("no connection".into()));
    w.market.goods = vec![failure()];
    assert!(w.shared.lock().add(&stack("Omen of Chance", 1)));
    for tries in 1..=3 {
        let retry = w.drain();
        assert_eq!(w.market.hours.len(), tries);
        assert_eq!(retry.is_some(), tries < 3, "try {tries}");
        w.goods.skip_pause();
    }
    assert_eq!(w.statuses(), [Status::Failed("no connection".into())]);
    // The player asks for it again.
    w.market.goods = vec![hour(&[(CHANCE, 10.0, 500.0)])];
    w.shared.lock().reprice();
    w.drain();
    assert_eq!(prices(&w), [Some(50.0)]);
}

#[test]
fn waiting_for_the_exchange_does_not_draw_the_panel_all_the_time() {
    let mut w = worker(vec![], &[]);
    assert!(w.shared.lock().add(&stack("Omen of Chance", 1)));
    let answers = hold(&mut w);
    w.drain();
    answers.take().into_iter().for_each(|answer| answer());
    w.drain();
    let revision = w.shared.revision();
    for _ in 0..3 {
        w.drain();
    }
    assert_eq!(w.shared.revision(), revision);
}

#[test]
fn the_picture_of_a_stack_is_loaded_when_the_first_one_is_there() {
    let mut w = worker(vec![], &["A"]);
    (w.market.icons, w.icons.at) = (true, None);
    w.market.goods = vec![hour(&[(CHANCE, 10.0, 500.0), (RUNE, 100.0, 20.0)])];
    w.drain();
    assert!(w.market.pictures.borrow().is_empty(), "a waystone needs none");
    for text in [stack("Omen of Chance", 3), stack("Omen of Chance", 1), stack("Adept Rune", 5)] {
        assert!(w.shared.lock().add(&text));
        w.drain();
    }
    // The first one has none, and that will not change.
    assert_eq!(*w.market.pictures.borrow(), [vec!["omen-of-chance"], vec!["adept-rune", "omen-of-chance"]]);
}
