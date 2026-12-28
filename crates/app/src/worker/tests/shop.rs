//! What the player has for sale is looked at when they ask for it, and priced after everything else.

use super::*;
use crate::shop::Check;

fn ware(name: &str, amount: f64) -> Offer {
    Offer { id: format!("id of {name}"), text: text(name), amount, currency: "exalted".into(), listed_at: Some(unix_now()), spot: None }
}

/// A worker whose player sells these waystones.
fn seller(names: &[&str]) -> Worker<Script> {
    let mut w = worker(vec![], &[]);
    w.shared.lock().settings.account = "Me#1234".into();
    w.market.wares = names.iter().map(|name| ware(name, 10.0)).collect();
    w
}

fn check(w: &mut Worker<Script>) -> Option<Instant> {
    w.shared.lock().check_shop();
    w.drain()
}

fn wares(w: &Worker<Script>) -> Vec<(String, Option<f64>)> {
    w.shared.lock().shop.wares.iter().map(|ware| (ware.entry.item.name.clone(), ware.entry.price_ex())).collect()
}

#[test]
fn a_check_finds_and_prices_what_is_for_sale() {
    let names: Vec<String> = (0..23).map(|n| format!("Stone {n}")).collect();
    let mut w = seller(&names.iter().map(String::as_str).collect::<Vec<_>>());
    check(&mut w);
    let found = wares(&w);
    assert_eq!(found.len(), 23, "page after page");
    assert!(found.iter().all(|(_, price)| *price == Some(10.0)));
    let state = w.shared.lock();
    assert_eq!((&state.shop.check, state.shop.more, state.entries.len()), (&Check::Idle, 0, 0));
    drop(state);
    // Two for the kinds, and the same stones share one search.
    assert_eq!(w.market.searches.len(), 3);
}

#[test]
fn what_is_not_there_at_the_next_check_was_sold() {
    let mut w = seller(&["A", "B", "C"]);
    check(&mut w);
    w.market.wares.remove(1);
    check(&mut w);
    let state = w.shared.lock();
    assert_eq!(state.shop.sales.iter().map(|sale| sale.item.name.as_str()).collect::<Vec<_>>(), ["B"]);
    assert_eq!(state.shop.wares.len(), 2);
}

#[test]
fn what_a_search_does_not_show_is_asked_about_by_its_number() {
    let mut w = seller(&["A", "B", "C", "D"]);
    check(&mut w);
    (w.market.hidden, _) = (2, w.market.wares.remove(3));
    check(&mut w); // shows only A, and B and C are still there
    let state = w.shared.lock();
    assert_eq!((state.shop.wares.len(), state.shop.more), (3, 2));
    assert_eq!(state.shop.sales.iter().map(|sale| sale.item.name.as_str()).collect::<Vec<_>>(), ["D"]);
}

#[test]
fn a_search_that_shows_nothing_by_mistake_sells_nothing() {
    let names: Vec<String> = (0..12).map(|n| format!("Stone {n}")).collect();
    let mut w = seller(&names.iter().map(String::as_str).collect::<Vec<_>>());
    check(&mut w);
    (w.market.hidden, w.market.hides_silently) = (12, true);
    w.market.wares.remove(11);
    check(&mut w);
    let state = w.shared.lock();
    assert_eq!((&state.shop.check, state.shop.wares.len(), state.shop.more), (&Check::Idle, 11, 0));
    assert_eq!(state.shop.sales.iter().map(|sale| sale.item.name.as_str()).collect::<Vec<_>>(), ["Stone 11"]);
}

#[test]
fn what_trade_does_not_want_to_tell_about_is_not_gone_yet() {
    let mut w = seller(&["A", "B"]);
    check(&mut w);
    w.market.wares.clear();
    w.market.page_errors = [TradeError::Rejected("trade answered 404".into())].into();
    for (left, sales) in [(2, 0), (0, 2)] {
        check(&mut w);
        let state = w.shared.lock();
        assert_eq!((&state.shop.check, state.shop.wares.len(), state.shop.sales.len()), (&Check::Idle, left, sales));
    }
}

#[test]
fn the_list_comes_before_the_shop() {
    let mut w = seller(&["A"]);
    w.market.wares[0].text = text("A").replace("15", "11");
    assert!(w.shared.lock().add(&text("Mine")));
    w.shared.lock().check_shop();
    let tier = |query: &Value| query["query"]["filters"]["map_filters"]["filters"]["map_tier"]["min"].as_i64();
    w.drain();
    assert_eq!(w.market.searches.iter().map(tier).collect::<Vec<_>>(), [Some(15), None, None, Some(11)]);
}

/// Nobody waits for one of those in the list either, but they come first all the same.
#[test]
fn the_shop_comes_after_what_is_priced_again_too() {
    let mut w = seller(&["A"]);
    check(&mut w);
    assert!(w.shared.lock().add(&text("Mine")));
    let shared = w.shared.clone();
    shared.lock().entries[0].queue_again();
    shared.lock().shop.entries().for_each(|entry| entry.queue());
    let id = shared.lock().entries[0].id;
    assert!(matches!(w.next(), Ok(Task::Price(next)) if next == id));
}

#[test]
fn the_shop_leaves_a_few_searches_for_the_next_item() {
    let mut w = seller(&["A"]);
    assert!(w.shared.lock().add(&text("Mine")));
    w.drain(); // so it is known how many searches are left
    let until = Instant::now() + Duration::from_secs(100);
    w.market.long_limits = Some((3, until));
    w.market.wares[0].text = text("A").replace("15", "11");
    assert_eq!((check(&mut w), w.market.searches.len()), (Some(until), 1), "it looks again when there are more");
    let revision = w.shared.revision();
    w.drain();
    assert_eq!(w.shared.revision(), revision, "and draws nothing in the meantime");
    // The player's item gets them at once.
    assert!(w.shared.lock().add(&text("New").replace("15", "14")));
    w.drain();
    assert_eq!((w.statuses(), w.market.searches.len()), (vec![Status::Done; 2], 2));
    w.market.long_limits = Some((4, until));
    w.drain();
    assert_eq!((wares(&w), w.market.searches.len()), (vec![("A".into(), Some(10.0))], 5));
}

/// What is missing there comes back in a few seconds.
#[test]
fn the_shop_leaves_less_of_the_shortest_limit() {
    let mut w = seller(&["A"]);
    assert!(w.shared.lock().add(&text("Mine")));
    w.drain();
    w.market.long_limits = Some((4, Instant::now()));
    for (free, searches) in [(2, 1), (3, 3)] {
        w.market.free_searches = Some(free);
        assert_eq!((check(&mut w).is_some(), w.market.searches.len()), (searches == 1, searches));
    }
}

#[test]
fn a_check_that_fails_is_told_and_forgets_nothing() {
    let mut w = seller(&["A"]);
    check(&mut w);
    w.market.errors = vec![TradeError::Refused("trade answered 403".into())].into();
    check(&mut w);
    assert_eq!(w.shared.lock().shop.check, Check::Failed("trade answered 403".into()));
    assert_eq!((wares(&w).len(), w.shared.lock().shop.sales.len()), (1, 0));
    // A failure of the connection is tried again first.
    w.market.errors = vec![TradeError::Temporary("no connection".into()); 3].into();
    assert!(check(&mut w).is_some());
    assert_eq!(w.shared.lock().shop.check, Check::Running);
    for _ in 0..2 {
        w.shop.retry_at = None;
        w.drain();
    }
    assert_eq!(w.shared.lock().shop.check, Check::Failed("no connection".into()));
}

#[test]
fn another_account_or_league_has_another_shop() {
    let mut w = seller(&["A", "B"]);
    check(&mut w);
    let mut settings = w.shared.lock().settings.clone();
    settings.account = "Other#1".into();
    w.market.wares.remove(0);
    w.shared.lock().apply_settings(settings);
    assert_eq!(wares(&w).len(), 0);
    check(&mut w);
    assert_eq!((wares(&w).len(), w.shared.lock().shop.sales.len()), (1, 0), "that was not a sale");
}

/// The first search for one shop is still on its way, and nothing can be spared for that of the other one yet.
#[test]
fn a_late_answer_about_another_shop_belongs_to_nobody() {
    let mut w = seller(&["Of me"]);
    assert!(w.shared.lock().add(&text("Mine")));
    w.drain(); // so it is known how many searches are left
    let answers = hold(&mut w);
    check(&mut w);
    let late = answers.take();
    assert_eq!(late.len(), 1);
    let settings = Settings { account: "Other#2".into(), ..w.shared.lock().settings.clone() };
    w.shared.lock().apply_settings(settings);
    w.market.wares = vec![ware("Of them", 10.0)];
    w.market.free_searches = Some(1);
    check(&mut w);
    late.into_iter().for_each(|answer| answer());
    w.run = Box::new(|job| job());
    w.drain();
    w.market.free_searches = None;
    w.drain();
    assert_eq!(wares(&w).into_iter().map(|(name, _)| name).collect::<Vec<_>>(), ["Of them"]);
}

#[test]
fn a_check_that_ends_after_the_league_was_changed_is_forgotten() {
    let mut w = seller(&["A"]);
    let answers = hold(&mut w);
    check(&mut w);
    // First the rates and the waystones with their page. The search for the tablets is the last one.
    while w.market.searches.len() < 2 {
        answers.take().into_iter().for_each(|answer| answer());
        w.drain();
    }
    let settings = Settings { league: "Other".into(), ..w.shared.lock().settings.clone() };
    w.shared.lock().apply_settings(settings);
    answers.take().into_iter().for_each(|answer| answer());
    w.run = Box::new(|job| job());
    w.drain();
    let look = |w: &Worker<Script>| {
        let shop = &w.shared.lock().shop;
        (shop.wares.len(), shop.checked_at.is_some(), shop.check.clone())
    };
    assert_eq!(look(&w), (0, false, Check::Idle));
    // The next one has nothing to do with it.
    check(&mut w);
    assert_eq!(look(&w), (1, true, Check::Idle));
}

#[test]
fn the_shop_and_the_sales_survive_a_restart() {
    let mut w = seller(&["A", "B"]);
    check(&mut w);
    w.market.wares.remove(0);
    check(&mut w);
    let saved = w.shared.lock().snapshot().to_json();
    let look = |state: &State| {
        let wares: Vec<_> = state.shop.wares.iter().map(|w| (w.offer.clone(), w.entry.price_ex(), w.entry.status.clone())).collect();
        (wares, state.shop.sales.clone(), state.shop.checked_at)
    };
    let mut next = State::default();
    next.settings = w.shared.lock().settings.clone();
    assert!(next.restore(&saved));
    assert_eq!(look(&next), look(&w.shared.lock()));
    assert!(next.add(&text("New")) && next.entries[0].id != next.shop.wares[0].entry.id);
    let mut other = State::default();
    other.settings.league = "Other".into();
    assert!(other.restore(&saved));
    assert_eq!((other.shop.wares.len(), other.shop.sales.len()), (0, 1));
}

#[test]
fn a_ware_searched_for_again_waits_for_a_spare_search_too() {
    let mut w = seller(&["A"]);
    check(&mut w);
    let id = w.shared.lock().shop.wares[0].entry.id;
    let (searches, limits) = (w.market.searches.len(), Some(vec![(Measure::Property(0), 5)]));
    w.shared.lock().search_again(id, limits.clone());
    w.market.free_searches = Some(3);
    w.drain();
    assert_eq!((w.market.searches.len(), w.shared.lock().shop.wares[0].entry.is_queued()), (searches, true));
    w.market.free_searches = None;
    w.drain();
    let state = w.shared.lock();
    let entry = &state.shop.wares[0].entry;
    assert_eq!((w.market.searches.len(), entry.is_queued(), &entry.custom), (searches + 1, false, &limits));
}
