//! Several requests at the same time.

use super::*;
use pricing::MOST_STEPS;

/// Waystones with this much Pack Size and nothing else to compare. The searches for one may be enough for another.
fn packs<const N: usize>(packs: [u32; N]) -> [String; N] {
    packs.map(|pack| text(&format!("Pack {pack}")).replace("15", "14").replace("+20%", &format!("+{pack}%")))
}

/// A worker that already knows that trade works, and what is on its way when it has nothing else to do.
fn busy(stones: &[String]) -> (Worker<Script>, OnTheirWay) {
    let mut w = worker(vec![], &["first"]);
    w.drain();
    w.market.searches.clear();
    stones.iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    let answers = hold(&mut w);
    w.drain();
    (w, answers)
}

fn answer_all(w: &mut Worker<Script>, answers: &OnTheirWay) {
    w.drain();
    while !answers.borrow().is_empty() {
        answers.take().into_iter().for_each(|answer| answer());
        w.drain();
    }
}

#[test]
fn different_items_are_searched_for_at_the_same_time() {
    let (mut w, answers) = busy(&tiers(1..5));
    assert_eq!((answers.borrow().len(), w.market.searches.len()), (4, 4));
    let working = |w: &Worker<Script>| w.statuses().iter().filter(|s| **s == Status::Working).count();
    assert_eq!(working(&w), 4);
    // The answers may come in any order.
    let mut first = answers.take();
    first.remove(2)();
    w.drain();
    assert_eq!((answers.borrow().len(), w.market.fetches), (1, 2), "its listings follow at once");
    answer_all(&mut w, &answers);
    first.into_iter().for_each(|answer| answer());
    answer_all(&mut w, &answers);
    assert!(w.statuses().iter().all(|s| *s == Status::Done));
    assert_eq!(w.market.searches.len(), 4);
}

#[test]
fn there_are_never_too_many_requests_at_once() {
    let (mut w, answers) = busy(&tiers(1..13));
    assert_eq!(answers.borrow().len(), MOST_AT_ONCE);
    let mut answered = 0;
    while !answers.borrow().is_empty() {
        let next = answers.borrow_mut().remove(0);
        next();
        answered += 1;
        w.drain();
        assert!(answers.borrow().len() <= MOST_AT_ONCE);
    }
    assert!(w.statuses().iter().all(|s| *s == Status::Done));
    assert_eq!((w.market.searches.len(), answered), (12, 24));
}

#[test]
fn the_same_search_is_sent_once() {
    let alike = ["B", "C", "D"].map(|name| text(name).replace("15", "14"));
    let (mut w, answers) = busy(&alike);
    assert_eq!((answers.borrow().len(), w.statuses()[..3].to_vec()), (1, vec![Status::Working; 3]));
    answer_all(&mut w, &answers);
    assert_eq!((w.market.searches.len(), w.market.fetches), (1, 2));
}

/// The better waystone needs a strict search first and may find enough with a wider one, which would do for
/// the other waystone too.
#[test]
fn a_search_is_not_spent_on_what_another_item_may_find() {
    for (free, together) in [(Some(MOST_STEPS), 1), (None, 2)] {
        let mut w = worker(vec![], &["first"]);
        w.drain();
        w.market.searches.clear();
        w.market.free_searches = free;
        packs([20, 24]).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
        let answers = hold(&mut w);
        w.drain();
        assert_eq!(w.market.searches.len(), together, "{free:?}");
        answer_all(&mut w, &answers);
        assert_eq!(w.statuses(), [Status::Done, Status::Done, Status::Done]);
    }
}

#[test]
fn the_newest_item_does_not_wait_for_what_another_one_may_find() {
    let (mut w, answers) = busy(&packs([24]));
    w.market.free_searches = Some(MOST_STEPS);
    let [newest] = packs([20]);
    assert!(w.shared.lock().add(&newest));
    w.drain();
    assert_eq!(w.market.searches.len(), 2);
    answer_all(&mut w, &answers);
    assert!(w.statuses().iter().all(|s| *s == Status::Done));
}

#[test]
fn the_last_free_searches_are_kept_for_the_newest_item() {
    let (mut w, answers) = busy(&[]);
    // It may need so many more after the first one.
    w.market.free_searches = Some(MOST_STEPS - 1);
    tiers(1..4).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    w.drain();
    assert_eq!(w.statuses()[..3], [Status::Working, Status::Pending, Status::Pending]);
    answer_all(&mut w, &answers);
    assert!(w.statuses().iter().all(|s| *s == Status::Done));
}

#[test]
fn nobody_waits_for_an_item_that_is_gone() {
    let (mut w, answers) = busy(&[]);
    w.market.found = Some(2);
    packs([20, 24]).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    w.drain();
    assert_eq!(answers.borrow().len(), 2);
    // Both find too little, and the next search for the first one may be enough for the second one too.
    let until = Instant::now() + Duration::from_secs(60);
    (w.market.free_searches, w.market.errors) = (Some(1), [TradeError::Limited(until)].into());
    answer_all(&mut w, &answers);
    assert_eq!((w.market.searches.len(), w.shared.lock().waiting_until), (3, Some(until)));
    // But it has to wait, and then it is not needed any more.
    w.shared.lock().remove(2);
    w.stop_waiting();
    answer_all(&mut w, &answers);
    assert_eq!(w.statuses(), [Status::Done, Status::Done]);
}

#[test]
fn one_request_is_enough_to_see_whether_trade_works() {
    let stones = tiers(1..5);
    let names: Vec<&str> = Vec::new();
    let mut w = worker(vec![TradeError::Temporary("no connection".into())], &names);
    stones.iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    w.drain();
    assert_eq!(w.market.searches.len(), 1);
    w.stop_waiting();
    let answers = hold(&mut w);
    w.drain();
    assert_eq!(w.market.searches.len(), 2, "and so after every failure");
    answer_all(&mut w, &answers);
    assert!(w.statuses().iter().all(|s| *s == Status::Done));
}

#[test]
fn requests_that_fail_together_are_one_failure() {
    let (mut w, answers) = busy(&[]);
    w.market.errors = vec![TradeError::Temporary("no connection".into()); 4].into();
    tiers(1..5).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    w.drain();
    answers.take().into_iter().for_each(|answer| answer());
    let wait = w.drain().unwrap() - Instant::now();
    assert_eq!(wait.as_secs() + 1, RETRY_PAUSES[0]);
    assert_eq!(w.shared.lock().entries.iter().map(|e| e.attempts).collect::<Vec<_>>(), [1, 1, 1, 1, 0]);

    // The same is true for refused requests, and only the next one is the second in a row.
    let refused = || TradeError::Refused("trade answered 403".into());
    let (mut w, answers) = busy(&[]);
    w.market.errors = vec![refused(); 4].into();
    tiers(1..7).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    w.drain();
    let mut sent = answers.take();
    assert_eq!(sent.len(), 6);
    sent.drain(..3).for_each(|answer| answer());
    w.drain();
    assert_eq!(w.statuses()[..6].iter().filter(|s| matches!(s, Status::Failed(_))).count(), 3);
    assert!(answers.borrow().is_empty(), "nothing is sent until the others are back");
    sent.into_iter().for_each(|answer| answer());
    answer_all(&mut w, &answers);
    let failed = w.statuses().iter().filter(|s| matches!(s, Status::Failed(_))).count();
    assert_eq!((failed, w.market.searches.len()), (4, 6));
}

/// It was on its way when another one failed. The others have worked since then, and nobody needs it any more.
#[test]
fn a_late_failure_is_not_shown_for_ever() {
    let temporary = || TradeError::Temporary("no connection".into());
    for first in [temporary(), TradeError::Rejected("trade answered 400".into())] {
        let (mut w, answers) = busy(&[]);
        w.market.errors = [first, temporary()].into();
        tiers(1..4).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
        w.drain();
        let mut sent = answers.take();
        let late = sent.remove(1);
        sent.into_iter().for_each(|answer| answer());
        w.drain();
        w.stop_waiting();
        answer_all(&mut w, &answers);
        w.shared.lock().clear();
        late();
        w.drain();
        assert_eq!(w.shared.lock().trade_problem, None);
    }
}

#[test]
fn a_limit_is_looked_at_again_after_every_answer() {
    let until = Instant::now() + Duration::from_secs(60);
    let (mut w, answers) = busy(&tiers(1..2));
    w.market.errors = [TradeError::Limited(until)].into();
    assert!(w.shared.lock().add(&text("A").replace("15", "9")));
    assert_eq!(w.drain(), Some(until));
    assert_eq!(w.shared.lock().waiting_until, None, "something is on its way");
    assert_eq!(w.statuses()[0], Status::Pending);
    // The first answer was a search, so it may tell that there is room for one more.
    answers.take().into_iter().for_each(|answer| answer());
    w.drain();
    assert_eq!(w.statuses()[0], Status::Working);
    answer_all(&mut w, &answers);
    assert!(w.statuses().iter().all(|s| *s == Status::Done));
}

#[test]
fn the_room_of_a_removed_item_is_used_at_once() {
    let (mut w, answers) = busy(&tiers(1..10));
    assert_eq!(answers.borrow().len(), MOST_AT_ONCE);
    w.shared.lock().remove(10); // the newest, so the first one that was asked for
    let first = answers.borrow_mut().remove(0);
    first();
    w.drain();
    assert_eq!(answers.borrow().len(), MOST_AT_ONCE);
}

#[test]
fn an_answer_from_before_a_failure_does_not_end_the_pause() {
    let mut w = worker(vec![], &["first"]);
    w.drain();
    w.market.errors = [TradeError::Temporary("no connection".into())].into();
    tiers(1..3).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    let answers = hold(&mut w);
    w.drain();
    let answers = answers.take();
    assert_eq!(answers.len(), 2);
    for answer in answers {
        answer();
        w.drain();
    }
    assert!(w.queue.silent_until.is_some());
    assert_eq!(w.statuses()[..2], [Status::Pending, Status::Pending]);
}
