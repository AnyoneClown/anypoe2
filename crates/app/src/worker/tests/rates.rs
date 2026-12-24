//! The rates of the currencies: they load beside the searches and correct the prices when they come.

use super::*;
use pricing::testing::{found, listing, rates};

#[test]
fn late_rates_correct_the_prices_by_themselves() {
    let mut w = worker(vec![], &["A"]);
    w.market.no_rates = true;
    let retry = w.drain().expect("the rates are asked for again later");
    assert!(retry > Instant::now());
    assert_eq!((w.statuses(), w.shared.lock().entries[0].price_ex()), (vec![Status::Done], None));

    let searches = w.market.searches.len();
    w.market.no_rates = false;
    w.rates.skip_pause(Instant::now());
    assert_eq!(w.drain(), None);
    let state = w.shared.lock();
    assert_eq!(state.entries[0].price_ex(), Some(300.0));
    // Loosened only because the close listings had no known price.
    assert_eq!(state.entries[0].result.as_ref().unwrap().stage, 0);
    assert_eq!(w.market.searches.len(), searches);
}

#[test]
fn rates_that_load_during_a_search_correct_its_price_too() {
    let mut w = worker(vec![], &["A"]);
    (w.market.no_rates, w.market.weaker_in_exalted) = (true, true);
    let answers = hold(&mut w);
    let mut searches = 0;
    while searches < 2 {
        w.drain();
        searches = w.market.searches.len();
        if searches < 2 {
            answers.take().into_iter().for_each(|answer| answer());
        }
    }
    // The strict search has found nobody who asks for Exalted Orbs, so a wider one is on its way.
    w.market.no_rates = false;
    w.rates.skip_pause(Instant::now());
    w.drain();
    answers.take().into_iter().rev().for_each(|answer| answer());
    assert_eq!(w.drain(), None);
    let state = w.shared.lock();
    assert_eq!((state.entries[0].price_ex(), state.entries[0].result.as_ref().unwrap().stage), (Some(300.0), 0));
    assert_eq!(w.market.fetches, 1);
}

#[test]
fn late_rates_correct_what_is_brought_back_too() {
    let mut w = worker(vec![], &["A"]);
    (w.market.no_rates, w.market.weaker_in_exalted) = (true, true);
    w.drain();
    let shared = w.shared.clone();
    assert_eq!(shared.lock().entries[0].price_ex(), Some(10.0));
    assert!(shared.lock().entries[0].result.as_ref().unwrap().stage > 0);
    shared.lock().clear();
    w.market.no_rates = false;
    w.rates.skip_pause(Instant::now());
    w.drain();
    shared.lock().undo();
    assert_eq!(w.drain(), None);
    let state = shared.lock();
    assert_eq!((state.entries[0].price_ex(), state.entries[0].result.as_ref().unwrap().stage), (Some(300.0), 0));
}

#[test]
fn the_first_search_does_not_wait_for_the_rates() {
    let mut w = worker(vec![], &["A"]);
    let answers = hold(&mut w);
    w.drain();
    let [rates, search] = <[Job; 2]>::try_from(answers.take()).ok().expect("the rates and the search are on their way");
    search();
    w.drain();
    let page = answers.take().pop().unwrap();
    page();
    assert_eq!((w.drain(), w.statuses()), (None, vec![Status::Working]), "without the rates nobody can tell the price");
    assert!(answers.borrow().is_empty());
    rates();
    assert_eq!((w.drain(), w.statuses()), (None, vec![Status::Done]));
    assert_eq!((w.market.searches.len(), w.market.fetches), (1, 1));
}

#[test]
fn old_rates_are_used_until_the_new_ones_come() {
    let mut w = worker(vec![], &["A"]);
    w.drain();
    let hour = Instant::now() + Duration::from_secs(3600);
    w.shared.lock().search_again(1, None);
    let shared = w.shared.clone();
    // They are loaded only when there is something to price.
    let task = w.next_task(&mut shared.lock(), hour);
    assert!(matches!(task, Ok(Task::Rates(_))));
    let task = w.next_task(&mut shared.lock(), hour);
    assert!(matches!(task, Ok(Task::Price(_))));
    w.perform(task.ok().unwrap());
    assert_eq!(w.statuses(), [Status::Done]);
    let task = w.next_task(&mut shared.lock(), hour + Duration::from_secs(3600));
    assert!(matches!(task, Err(None)), "nobody needs them now");
}

#[test]
fn a_league_that_is_left_for_a_moment_keeps_its_rates() {
    let mut w = worker(vec![], &["A"]);
    w.drain();
    let settings = w.shared.lock().settings.clone();
    for league in ["Other", "Standard"] {
        w.shared.lock().apply_settings(Settings { league: league.into(), ..settings.clone() });
    }
    w.drain();
    assert_eq!(w.statuses(), [Status::Done]);
    assert!(w.shared.lock().rates.is_some());
}

#[test]
fn rates_of_another_league_are_dropped() {
    let mut w = worker(vec![], &[]);
    let answers = hold(&mut w);
    w.drain();
    let league = Settings { league: "Other".into(), ..w.shared.lock().settings.clone() };
    w.shared.lock().apply_settings(league);
    w.drain();
    let [old, new] = <[Job; 2]>::try_from(answers.take()).ok().unwrap();
    old();
    w.drain();
    assert!(w.shared.lock().rates.is_none() && w.rates.known("Other").is_none());
    new();
    w.drain();
    assert!(w.shared.lock().rates.is_some() && w.rates.known("Standard").is_none());
}

/// Without a connection nothing is downloaded, so it is tried again soon. What cannot be read is not.
#[test]
fn the_pauses_between_requests_for_the_rates_grow() {
    let failures = [
        (TradeError::Temporary("no connection".into()), [5, 30, 120, 300, 300]),
        (TradeError::Rejected("the exchange has sent an unreadable hour".into()), [120, 300, 900, 3600, 3600]),
        (TradeError::Refused("trade answered 403".into()), [120, 300, 900, 3600, 3600]),
    ];
    for (error, pauses) in failures {
        let mut w = worker(vec![], &[]);
        for expected in pauses {
            assert!(matches!(w.next(), Ok(Task::Rates(_))));
            w.rates.hear(&mut w.shared.lock(), "Standard", Err(error.clone()), Instant::now());
            let wait = w.drain().unwrap() - Instant::now();
            assert_eq!(wait.as_secs() + 1, expected, "{error:?}");
            w.rates.skip_pause(Instant::now());
        }
    }
}

#[test]
fn old_rates_are_kept_and_loaded_again_only_when_they_are_needed() {
    let mut w = worker(vec![], &["A"]);
    w.drain();
    let (shared, later) = (w.shared.clone(), Instant::now() + Duration::from_secs(3700));
    assert!(w.next_task(&mut shared.lock(), later).is_err(), "nothing is being priced");
    assert!(shared.lock().add(&text("B").replace("15", "16")));
    assert!(matches!(w.next_task(&mut shared.lock(), later), Ok(Task::Rates(_))));
    w.rates.hear(&mut shared.lock(), "Standard", Err(TradeError::Temporary("no connection".into())), later);
    assert!(shared.lock().rates.as_ref().is_some_and(Rates::is_complete));
}

/// The program was closed with this waystone in the list, priced from weaker ones for Divine Orbs.
fn restarted(rates: Rates) -> Worker<Script> {
    let mut state = State::default();
    state.settings.league = "Standard".into();
    assert!(state.add(&text("A")));
    state.set_rates(rates);
    let settings = state.settings.clone();
    let entry = &mut state.entries[0];
    let (result, conditions) = found(&entry.item, [listing("Ann", 2.0, "divine")], &rates, &settings, 1);
    entry.set_result(result, conditions, &settings);
    entry.set_status(Status::Done);
    let w = worker(vec![], &[]);
    assert!(w.shared.lock().restore(&state.snapshot().to_json()));
    w
}

#[test]
fn saved_rates_survive_a_failed_download() {
    let mut w = restarted(rates());
    let price = |w: &Worker<Script>| w.shared.lock().entries[0].price_ex();
    let before = price(&w);
    w.market.no_rates = true;
    assert!(w.drain().is_some(), "they are old, so they are asked for although nothing is priced");
    assert_eq!(w.shared.lock().rates, Some(rates()));
    assert!(before.is_some() && price(&w) == before);
    w.market.no_rates = false;
    w.rates.skip_pause(Instant::now());
    w.drain();
    assert_eq!(w.shared.lock().rates.unwrap().get("chaos"), Some(10.0));
    assert_eq!((w.statuses(), w.market.searches.len()), (vec![Status::Done], 0), "it is not searched for again");
}

#[test]
fn the_first_price_after_a_restart_does_not_wait_for_the_rates() {
    // Rates that only know the Exalted Orb come from an earlier failure and are no help.
    for (saved, status) in [(rates(), Status::Done), (Rates::default(), Status::Working)] {
        let mut w = restarted(saved);
        assert!(w.shared.lock().add(&text("B").replace("15", "16")));
        let answers = hold(&mut w);
        w.drain();
        let late = answers.borrow_mut().remove(0);
        for _ in 0..2 {
            answers.take().into_iter().for_each(|answer| answer());
            w.drain();
        }
        assert_eq!((w.statuses(), w.market.searches.len()), (vec![status, Status::Done], 1));
        assert!(w.rates.known("Standard").is_none());
        late();
        w.drain();
        assert_eq!(w.statuses()[0], Status::Done);
        assert_eq!(w.shared.lock().rates.unwrap().get("chaos"), Some(10.0));
    }
}
