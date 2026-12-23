//! Several requests are on their way at once.

use super::*;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::thread::{scope, sleep};

/// The limits of the only address are known, so several requests may be sent at once.
fn known(routes: &Routes) {
    assert!(search(routes, &|_| counted("30:300:60", "1:300:0")).1.is_ok());
}

#[test]
fn requests_that_fail_together_are_one_failure() {
    let routes = working(false, &["10.0.0.1:80"]);
    known(&routes);
    let [first, second, third] = [(); 3].map(|_| routes.reserve(Kind::Search).unwrap());
    let fails = |place: Place| assert!(matches!(place.send(|_| answer(403, &[])), Err(TradeError::Limited(_))));
    fails(first);
    fails(second);
    assert_eq!(down(&routes, "10.0.0.1:80").0, 300);
    // What was sent before the failure and has succeeded does not end the row either.
    assert!(third.send(|_| answer(200, &[])).is_ok());
    hurry(&routes);
    check(&routes);
    fails(routes.reserve(Kind::Search).unwrap());
    assert_eq!(down(&routes, "10.0.0.1:80").0, 1800);

    // A check knows better than a request that has failed because of the same thing.
    let routes = working(false, &["10.0.0.1:80"]);
    known(&routes);
    let [first, late] = [(); 2].map(|_| routes.reserve(Kind::Search).unwrap());
    fails(first);
    hurry(&routes);
    check(&routes);
    fails(late);
    assert_eq!(state(&routes.network(), "10.0.0.1:80").health, Health::Works);
}

#[test]
fn an_address_taken_out_of_use_still_learns_its_limit() {
    let routes = working(true, &["10.0.0.1:80"]);
    let both = routes.lock().connection.clone();
    let [_own, place] = [(); 2].map(|_| routes.reserve(Kind::Search).unwrap());
    assert_eq!(place.name(), "10.0.0.1:80");
    routes.connect(&Connection { own: true, proxies: Vec::new() });
    assert!(matches!(place.send(|_| answer(429, &[("retry-after", "60")])), Err(TradeError::Limited(_))));
    routes.connect(&both);
    let network = routes.network();
    assert!(state(&network, "10.0.0.1:80").limited_until.is_some() && state(&network, OWN_NAME).limited_until.is_none());
}

#[test]
fn a_place_that_is_not_used_is_free_again() {
    let routes = working(true, &[]);
    let place = routes.reserve(Kind::Search).unwrap();
    // The first answer tells the limits, so the next request waits for it.
    assert!(routes.reserve(Kind::Search).is_err_and(|at| at <= Instant::now() + SOON));
    drop(place);
    let place = routes.reserve(Kind::Search).unwrap();
    assert!(matches!(place.send(|_| Err(Error::HostNotFound)), Err(TradeError::Temporary(_))));
    // This one may have reached trade, so it counts, and nobody knows how many more may get lost.
    let place = routes.reserve(Kind::Search).unwrap();
    assert!(catch_unwind(AssertUnwindSafe(|| place.send(|_| panic!("a mistake in the program")))).is_err());
    assert!(routes.reserve(Kind::Search).is_err_and(|at| at > Instant::now() + Duration::from_secs(5)));
}

#[test]
fn everything_else_goes_on_while_a_request_is_on_its_way() {
    let routes = working(true, &["10.0.0.1:80"]);
    let place = routes.reserve(Kind::Search).unwrap();
    let result = place.send(|_| {
        // None of this would ever end if the addresses were locked.
        routes.check_all();
        check(&routes);
        assert_eq!(routes.network().routes.len(), 2);
        assert!(routes.read(Server::Trade, &|_| answer(200, &[])).is_ok());
        assert_eq!(search(&routes, &|_| answer(200, &[])).0, ["10.0.0.1:80"]);
        answer(200, &[])
    });
    assert!(result.is_ok());
}

#[test]
fn many_threads_stay_within_the_limits() {
    let routes = working(true, &["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"]);
    let site = Mutex::new(HashMap::<String, usize>::new());
    let count = |name: &str| {
        let used = {
            let mut site = site.lock().unwrap();
            let used = site.entry(name.to_string()).or_default();
            *used += 1;
            *used
        };
        // The answers come in another order.
        sleep(Duration::from_millis((used % 3) as u64 * 3));
        counted(LIMITS, &format!("{used}:10:0"))
    };
    let end = Instant::now() + Duration::from_secs(1);
    scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| {
                while Instant::now() < end {
                    match routes.reserve(Kind::Search) {
                        Ok(place) => {
                            let name = place.name();
                            assert!(place.send(|_| count(&name)).is_ok());
                        }
                        // All of them are used up.
                        Err(until) if until > end => break,
                        Err(_) => sleep(Duration::from_millis(1)),
                    }
                }
            });
        }
    });
    let site = site.into_inner().unwrap();
    assert!(site.len() == 4 && site.values().all(|used| *used == 4), "{site:?}");
}
