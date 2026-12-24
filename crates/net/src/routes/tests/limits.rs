//! No address goes over its limit, and another one takes over.

use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

#[test]
fn requests_are_spread_and_no_address_goes_over_its_limit() {
    let routes = working(true, &["10.0.0.1:80", "10.0.0.2:80"]);
    let counts = RefCell::new(HashMap::new());
    let reply = |name: &str| {
        let mut counts = counts.borrow_mut();
        let count: &mut u32 = counts.entry(name.to_string()).or_default();
        *count += 1;
        counted(LIMITS, &format!("{count}:10:0"))
    };
    assert_eq!(routes.free_searches(), 3, "until the limits are known, every address sends one");
    for _ in 0..12 {
        assert!(search(&routes, &reply).1.is_ok());
    }
    // Four of five on every address, and then all of them have to wait.
    let (tried, result) = search(&routes, &reply);
    assert!(tried.is_empty() && matches!(result, Err(TradeError::Limited(_))));
    assert!(counts.borrow().len() == 3 && counts.borrow().values().all(|n| *n == 4));
    assert!(routes.network().routes.iter().all(|r| r.limited_until.is_some() && r.usage[0].used(Instant::now()) == 4));
    assert_eq!(routes.free_searches(), 0);
}

#[test]
fn the_least_used_address_goes_first() {
    let routes = working(true, &["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"]);
    // Somebody else has already used the second address a lot.
    let state = |name: &str| if name == "10.0.0.1:80" { "9:300:0" } else { "1:300:0" };
    let reply = |name: &str| counted("30:300:60", state(name));
    let mut order = Vec::new();
    for _ in 0..8 {
        order.extend(search(&routes, &reply).0);
    }
    assert_eq!(order[..4], [OWN_NAME, "10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"]);
    assert!(!order[4..].contains(&"10.0.0.1:80".to_string()), "{order:?}");
    // Each of the four has room for 24: nine are used up at that one, and seven at the others together.
    assert_eq!(routes.free_searches(), 4 * 24 - 9 - 7);
}

#[test]
fn all_addresses_together_have_room() {
    let routes = working(true, &["10.0.0.1:80", "10.0.0.2:80"]);
    let reply = |name: &str| counted("5:10:60,30:300:60", if name == OWN_NAME { "1:10:0,23:300:0" } else { "2:10:0,24:300:0" });
    assert_eq!(routes.room_at(0, 9), None, "nobody knows of a limit yet");
    for _ in 0..3 {
        assert!(search(&routes, &reply).1.is_ok());
    }
    let after = |seconds: u32, searches: usize| routes.room_at(seconds, searches).map(|at| (at - Instant::now()).as_secs() + 1);
    assert_eq!((after(0, 1), after(0, 2), after(300, 2)), (None, Some(301), Some(301)), "one is left at the own connection");
    // An address that does not work helps nobody.
    assert!(search(&routes, &|_| answer(403, &[])).1.is_err());
    assert_eq!(after(0, 1), Some(301));
    let none = working(false, &["10.0.0.1:80"]);
    assert!(search(&none, &|_| answer(403, &[])).1.is_err());
    assert_eq!(none.room_at(0, 1), None);
}

#[test]
fn a_limited_address_is_replaced_by_another() {
    let routes = working(true, &["10.0.0.1:80"]);
    let reply = |name: &str| if name == OWN_NAME { answer(429, &[("retry-after", "60")]) } else { answer(200, &[]) };
    assert_eq!(search(&routes, &reply), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
    let network = routes.network();
    let left = state(&network, OWN_NAME).limited_until.unwrap() - Instant::now();
    assert!((55..=61).contains(&left.as_secs()) && state(&network, OWN_NAME).health == Health::Works);
    assert_eq!(state(&network, "10.0.0.1:80").limited_until, None);
    assert_eq!(search(&routes, &reply).0, ["10.0.0.1:80"]);
    // The limits of listings are counted separately.
    assert!(send(&routes, Kind::Fetch, &reply).1.is_ok());
}

#[test]
fn a_limit_that_does_not_say_for_how_long_lasts_a_minute() {
    let routes = working(true, &[]);
    let (tried, result) = search(&routes, &|_| answer(429, &[]));
    assert!(matches!(result, Err(TradeError::Limited(until)) if until > Instant::now() + Duration::from_secs(55)));
    assert_eq!(tried, [OWN_NAME]);
}

#[test]
fn what_has_not_reached_trade_does_not_count() {
    let routes = working(true, &[]);
    assert!(search(&routes, &|_| counted(LIMITS, "1:10:0")).1.is_ok());
    for _ in 0..5 {
        assert_eq!(search(&routes, &|_| Err(Error::HostNotFound)).0, [OWN_NAME]);
    }
    assert_eq!(routes.network().routes[0].usage[0].used(Instant::now()), 1);
}

#[test]
fn an_address_that_comes_back_keeps_its_limit() {
    let routes = working(true, &["10.0.0.1:80"]);
    let both = routes.lock().connection.clone();
    let _ = search(&routes, &|_| answer(429, &[("retry-after", "60")]));
    routes.connect(&Connection { own: true, proxies: Vec::new() });
    assert_eq!(routes.network().routes.len(), 1);
    routes.connect(&both);
    assert!(routes.network().routes.iter().all(|r| r.limited_until.is_some() && r.health == Health::Works));
}
