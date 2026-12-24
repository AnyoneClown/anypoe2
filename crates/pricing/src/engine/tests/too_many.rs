//! Trade does not show the cheapest of more than ten thousand.

use super::*;

const GOOD: Values = [60, 40, 0, 0, 0];

/// Trade finds the dear ones first, and does not look at the others.
fn hidden(dear: f64, others: Vec<Listing>) -> Trader {
    engine([sellers("dear", MOST_COUNTED as usize, dear, GOOD), others].concat())
}

fn amount(r: &PriceResult) -> u32 {
    r.estimate.price.as_ref().unwrap().amount
}

/// The page of trade shows only what is cheap enough. It would show the dear ones otherwise.
fn is_limited(r: &PriceResult) -> bool {
    let settings = Settings::default();
    r.url != search_page_url(&settings.league, &r.spec.to_json(&settings, Shown::default()))
}

#[test]
fn the_cheapest_of_too_many_are_searched_for_below_a_price() {
    let mut e = hidden(10.0, sellers("s", 30, 4.0, GOOD));
    let r = price(&mut e, GOOD);
    assert_eq!((amount(&r), r.total, e.market.searches, e.market.fetches), (4, Some(MOST_COUNTED), 2, 2));
    assert!(is_limited(&r), "{}", r.url);
    let found = Found { listings: r.listings, stage: 0, total: r.total, found_at: r.found_at };
    assert_eq!(PriceResult::restored(&stone(GOOD), None, found, &rates(), &Settings::default()).url, r.url);
    // It is known now, so nobody has to be asked again.
    assert_eq!(amount(&price(&mut e, GOOD)), 4);
    assert_eq!((e.market.searches, e.market.fetches), (2, 2));
}

#[test]
fn the_dear_ones_count_when_only_a_few_are_cheaper() {
    let mut e = hidden(10.0, sellers("s", 2, 9.0, GOOD));
    let r = price(&mut e, GOOD);
    assert_eq!(r.estimate.comparables.iter().take(3).map(|c| c.ex).collect::<Vec<_>>(), [9.0, 9.0, 10.0]);
    assert_eq!(amount(&r), 10);
}

#[test]
fn what_costs_next_to_nothing_is_not_searched_for_again() {
    let mut e = hidden(2.0, sellers("s", 30, 1.0, GOOD));
    let r = price(&mut e, GOOD);
    assert_eq!((amount(&r), e.market.searches), (2, 1));
}

#[test]
fn a_search_that_finds_too_many_says_nothing_about_a_narrower_one() {
    let (wide, narrow) = ([0, 20, 0, 0, 0], [40, 30, 0, 0, 0]);
    // The cheaper ones that are known now are the cheapest of the narrower search too.
    let mut e = hidden(10.0, sellers("s", 30, 4.0, GOOD));
    price(&mut e, wide);
    let r = price(&mut e, narrow);
    assert_eq!((amount(&r), r.total, e.market.searches), (4, None, 2));
    assert!(is_limited(&r), "{}", r.url);
    // But not when they are too weak for it.
    let mut e = hidden(10.0, [sellers("weak", 30, 4.0, [20, 40, 0, 0, 0]), sellers("s", 30, 5.0, GOOD)].concat());
    assert_eq!(amount(&price(&mut e, wide)), 4);
    let before = e.market.searches;
    assert_eq!(amount(&price(&mut e, narrow)), 5);
    assert_eq!(e.market.searches, before + 2);
}

#[test]
fn nobody_waits_for_an_answer_that_was_not_enough() {
    let mut e = hidden(10.0, sellers("s", 30, 4.0, GOOD));
    let item = stone(GOOD);
    let mut asked = Vec::new();
    while let Err(Unfinished { question: Some(question), .. }) = e.engine.price(&item, None, &Settings::default(), Some(&rates())) {
        let answer = question.ask(&mut e.market).unwrap()().unwrap();
        e.engine.learn(question.clone(), answer);
        asked.push(question);
    }
    let [all, page, below, _] = &asked[..] else { panic!("{asked:?}") };
    assert!(!e.engine.may_answer(all, below) && !e.engine.may_answer(page, below));
    assert!(e.engine.may_answer(below, all), "what is cheaper is enough for somebody who has not asked yet");
}

#[test]
fn a_price_in_chaos_orbs_is_left_out_of_the_next_search() {
    // To trade five of them are worth 53 Exalted Orbs, and not 55.
    let dear = sellers("dear", MOST_COUNTED as usize, 5.0, GOOD).into_iter().map(|l| Listing { currency: "chaos".into(), ..l });
    let mut e = engine(dear.chain(sellers("s", 30, 10.0, GOOD)).collect());
    assert_eq!((amount(&price(&mut e, GOOD)), e.market.searches), (10, 2));
}

#[test]
fn one_seller_does_not_hide_that_there_are_too_many() {
    let flood = vec![sellers("flood", 1, 8.0, GOOD).remove(0); 3000];
    let dear = sellers("dear", MOST_COUNTED as usize - 3000, 40.0, GOOD);
    let mut e = engine([flood, dear, sellers("s", 5000, 10.0, GOOD)].concat());
    let r = price(&mut e, GOOD);
    assert_eq!((amount(&r), r.total), (10, Some(MOST_COUNTED)));
}
