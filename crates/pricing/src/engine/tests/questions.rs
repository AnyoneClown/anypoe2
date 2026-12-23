//! What the engine asks when it is told the answers one by one.

use super::*;

/// Asks the market what is missing and passes the answer on.
fn answer(e: &mut Trader, question: Question) {
    let answer = question.ask(&mut e.market).unwrap()().unwrap();
    e.engine.learn(question, answer);
}

/// What the engine wants to know next about a waystone with these values.
fn asks(e: &mut Trader, values: Values, rates: Option<&Rates>) -> Option<Question> {
    e.engine.price(&stone(values), None, &Settings::default(), rates).unwrap_err().question
}

#[test]
fn the_first_questions_do_not_wait_for_the_rates() {
    let values = [40, 0, 0, 0, 0];
    let mut e = engine(sellers("s", 30, 20.0, values));
    for expected in ["search", "page"] {
        let question = asks(&mut e, values, None).unwrap();
        assert_eq!(if matches!(question, Question::Search { .. }) { "search" } else { "page" }, expected);
        answer(&mut e, question);
    }
    assert!(asks(&mut e, values, None).is_none(), "only the rates can tell whether this is enough");
    // A narrower search may turn out to be needless, but nobody knows it yet.
    assert!(asks(&mut e, [44, 0, 0, 0, 0], None).is_none());
    assert_eq!(price(&mut e, values).estimate.price.unwrap().amount, 20);
    assert_eq!((e.market.searches, e.market.fetches), (1, 1));
}

#[test]
fn what_is_on_its_way_is_not_asked_for_twice() {
    let mut e = engine(sellers("s", 30, 20.0, [60, 40, 0, 0, 0]));
    let (wide, narrow, other) = ([0, 20, 0, 0, 0], [40, 30, 0, 0, 0], [0, 0, 0, 30, 0]);
    let asks = |e: &mut Trader, values| asks(e, values, Some(&rates())).unwrap();
    let search = asks(&mut e, wide);
    let [same, narrower, unlike] = [wide, narrow, other].map(|values| asks(&mut e, values));
    let waits = |e: &Trader, asked: &Question| [&same, &narrower, &unlike].map(|question| e.engine.may_answer(asked, question));
    assert_eq!(waits(&e, &search), [true, true, false]);
    assert!(!e.engine.may_answer(&narrower, &same), "a narrower search does not find everything");
    answer(&mut e, search);
    // The listings follow, and they may be enough for both.
    let page = asks(&mut e, wide);
    assert_eq!(waits(&e, &page), [true, true, false]);
    let next = asks(&mut e, wide);
    assert!(e.engine.may_answer(&page, &next));
    answer(&mut e, page);
    assert!(e.price(&stone(narrow), None, &Settings::default()).is_ok());
    assert_eq!((e.market.searches, e.market.fetches), (1, 1));
}

#[test]
fn a_plan_tells_whose_searches_may_be_enough() {
    let plan = Plan::new(&stone([60, 0, 0, 0, 0]), None, &Settings::default());
    let mut e = engine(Vec::new());
    let mut may_answer = |values| plan.may_answer(&asks(&mut e, values, None).unwrap());
    // The last step finds everything with an Item Rarity of 36 or more.
    let others = [[60, 0, 0, 0, 0], [40, 0, 0, 0, 0], [30, 0, 0, 0, 0], [0, 40, 0, 0, 0]];
    assert_eq!(others.map(&mut may_answer), [true, true, false, false]);
}

#[test]
fn an_answer_that_comes_after_a_change_of_league_is_dropped() {
    let values = [40, 0, 0, 0, 0];
    let mut e = engine(sellers("s", 30, 20.0, values));
    let question = asks(&mut e, values, None).unwrap();
    let other = Settings { league: "Other".into(), ..Default::default() };
    assert!(e.engine.price(&stone(values), None, &other, None).is_err());
    answer(&mut e, question);
    assert!(e.engine.cache.is_empty());
}

#[test]
fn one_item_does_not_use_up_the_limit_of_listings() {
    // Nobody knows what this currency is worth, so the sample never gets full.
    let values = [40, 20, 0, 0, 0];
    let listings = sellers("s", 100, 20.0, values).into_iter().map(|l| Listing { currency: "something-new".into(), ..l });
    let mut e = engine(listings.collect());
    let settings = Settings { widen_search: false, ..Default::default() };
    e.price(&stone(values), None, &settings).unwrap();
    assert_eq!(e.market.fetches, MAX_FETCHED / PAGE);
}
