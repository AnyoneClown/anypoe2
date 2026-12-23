//! Which listings set the price: the closest ones, whatever stands beside them.

use super::*;

/// The market on the day when a waystone worth 7 Chaos Orbs was priced at 3 Exalted Orbs.
#[test]
fn a_little_weaker_stones_do_not_set_the_price() {
    let stone = [0, 29, 25, 29, 100];
    let cheap = sellers("cheap", 60, 3.0, [0, 26, 23, 26, 95]);
    let equal = sellers("equal", 40, 77.0, [0, 31, 25, 29, 115]);
    let all = Settings { compare_by: PROPS.iter().map(|p| p.key.to_string()).collect(), ..Default::default() };
    let price = |listings: &[&[Listing]]| engine(listings.concat()).price(&self::stone(stone), None, &all).unwrap();

    let r = price(&[&cheap, &equal]);
    assert_eq!((mins(&r.spec), r.estimate.price.unwrap().ex.round(), r.stage), (stone, 77.0, 0));
    assert_eq!((r.estimate.confidence, r.estimate.from_weaker), (Confidence::High, false));

    // Three sellers are enough to know that it is not one of the cheap ones.
    let r = price(&[&cheap, &equal[..3]]);
    assert_eq!((r.estimate.price.unwrap().ex.round(), r.estimate.confidence), (77.0, Confidence::Low));

    // Two may be mistaken, but what they ask is shown.
    let r = price(&[&cheap, &equal[..2]]);
    assert_eq!((r.estimate.price.clone().unwrap().amount, r.stage), (3, 1));
    assert!(r.estimate.from_weaker && r.estimate.confidence < Confidence::High);
    assert_eq!(r.estimate.cheapest_equal, Some(77.0));

    let r = price(&[&cheap]);
    assert!(r.estimate.from_weaker && r.estimate.cheapest_equal.is_none());
}

#[test]
fn rare_stones_are_compared_with_the_closest_ones() {
    let same = sellers("same", 1, 100.0, [60, 0, 0, 0, 0]);
    let close = sellers("close", 6, 80.0, [54, 0, 0, 0, 0]);
    let weak = sellers("weak", 40, 5.0, [47, 0, 0, 0, 0]);
    let mut e = engine([same, close, weak].concat());
    let r = price(&mut e, [60, 0, 0, 0, 0]);
    assert_eq!((r.estimate.price.unwrap().amount, r.stage, e.market.searches), (80, 1, 2));
}

fn tablets_for_sale(name: &str, count: usize, ex: f64, like: &Item) -> Vec<Listing> {
    (0..count).map(|i| Listing { values: like.measures(), ..listing(&format!("{name}{i}"), ex, "exalted") }).collect()
}

#[test]
fn tablets_are_compared_with_the_closest_ones() {
    let settings = Settings::default();
    let own = tablet(10, &MODS);
    let same = tablets_for_sale("same", 3, 90.0, &own);
    let three = tablets_for_sale("three", 8, 30.0, &tablet(9, &MODS[..3]));
    let keys = tablets_for_sale("keys", 8, 20.0, &tablet(10, &MODS[..2]));
    // Everything but one half of the key: this is what the cheapest tablets are like.
    let junk = tablets_for_sale("junk", 8, 1.0, &tablet(10, &MODS[1..]));
    let used = tablets_for_sale("used", 8, 1.0, &tablet(2, &MODS));

    let mut e = engine([same, three.clone(), keys.clone(), junk.clone(), used.clone()].concat());
    let r = e.price(&own, None, &settings).unwrap();
    assert_eq!((r.stage, r.estimate.price.unwrap().amount, e.market.searches), (0, 90, 1));
    // Nobody sells the same, so those without one of the extras are the closest.
    let r = engine([three.clone(), keys.clone(), junk.clone(), used].concat()).price(&own, None, &settings).unwrap();
    assert_eq!((r.stage, r.mods(), r.estimate.price.unwrap().amount, r.estimate.from_weaker), (1, (4, 3), 30, true));
    let r = engine([keys.clone(), junk.clone()].concat()).price(&own, None, &settings).unwrap();
    assert_eq!((r.stage, r.mods(), r.estimate.price.unwrap().amount), (2, (4, 2), 20));
    // Without the key it is another thing, however little it costs.
    assert!(engine(junk).price(&own, None, &settings).unwrap().estimate.price.is_none());
    // One that is not worse is shown beside them.
    let one = tablets_for_sale("one", 1, 200.0, &own);
    let r = engine([one, three.clone()].concat()).price(&own, None, &settings).unwrap();
    assert_eq!((r.estimate.price.unwrap().amount, r.estimate.cheapest_equal), (30, Some(200.0)));
    // A limit chosen by hand is not loosened.
    let wombgifts = own.measures()[2];
    let r = engine([three, keys].concat()).price(&own, Some(&[wombgifts]), &settings).unwrap();
    assert_eq!((r.stage, r.estimate.price.unwrap().amount, r.spec.limits.len()), (0, 20, 1));
}

#[test]
fn what_nobody_pays_for_does_not_change_the_price() {
    let settings = Settings::default();
    let [hiveblood, wombgifts, ..] = MODS;
    let mut e = engine(tablets_for_sale("plain", 8, 30.0, &tablet(10, &[hiveblood, wombgifts])));
    for idle in IDLE_MODS {
        let r = e.price(&tablet(10, &[hiveblood, wombgifts, idle]), None, &settings).unwrap();
        assert_eq!((r.stage, r.mods(), r.estimate.price.unwrap().amount, r.estimate.from_weaker), (0, (2, 2), 30, false));
    }
    assert_eq!(e.market.searches, 1, "they share one search");
}

#[test]
fn a_listing_left_out_can_come_back() {
    let mut e = engine(sellers("s", 5, 10.0, [40, 0, 0, 0, 0]));
    let mut r = price(&mut e, [40, 0, 0, 0, 0]);
    for (account, count) in [("s0", 4), ("", 5)] {
        r.estimate_again(&rates(), &Settings { account: account.into(), ..Settings::default() });
        assert_eq!(r.estimate.comparables.len(), count);
    }
}

/// However many of them there are and however little they lack.
#[test]
fn a_crowd_of_almost_equal_stones_does_not_hide_the_equal_ones() {
    let values = [17, 0, 17, 17, 0];
    let mut e = engine([sellers("weak", 60, 3.0, [16, 0, 16, 16, 0]), sellers("same", 10, 20.0, values)].concat());
    let r = price(&mut e, values);
    assert_eq!((mins(&r.spec), r.stage), (values, 0));
    assert_eq!(r.estimate.price.unwrap().amount, 20);
    assert_eq!((e.market.searches, e.market.fetches), (1, 1));
}

#[test]
fn a_seller_of_both_kinds_does_not_hide_the_price_of_an_equal_stone() {
    let values = [60, 0, 0, 0, 0];
    let both = Listing { values: properties(values), ..listing("weak0", 40.0, "exalted") };
    let mut e = engine([sellers("weak", 9, 3.0, [54, 0, 0, 0, 0]), vec![both]].concat());
    let r = price(&mut e, values).estimate;
    assert_eq!((r.price.unwrap().amount, r.from_weaker, r.cheapest_equal), (3, true, Some(40.0)));
    assert_eq!((r.comparables.len(), r.unknown_currency), (9, 0));
}

#[test]
fn a_stone_is_not_worth_more_than_an_equal_one_costs() {
    let values = [60, 0, 0, 0, 0];
    let weaker = sellers("weak", 9, 20.0, [54, 0, 0, 0, 0]);
    for (equal, from_weaker) in [(18.0, false), (20.0, false), (22.0, true)] {
        let listings = [weaker.clone(), sellers("same", 1, equal, values)].concat();
        // An undercut makes the suggestion lower, but not the value.
        let settings = Settings { undercut: 10, ..Default::default() };
        let r = engine(listings).price(&stone(values), None, &settings).unwrap().estimate;
        assert_eq!((r.from_weaker, r.confidence), (from_weaker, Confidence::Medium), "{equal}");
    }
}

#[test]
fn dear_equal_stones_do_not_fill_the_sample() {
    let values = [60, 0, 0, 0, 0];
    // Four stones each, so the first page shows only three sellers.
    let weak = sellers("weak", 20, 25.0, [54, 0, 0, 0, 0]).into_iter().flat_map(|l| [l.clone(), l.clone(), l.clone(), l]);
    let listings: Vec<Listing> = weak.chain(sellers("same", 2, 78.0, values)).collect();
    let patient = Settings { price_target: PriceTarget::Patient, ..Default::default() };
    let r = engine(listings).price(&stone(values), None, &patient).unwrap().estimate;
    assert_eq!((r.price.unwrap().high, r.from_weaker, r.cheapest_equal), (25.0, true, Some(78.0)));
}

#[test]
fn equal_listings_are_not_counted_twice() {
    let values = [60, 0, 0, 0, 0];
    let unknown = vec![Listing { values: properties(values), ..listing("same", 1.0, "mirror") }];
    let mut e = engine([sellers("weak", 9, 3.0, [54, 0, 0, 0, 0]), unknown].concat());
    assert_eq!(price(&mut e, values).estimate.unknown_currency, 1);
}

#[test]
fn one_seller_with_many_stones_does_not_set_the_price() {
    let values = [40, 20, 0, 0, 0];
    let bulk = vec![Listing { values: properties(values), ..listing("bulk", 5.0, "exalted") }; 60];
    let mut e = engine([bulk, sellers("other", 60, 20.0, values)].concat());
    let r = price(&mut e, values);
    assert_eq!(r.estimate.price.unwrap().amount, 20);
    assert_eq!((e.market.searches, e.market.fetches), (2, 2));
    // The next similar stone already knows about the flood.
    price(&mut e, values);
    assert_eq!((e.market.searches, e.market.fetches), (2, 2));
}

#[test]
fn bait_does_not_use_up_the_sample() {
    let values = [40, 20, 0, 0, 0];
    let bait: Vec<Listing> = sellers("bait", 2, 1.0, values);
    let twice = |l: Vec<Listing>| l.iter().flat_map(|l| [l.clone(), l.clone()]).collect::<Vec<_>>();
    let mut e = engine([twice(bait), twice(sellers("fair", 30, 20.0, values))].concat());
    let r = price(&mut e, values);
    assert_eq!(r.estimate.confidence, Confidence::High);
    assert_eq!(r.estimate.price.unwrap().amount, 20);
}

#[test]
fn conditions_are_loosened_only_when_allowed() {
    let listings = [sellers("same", 1, 50.0, [60, 0, 0, 0, 0]), sellers("weaker", 9, 20.0, [46, 0, 0, 0, 0])].concat();
    let mut e = engine(listings.clone());
    let r = price(&mut e, [60, 0, 0, 0, 0]);
    assert_eq!((mins(&r.spec)[0], r.estimate.comparables.len(), e.market.searches), (44, 10, 3));

    let strict = Settings { widen_search: false, ..Default::default() };
    let r = engine(listings).price(&stone([60, 0, 0, 0, 0]), None, &strict).unwrap();
    assert_eq!((mins(&r.spec)[0], r.estimate.comparables.len()), (60, 1));
}

#[test]
fn hand_picked_minimums_are_used_as_they_are() {
    let mut e = engine(sellers("s", 30, 20.0, [60, 40, 0, 0, 0]));
    let r = e.price(&stone([60, 40, 0, 0, 0]), Some(&properties([33, 0, 0, 0, 0])), &Settings::default()).unwrap();
    assert_eq!((mins(&r.spec), e.market.searches), ([33, 0, 0, 0, 0], 1));
    assert_eq!((r.estimate.confidence, r.estimate.from_weaker), (Confidence::High, false));

    // Lower limits do not make the stone itself worse.
    let mut e = engine(sellers("s", 30, 20.0, [40, 0, 0, 0, 0]));
    let r = e.price(&stone([60, 40, 0, 0, 0]), Some(&properties([33, 0, 0, 0, 0])), &Settings::default()).unwrap();
    assert_eq!(
        (r.own.as_slice(), r.estimate.confidence, r.estimate.from_weaker),
        (&properties([60, 0, 0, 0, 0])[..1], Confidence::Medium, true)
    );
}
