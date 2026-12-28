//! The order of the queue, limits, failures, and what the player changes in the meantime.

use super::*;
use pricing::CACHE_TIME;
use trade::unix_now;

#[test]
fn stones_are_priced_newest_first() {
    let mut w = worker(vec![], &["A", "B"]);
    assert!(matches!(w.next(), Ok(Task::Rates(_))));
    assert!(matches!(w.next(), Ok(Task::Price(2))));
    let mut w = worker(vec![], &["A", "B"]);
    assert_eq!(w.drain(), None);
    assert_eq!(w.statuses(), [Status::Done, Status::Done]);
    assert_eq!(w.market.searches.len(), 1); // the stones are alike
    let state = w.shared.lock();
    assert_eq!(state.total(), (2, 20.0));
    assert!(state.rates.as_ref().unwrap().is_complete());
    assert!(state.entries.iter().all(|e| e.has_answer() && !e.is_answer_seen()), "the answers have only just come");
}

#[test]
fn waiting_for_the_limit_does_not_block_the_queue() {
    let mut w = worker(vec![], &["A"]);
    w.drain();
    // One waystone needs a search, and what the other one needs is known.
    let until = Instant::now() + Duration::from_secs(100);
    w.market.errors.push_back(TradeError::Limited(until));
    assert!(w.shared.lock().add(&text("B")) && w.shared.lock().add(&text("C").replace("15", "16")));
    assert_eq!(w.drain(), Some(until));
    assert_eq!(w.statuses(), [Status::Pending, Status::Done, Status::Done]);
    assert_eq!(w.shared.lock().waiting_until, Some(until));
    // Nobody asks again before that.
    let searches = w.market.searches.len();
    assert_eq!((w.drain(), w.market.searches.len()), (Some(until), searches));
    w.stop_waiting();
    assert_eq!(w.drain(), None);
    assert_eq!(w.statuses(), [Status::Done, Status::Done, Status::Done]);
    assert_eq!(w.shared.lock().waiting_until, None);
}

#[test]
fn temporary_failures_are_retried_a_few_times() {
    let mut w = worker(vec![TradeError::Temporary("no connection".into()); MAX_ATTEMPTS], &["A"]);
    for attempt in 1..=MAX_ATTEMPTS {
        let wait = w.drain();
        let expected = if attempt < MAX_ATTEMPTS { Status::Pending } else { Status::Failed("no connection".into()) };
        assert_eq!((w.statuses(), wait.is_some()), (vec![expected], attempt < MAX_ATTEMPTS));
        // After the last attempt nothing is being tried any more.
        assert_eq!(w.shared.lock().trade_problem.is_some(), attempt < MAX_ATTEMPTS);
        w.stop_waiting();
    }
    w.shared.lock().reprice();
    w.drain();
    assert_eq!(w.statuses(), [Status::Done]);
    assert!(w.shared.lock().trade_problem.is_none());
}

#[test]
fn an_item_added_after_that_is_tried_at_once() {
    let mut w = worker(vec![TradeError::Temporary("no connection".into()); MAX_ATTEMPTS + 1], &["A"]);
    for pause in &RETRY_PAUSES[..MAX_ATTEMPTS - 1] {
        let wait = w.drain().unwrap() - Instant::now();
        assert_eq!(wait.as_secs() + 1, *pause);
        w.stop_waiting();
    }
    // The last pause is a minute long, and the panel would call it the limit of trade.
    assert_eq!(w.drain(), None);
    assert_eq!((w.statuses(), w.market.searches.len()), (vec![Status::Failed("no connection".into())], MAX_ATTEMPTS));
    assert!(w.shared.lock().add(&text("B")));
    let wait = w.drain().unwrap() - Instant::now();
    assert_eq!((w.market.searches.len(), wait.as_secs() + 1), (MAX_ATTEMPTS + 1, RETRY_PAUSES[0]));
    assert!(w.shared.lock().is_stuck());
}

#[test]
fn a_rejected_retry_ends_the_retries() {
    let errors = vec![TradeError::Temporary("no connection".into()), TradeError::Rejected("trade answered 400".into())];
    let mut w = worker(errors, &["A"]);
    w.drain();
    assert!(w.shared.lock().trade_problem.is_some());
    w.stop_waiting();
    w.drain();
    assert_eq!(w.statuses(), [Status::Failed("trade answered 400".into())]);
    assert!(w.shared.lock().trade_problem.is_none());
}

#[test]
fn repeated_refusals_stop_the_queue() {
    let refused = || TradeError::Rejected("trade answered 400".into());
    let mut w = worker(vec![refused()], &["A", "B", "C"]);
    w.drain();
    assert_eq!(w.statuses(), [Status::Failed("trade answered 400".into()), Status::Done, Status::Done]);
    let mut w = worker(vec![refused(), refused()], &["A", "B", "C"]);
    w.drain();
    assert_eq!(w.market.searches.len(), 2);
    assert!(w.statuses().iter().all(|s| matches!(s, Status::Failed(_))));
    assert!(w.shared.lock().entries.iter().all(|e| !e.is_answer_seen()), "nobody could see that yet");
}

#[test]
fn refusals_in_another_league_do_not_stop_the_queue() {
    let unknown = || TradeError::Rejected("Unknown league".into());
    let forbidden = || TradeError::Refused("trade answered 403".into());
    // One of them comes before the league is corrected, and one after that.
    for (errors, stops) in [([unknown(), unknown()], false), ([forbidden(), forbidden()], true)] {
        let mut w = worker(errors.into(), &[]);
        tiers(1..4).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
        let answers = hold(&mut w);
        w.drain();
        answers.take().into_iter().for_each(|answer| answer());
        w.drain();
        assert_eq!(answers.borrow().len(), 1);
        let league = Settings { league: "Other".into(), ..w.shared.lock().settings.clone() };
        w.shared.lock().apply_settings(league);
        w.run = Box::new(|job| job());
        w.drain();
        answers.take().into_iter().for_each(|answer| answer());
        w.drain();
        let failed = w.statuses().iter().all(|s| matches!(s, Status::Failed(_)));
        assert_eq!((failed, w.statuses().iter().all(|s| *s == Status::Done)), (stops, !stops));
    }
}

#[test]
fn an_answer_from_the_cache_does_not_look_new() {
    let mut w = worker(vec![], &["A"]);
    w.drain();
    let shared = w.shared.clone();
    let found = shared.lock().entries[0].priced_at;
    shared.lock().search_again(1, None);
    w.drain();
    assert_eq!((w.market.searches.len(), shared.lock().entries[0].priced_at), (1, found));
    // A price this fresh is not asked for again, and an old one is, whatever the others are like.
    shared.lock().reprice();
    assert_eq!(w.statuses(), [Status::Done]);
    shared.lock().add(&text("B"));
    w.drain();
    shared.lock().entries[0].status = Status::Failed("trade answered 400".into());
    shared.lock().entries[1].priced_at = Some(unix_now() - CACHE_TIME.as_secs() as i64);
    shared.lock().reprice();
    assert_eq!(w.statuses(), [Status::Pending, Status::Pending]);
}

#[test]
fn an_item_changed_during_its_search_is_priced_with_the_new_limits() {
    let mut w = worker(vec![], &["A"]);
    let answers = hold(&mut w);
    w.drain();
    let any = Some(Vec::new());
    w.shared.lock().search_again(1, any.clone());
    w.run = Box::new(|job| job());
    answers.take().into_iter().for_each(|answer| answer());
    w.drain();
    let state = w.shared.lock();
    let result = state.entries[0].result.as_ref().unwrap();
    assert_eq!((&state.entries[0].status, Some(&result.spec.limits)), (&Status::Done, any.as_ref()));
    assert!(!state.entries[0].is_outdated());
}

#[test]
fn an_answer_for_a_removed_item_is_there_when_it_comes_back() {
    let mut w = worker(vec![], &["A"]);
    let answers = hold(&mut w);
    w.drain();
    // The item is gone just before it would have been looked at.
    let shared = w.shared.clone();
    answers.take().into_iter().for_each(|answer| answer());
    let task = w.next().ok().unwrap();
    shared.lock().remove(1);
    w.perform(task);
    assert_eq!((w.drain(), answers.borrow().len()), (None, 0));
    shared.lock().undo();
    w.run = Box::new(|job| job());
    w.drain();
    assert_eq!((w.statuses(), w.market.searches.len(), w.market.fetches), (vec![Status::Done], 1, 1));
}

#[test]
fn an_interrupted_search_keeps_the_previous_price() {
    let mut w = worker(vec![], &["A"]);
    w.drain();
    let limited = |w: &mut Worker<Script>| {
        let until = Instant::now() + Duration::from_secs(60);
        w.market.errors = [TradeError::Limited(until)].into();
        assert_eq!(w.drain(), Some(until));
    };
    let any = Some(vec![(Measure::Property(0), 95)]);
    w.shared.lock().search_again(1, any);
    limited(&mut w);
    assert_eq!((w.statuses(), w.shared.lock().entries[0].price_ex()), (vec![Status::Pending], Some(10.0)));
}

#[test]
fn half_of_an_answer_is_better_than_none() {
    let mut w = worker(vec![], &["A"]);
    w.market.found = Some(2);
    let answers = hold(&mut w);
    w.drain();
    // Two listings are too few, but nobody can search for more now.
    let until = Instant::now() + Duration::from_secs(60);
    w.market.errors = [TradeError::Limited(until)].into();
    for _ in 0..2 {
        answers.take().into_iter().for_each(|answer| answer());
        w.drain();
    }
    let state = w.shared.lock();
    assert_eq!((w.market.searches.len(), state.waiting_until), (2, Some(until)));
    assert_eq!((&state.entries[0].status, state.entries[0].price_ex()), (&Status::Pending, Some(10.0)));
}

#[test]
fn changed_conditions_mark_prices_outdated() {
    let mut w = worker(vec![], &["A", "B"]);
    w.drain();
    let shared = w.shared.clone();
    let mut s = shared.lock();
    let undercut = Settings { undercut: 20, ..s.settings.clone() };
    s.apply_settings(undercut);
    assert_eq!(s.entries[0].price_ex(), Some(8.0)); // at once and without a search
    assert!(!s.entries[0].is_outdated());

    // These stones have no Item Rarity, so nothing changes for them.
    let other = Settings { compare_by: vec!["pack".into()], ..s.settings.clone() };
    s.apply_settings(other);
    assert!(!s.entries[0].is_outdated());

    let loose = Settings { similarity: 70, ..s.settings.clone() };
    s.apply_settings(loose);
    assert!(s.entries[0].is_outdated() && s.entries[0].status == Status::Done);
    s.add(&text("A"));
    assert_eq!((&s.entries[0].status, &s.entries[1].status), (&Status::Done, &Status::Pending));
    s.reprice();
    assert!(s.entries.iter().all(|e| e.status == Status::Pending && e.result.is_some()));

    let league = Settings { league: "Other".into(), ..s.settings.clone() };
    s.apply_settings(league);
    assert!(s.rates.is_none() && s.entries.iter().all(|e| e.result.is_none()));
    drop(s);
    w.drain();
    let s = shared.lock();
    assert!(s.entries.iter().all(|e| e.status == Status::Done && !e.is_outdated()));
}

#[test]
fn stones_brought_back_follow_the_new_settings() {
    let mut w = worker(vec![], &["A"]);
    w.drain();
    let shared = w.shared.clone();
    let mut s = shared.lock();
    s.clear();
    let undercut = Settings { undercut: 20, ..s.settings.clone() };
    s.apply_settings(undercut);
    s.undo();
    assert_eq!(s.entries[0].price_ex(), Some(8.0));
    s.clear();
    let league = Settings { league: "Other".into(), ..s.settings.clone() };
    s.apply_settings(league);
    s.undo();
    assert!(s.entries[0].is_queued() && s.entries[0].result.is_none());
}

/// Whoever shows the state looks at it again after every change.
#[test]
fn looking_for_something_to_do_changes_nothing() {
    let until = Instant::now() + Duration::from_secs(100);
    let mut w = worker(vec![TradeError::Limited(until)], &["A"]);
    assert_eq!(w.drain(), Some(until));
    let before = w.shared.revision();
    assert!(matches!(w.next(), Err(Some(at)) if at == until));
    assert_eq!(w.shared.revision(), before);
}

#[test]
fn an_address_that_is_free_already_is_not_asked_over_and_over_again() {
    let now = Instant::now();
    let mut w = worker(vec![TradeError::Limited(now)], &["A"]);
    assert!(w.drain().is_some_and(|at| at > now));
    assert_eq!(w.market.searches.len(), 1);
}

#[test]
fn a_good_answer_ends_the_row_of_refusals() {
    let mut w = worker(vec![], &[]);
    for tiers in [tiers(1..3), tiers(3..5)] {
        w.market.errors = [TradeError::Rejected("trade answered 400".into())].into();
        tiers.iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
        w.drain();
        assert_eq!(w.statuses()[..2], [Status::Failed("trade answered 400".into()), Status::Done]);
    }
}

#[test]
fn the_newest_item_comes_before_what_has_been_started() {
    let mut w = worker(vec![], &["A"]);
    let answers = hold(&mut w);
    w.drain();
    assert!(w.shared.lock().add(&text("B").replace("15", "16")));
    answers.take().into_iter().for_each(|answer| answer());
    assert!(matches!(w.next(), Ok(Task::Price(2))));
}

/// Two listings are too few, so a wider search follows, and then nobody can send it or it fails.
#[test]
fn half_of_an_answer_follows_the_settings_and_replaces_no_price() {
    let mut w = worker(vec![], &["A"]);
    w.market.found = Some(2);
    let answers = hold(&mut w);
    for _ in 0..2 {
        w.drain();
        answers.take().into_iter().for_each(|answer| answer());
    }
    w.market.errors = [TradeError::Temporary("no connection".into())].into();
    w.drain();
    let shared = w.shared.clone();
    let change = |change: fn(&mut Settings)| {
        let mut settings = shared.lock().settings.clone();
        change(&mut settings);
        shared.lock().apply_settings(settings);
    };
    change(|s| s.undercut = 20);
    answers.take().into_iter().for_each(|answer| answer());
    w.drain();
    assert_eq!((w.market.searches.len(), shared.lock().entries[0].price_ex()), (2, Some(8.0)));

    // Now there is a price, and only a whole answer is better than that.
    w.stop_waiting();
    w.drain();
    answers.take().into_iter().for_each(|answer| answer());
    w.drain();
    answers.take().into_iter().for_each(|answer| answer());
    w.drain();
    let before = shared.lock().entries[0].priced_at;
    change(|s| s.similarity = 70);
    shared.lock().reprice();
    w.market.errors.clear();
    w.drain();
    w.market.errors = [TradeError::Limited(Instant::now() + Duration::from_secs(60))].into();
    for _ in 0..2 {
        answers.take().into_iter().for_each(|answer| answer());
        w.drain();
    }
    assert!(w.market.errors.is_empty() && shared.lock().entries[0].is_outdated());
    assert_eq!(shared.lock().entries[0].priced_at, before);
}

#[test]
fn a_press_during_a_long_pause_is_tried_at_once() {
    let failure = TradeError::Temporary("no connection".into());
    let mut w = worker(vec![failure; RETRY_PAUSES.len() + 1], &[]);
    tiers(1..3).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    let pause = |w: &mut Worker<Script>| (w.drain().unwrap() - Instant::now()).as_secs() + 1;
    for expected in RETRY_PAUSES {
        w.stop_waiting();
        assert_eq!(pause(&mut w), expected);
    }
    // The connection may be back, and the player knows that better.
    assert!(w.shared.lock().add(&text("New")));
    assert_eq!((pause(&mut w), w.market.searches.len()), (RETRY_PAUSES[0], RETRY_PAUSES.len()));
    // It is not, so nothing more is tried until the next press.
    w.stop_waiting();
    assert_eq!((pause(&mut w), w.market.searches.len()), (60, RETRY_PAUSES.len() + 1));
}

/// A rare item is not picked in the list, because it has a popup, but the player waits for it all the same.
#[test]
fn a_click_during_a_long_pause_is_tried_at_once_too() {
    let failure = TradeError::Temporary("no connection".into());
    let mut w = worker(vec![failure; RETRY_PAUSES.len() + 2], &[]);
    tiers(1..3).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    let pause = |w: &mut Worker<Script>| (w.drain().unwrap() - Instant::now()).as_secs() + 1;
    for _ in RETRY_PAUSES {
        w.stop_waiting();
        pause(&mut w);
    }
    let shared = w.shared.clone();
    let picks = shared.lock().picks;
    assert!(shared.lock().add(item::testing::BOOTS));
    assert_eq!(pause(&mut w), RETRY_PAUSES[0], "whoever presses the key may know that the connection is back");
    w.stop_waiting();
    assert_eq!(pause(&mut w), 60);
    shared.lock().search_again(3, Some(Vec::new()));
    assert_eq!((pause(&mut w), shared.lock().picks), (RETRY_PAUSES[0], picks), "and the list does not scroll");
}

/// Everything is priced again, and the player presses the key on the oldest item.
#[test]
fn what_the_player_waits_for_comes_before_what_is_priced_again() {
    let mut w = worker(vec![], &[]);
    let stones = tiers(1..9);
    stones.iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    w.shared.lock().entries.iter_mut().for_each(|e| e.status = Status::Failed("no connection".into()));
    w.shared.lock().reprice();
    assert!(w.shared.lock().add(&stones[0]));
    // One search at a time, and there is room in the long limits.
    (w.market.free_searches, w.market.long_limits) = (Some(1), Some((100, Instant::now())));
    let answers = hold(&mut w);
    w.drain();
    while !answers.borrow().is_empty() {
        answers.take().into_iter().for_each(|answer| answer());
        w.drain();
    }
    let tier = |query: &Value| query["query"]["filters"]["map_filters"]["filters"]["map_tier"]["min"].as_i64().unwrap();
    assert_eq!(w.market.searches.iter().map(tier).collect::<Vec<_>>(), [1, 8, 7, 6, 5, 4, 3, 2]);
}

/// Everything in a long list is asked for again, and the player goes on looting.
#[test]
fn what_is_priced_again_leaves_searches_for_the_next_item() {
    let mut w = worker(vec![], &["first"]);
    w.drain();
    let stones = tiers(1..5);
    stones.iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    w.shared.lock().entries[..4].iter_mut().for_each(|e| e.status = Status::Failed("no connection".into()));
    w.shared.lock().reprice();
    let done = |w: &Worker<Script>| w.statuses().iter().filter(|s| **s == Status::Done).count();
    let until = Instant::now() + Duration::from_secs(200);
    w.market.long_limits = Some((3, until));
    assert_eq!((w.drain(), done(&w)), (Some(until), 1));
    assert_eq!(w.shared.lock().waiting_until, Some(until), "the panel counts down");
    let revision = w.shared.revision();
    assert_eq!((w.drain(), w.shared.revision()), (Some(until), revision));

    // What the player copies now does not have to wait, and neither does what they press the key on again.
    for (stone, priced) in [(&text("New").replace("15", "16"), 2), (&stones[1], 3)] {
        assert!(w.shared.lock().add(stone));
        assert_eq!((w.drain(), done(&w)), (Some(until), priced));
    }
    // In the shortest limit there is room again in a few seconds, so nothing is left free there.
    (w.market.free_searches, w.market.long_limits) = (Some(1), Some((4, until)));
    w.stop_waiting();
    assert_eq!((w.drain(), done(&w)), (None, 6));
}

#[test]
fn an_answer_is_shown_once_however_many_wait() {
    let mut w = worker(vec![], &["first"]);
    w.drain();
    tiers(1..15).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    let answers = hold(&mut w);
    w.drain();
    let (told, shown) = std::sync::mpsc::channel();
    w.shared.watch(move || told.send(()).unwrap());
    while !answers.borrow().is_empty() {
        let answer = answers.borrow_mut().remove(0);
        answer();
        w.drain();
        assert_eq!(shown.try_iter().count(), 1);
    }
    assert!(w.statuses().iter().all(|s| *s == Status::Done));
    w.drain();
    assert_eq!(shown.try_iter().count(), 0, "nothing has changed since then");
}
