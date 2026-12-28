//! What is known already is not searched for again.

use super::*;

#[test]
fn similar_stones_share_the_loosened_searches() {
    let mut e = engine(sellers("weak", 30, 3.0, [40, 0, 0, 0, 0]));
    assert_eq!(mins(&price(&mut e, [46, 0, 0, 0, 0]).spec)[0], 40);
    assert_eq!((mins(&price(&mut e, [45, 0, 0, 0, 0]).spec)[0], e.market.searches), (40, 3));
}

#[test]
fn a_wider_search_is_reused() {
    let mut e = engine(sellers("s", 30, 20.0, [60, 40, 0, 0, 0]));
    price(&mut e, [0, 20, 0, 0, 0]);
    let r = price(&mut e, [40, 30, 0, 0, 0]);
    assert_eq!((e.market.searches, e.market.fetches), (1, 1));
    assert_eq!(r.total, None);
    // The link still shows this stone's own conditions, not those of the wider search.
    assert!(r.url.contains("map_iir"), "{}", r.url);
}

#[test]
fn nothing_is_searched_for_twice_when_everything_is_already_known() {
    let mut e = engine(sellers("s", 3, 20.0, [60, 40, 0, 0, 0]));
    price(&mut e, [0, 12, 0, 0, 0]);
    let searches = e.market.searches;
    let r = price(&mut e, [66, 20, 0, 0, 0]);
    assert_eq!((e.market.searches, r.estimate.comparables.len()), (searches, 3));
}

#[test]
fn price_settings_apply_to_known_listings() {
    let mut e = engine(sellers("s", 30, 20.0, [60, 40, 0, 0, 0]));
    let mut r = price(&mut e, [60, 40, 0, 0, 0]);
    let before = r.estimate.price.clone().unwrap().ex;
    r.estimate_again(&rates(), &Settings { undercut: 30, ..Settings::default() });
    assert!(r.estimate.price.unwrap().ex < before);
}

#[test]
fn a_price_does_not_fall_while_nobody_looks() {
    let (day, item, settings) = (24 * 3600, stone([40, 0, 0, 0, 0]), Settings::default());
    let listings = (0..5).flat_map(|i| sellers(&format!("s{i}"), 1, 20.0 + i as f64, [40, 0, 0, 0, 0]));
    let mut e = engine(listings.map(|l| Listing { indexed: Some(unix_now() - 4 * day), ..l }).collect());
    let mut r = e.price(&item, None, &settings).unwrap();
    let look = |r: &PriceResult| (r.estimate.price.clone().unwrap().amount, r.estimate.confidence, r.estimate.waiting.is_some());
    assert_eq!(look(&r), (19, Confidence::Medium, true));
    // Had they been found four days ago, nobody would know whether they are still there.
    r.found_at -= 4 * day;
    r.estimate_again(&rates(), &settings);
    assert_eq!(look(&r), (22, Confidence::High, false));
    let found = Found { listings: r.listings, stage: 0, total: r.total, found_at: r.found_at };
    assert_eq!(look(&PriceResult::restored(&item, None, found, &rates(), &settings)), (22, Confidence::High, false));
}

#[test]
fn a_forgotten_search_is_repeated_once() {
    let values = [40, 0, 0, 0, 0];
    let mut e = engine(sellers("s", 3, 20.0, values));
    e.market.forget = true;
    assert!(e.price(&stone(values), None, &Settings::default()).is_err());
    assert!(e.engine.cache.is_empty());

    // Ten listings with very different prices have been read, so a sample of ten needs more of
    // them, but the search has expired.
    let mut e = engine([sellers("cheap", 5, 1.0, [39, 0, 0, 0, 0]), sellers("s", 30, 20.0, [60, 0, 0, 0, 0])].concat());
    price(&mut e, [39, 0, 0, 0, 0]);
    let before = e.market.searches;
    e.market.forget = true;
    let ten = Settings { sample: 10, ..Default::default() };
    let r = e.price(&stone([39, 0, 0, 0, 0]), None, &ten).unwrap();
    assert_eq!((r.estimate.comparables.len() >= 10, e.market.searches), (true, before + 1));
}

#[test]
fn another_league_does_not_reuse_listings() {
    let mut e = engine(sellers("s", 30, 20.0, [40, 0, 0, 0, 0]));
    price(&mut e, [40, 0, 0, 0, 0]);
    let other = Settings { league: "Other".into(), ..Default::default() };
    e.price(&stone([40, 0, 0, 0, 0]), None, &other).unwrap();
    assert_eq!(e.market.searches, 2);
}

#[test]
fn a_search_is_repeated_when_it_is_old() {
    let mut e = engine(sellers("s", 30, 20.0, [40, 20, 0, 0, 0]));
    price(&mut e, [40, 20, 0, 0, 0]);
    // The clock of a computer that has just been started does not go back that far.
    let Some(old) = Instant::now().checked_sub(CACHE_TIME) else { return };
    e.engine.cache[0].at = old;
    price(&mut e, [40, 20, 0, 0, 0]);
    assert_eq!((e.market.searches, e.engine.cache.len()), (2, 1));
}

/// The cheapest listing of a seller may be a worse item than the one that would do.
#[test]
fn one_listing_of_each_seller_does_not_answer_a_narrower_search() {
    let (weak, good) = ([20, 20, 0, 0, 0], [40, 40, 0, 0, 0]);
    let flood = vec![sellers("flood", 1, 1.0, weak).remove(0); 60];
    let both = [sellers("both", 1, 2.0, weak), sellers("both", 1, 19.0, good)].concat();
    let mut e = engine([flood, both, sellers("s", 6, 20.0, good)].concat());
    price(&mut e, weak);
    assert_eq!(e.market.searches, 2, "one seller has taken all the places, so everybody is shown once");
    let r = price(&mut e, good);
    assert_eq!((e.market.searches, r.estimate.comparables[0].ex), (3, 19.0));
}

/// Whoever wants the price of only three sellers does not want one that depends on what was priced before.
#[test]
fn a_few_known_listings_do_not_hide_that_one_of_them_is_bait() {
    let (weak, good) = ([20, 20, 0, 0, 0], [40, 40, 0, 0, 0]);
    let prices = [10.0, 24.0, 26.0, 26.0, 27.0, 27.0, 28.0, 28.0, 29.0, 30.0];
    let equal = prices.iter().enumerate().flat_map(|(i, ex)| sellers(&format!("s{i}"), 1, *ex, good));
    // The first ten of all of them have three that fit both.
    let listings: Vec<Listing> = equal.chain(sellers("weak", 7, 20.0, weak)).collect();
    let three = Settings { sample: 3, ..Settings::default() };
    let price = |before: bool| {
        let mut e = engine(listings.clone());
        if before {
            e.price(&stone(weak), None, &three).unwrap();
            assert_eq!(e.market.fetches, 1);
        }
        let r = e.price(&stone(good), None, &three).unwrap();
        (r.estimate.price.unwrap().amount, r.estimate.confidence)
    };
    assert_eq!((price(true), price(false)), ((26, Confidence::High), (26, Confidence::High)));
}

/// The same with the five sellers of whoever has not changed the setting.
#[test]
fn two_baits_are_recognised_whatever_was_priced_before() {
    let (weak, good) = ([20, 20, 0, 0, 0], [40, 40, 0, 0, 0]);
    let prices = [16.0, 16.0, 40.0, 60.0, 60.0, 61.0, 62.0, 63.0, 64.0, 65.0];
    let equal = prices.iter().enumerate().flat_map(|(i, ex)| sellers(&format!("s{i}"), 1, *ex, good));
    // The first ten of all of them have five that fit both.
    let listings: Vec<Listing> = equal.chain(sellers("weak", 5, 30.0, weak)).collect();
    let price = |before: bool| {
        let mut e = engine(listings.clone());
        if before {
            e.price(&stone(weak), None, &Settings::default()).unwrap();
        }
        let r = e.price(&stone(good), None, &Settings::default()).unwrap();
        (r.estimate.price.unwrap().amount, r.estimate.confidence)
    };
    assert_eq!((price(true), price(false)), ((60, Confidence::High), (60, Confidence::High)));
}
