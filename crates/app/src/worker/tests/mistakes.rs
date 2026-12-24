//! What is left working when there is a mistake in this program.

use super::*;
use std::sync::Once;

/// Without the message about a panic on purpose. The hook belongs to all tests together, and they run at the same time:
/// whoever takes it away and puts it back may take the messages of the others with it. So it is changed only once.
fn quietly<R>(run: impl FnOnce() -> R) -> R {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let usual = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            if panic.payload().downcast_ref() != Some(&"on purpose") {
                usual(panic);
            }
        }));
    });
    run()
}

fn failed() -> Status {
    Status::Failed("internal error".into())
}

#[test]
fn an_answer_is_brought_even_if_its_thread_panics() {
    let w = worker(vec![], &[]);
    quietly(|| w.send(Box::new(|| panic!("on purpose")), News::Leagues));
    assert!(matches!(&w.shared.lock().news[..], [_, News::Leagues(Err(TradeError::Rejected(_)))]));
}

#[test]
fn a_mistake_about_one_item_does_not_stop_the_others() {
    let mut w = worker(vec![], &[]);
    tiers(14..17).iter().for_each(|stone| assert!(w.shared.lock().add(stone)));
    w.market.mistakes = 1;
    assert_eq!(quietly(|| w.drain()), None);
    assert_eq!(w.statuses(), [failed(), Status::Done, Status::Done]);
}

#[test]
fn after_a_mistake_elsewhere_everything_starts_over() {
    let mut w = worker(vec![], &["A"]);
    let answers = hold(&mut w);
    w.drain();
    assert_eq!((w.statuses(), w.market.searches.len()), (vec![Status::Working], 1));
    let late = answers.take();
    w.shared.lock().trade_problem = Some("no connection".into());
    w.start_over();
    w.drain();
    assert_eq!(w.shared.lock().trade_problem, None, "nothing is being tried any more");
    answers.take().into_iter().for_each(|answer| answer()); // the leagues come first
    w.drain();
    assert_eq!((w.statuses(), w.market.searches.len()), (vec![failed()], 1), "nothing is tried again by itself");

    w.shared.lock().reprice();
    w.drain();
    late.into_iter().for_each(|answer| answer());
    w.drain();
    assert_eq!((w.market.searches.len(), w.market.fetches), (2, 0), "an answer to a forgotten question");
    w.run = Box::new(|job| job());
    answers.take().into_iter().for_each(|answer| answer());
    w.drain();
    assert_eq!((w.statuses(), w.market.fetches), (vec![Status::Done], 1));
}

#[test]
fn pictures_that_make_a_mistake_are_asked_for_again() {
    let mut w = worker(vec![], &[]);
    w.market.icons = true;
    assert!(matches!(w.next(), Ok(Task::Icons(_))));
    quietly(|| w.perform(Task::Icons(Box::new(|_| panic!("on purpose")))));
    let wait = w.drain().unwrap() - Instant::now();
    assert_eq!(wait.as_secs() + 1, ICON_PAUSES[0]);
}
