//! An address that does not work is left alone, and trouble on the side of trade is not blamed on it.

use super::*;

#[test]
fn an_address_that_fails_is_left_alone_until_its_check() {
    let routes = working(false, &["10.0.0.1:80", "10.0.0.2:80"]);
    let reply = |name: &str| match name {
        "10.0.0.1:80" => Err(Error::ConnectionFailed),
        _ => answer(403, &[]),
    };
    let (tried, result) = search(&routes, &reply);
    assert_eq!(tried, ["10.0.0.1:80", "10.0.0.2:80"]);
    assert!(matches!(result, Err(TradeError::Limited(_))));
    assert!(routes.network().problem().is_some());
    assert_eq!(down(&routes, "10.0.0.1:80"), (60, "no connection (could not connect)".into()));
    assert_eq!(down(&routes, "10.0.0.2:80"), (300, "trade does not let this address in".into()));
    // Nothing is sent, and the queue learns when to come back.
    let (tried, result) = search(&routes, &reply);
    let Err(TradeError::Limited(until)) = result else { panic!("{result:?}") };
    assert!(tried.is_empty() && Some(until) == routes.next_check());
    assert_eq!(routes.free_searches(), 0);

    routes.check_all();
    let checks = routes.checks(|_| Ok(()));
    assert_eq!(checks.len(), 2);
    // While a check is going on, the address is not used, but it will be soon.
    assert!(matches!(search(&routes, &reply), (tried, Err(TradeError::Limited(at))) if tried.is_empty() && at <= Instant::now() + SOON));
    checks.into_iter().for_each(|check| check());
    assert_eq!((routes.network().problem(), routes.next_check()), (None, None));
}

/// The tab tells the player to open the trade site and to see why it refuses them. Whoever has done that does not want to
/// wait for hours.
#[test]
fn the_own_connection_is_checked_again_when_the_player_asks_for_it() {
    let routes = working(true, &["10.0.0.1:80"]);
    let reply = |name: &str| answer(if name == OWN_NAME { 403 } else { 200 }, &[]);
    for expected in [300, 1800, 7200] {
        while state(&routes.network(), OWN_NAME).health == Health::Works {
            assert!(search(&routes, &reply).1.is_ok());
        }
        assert_eq!(down(&routes, OWN_NAME).0, expected, "it is still refused, so the pause goes on growing");
        routes.check_all();
        assert_eq!((check_once(&routes, |_| Ok(())), routes.next_check()), (2, None));
    }
    // While it works, nothing has to be found out about it, and it is not out of use for a moment.
    routes.check_all();
    assert_eq!((state(&routes.network(), OWN_NAME).health.clone(), check_once(&routes, |_| Ok(()))), (Health::Works, 1));
}

#[test]
fn trouble_on_the_side_of_trade_is_not_the_fault_of_the_address() {
    let routes = working(true, &["10.0.0.1:80"]);
    for (status, expected) in [(503, "trade answered 503"), (400, "trade answered 400")] {
        let (tried, result) = search(&routes, &|_| answer(status, &[]));
        assert_eq!(tried.len(), 1);
        assert!(matches!(result, Err(TradeError::Temporary(text) | TradeError::Rejected(text)) if text == expected));
    }
    assert!(routes.network().routes.iter().all(|r| r.health == Health::Works));
}

#[test]
fn without_proxies_the_queue_decides_when_to_try_again() {
    let routes = routes(true, &[]);
    assert!(matches!(search(&routes, &|_| Err(Error::HostNotFound)).1, Err(TradeError::Temporary(_))));
    assert_eq!((search(&routes, &|_| answer(200, &[])).0.len(), routes.next_check()), (1, None));
    // A refusal stops both kinds of requests.
    assert!(matches!(search(&routes, &|_| answer(403, &[])).1, Err(TradeError::Refused(_))));
    for kind in [Kind::Search, Kind::Fetch] {
        assert!(routes.reserve(kind).is_err_and(|until| until > Instant::now() + Duration::from_secs(290)));
    }
    assert_eq!(routes.network().problem(), None);
}

#[test]
fn repeated_failures_make_the_pauses_longer() {
    let routes = working(false, &["10.0.0.1:80"]);
    for expected in [300, 1800, 7200, 7200] {
        assert!(search(&routes, &|_| answer(403, &[])).1.is_err());
        assert_eq!(down(&routes, "10.0.0.1:80").0, expected);
        // The check asks only for the list of leagues, which trade gives to everybody.
        hurry(&routes);
        check(&routes);
        assert!(send(&routes, Kind::Fetch, &|_| answer(200, &[])).1.is_ok());
        assert!(routes.read(Server::Other, &|_| answer(200, &[])).is_ok());
    }
    assert!(search(&routes, &|_| answer(200, &[])).1.is_ok());
    assert!(search(&routes, &|_| answer(403, &[])).1.is_err());
    assert_eq!(down(&routes, "10.0.0.1:80").0, 300);
}

#[test]
fn an_answer_that_is_cut_off_is_asked_for_again_elsewhere() {
    let routes = working(true, &["10.0.0.1:80"]);
    let reply = |name: &str| if name == OWN_NAME { broken() } else { answer(200, &[]) };
    assert_eq!(search(&routes, &reply), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
    assert!(matches!(state(&routes.network(), OWN_NAME).health, Health::Down { .. }));
    let routes = working(true, &[]);
    assert!(matches!(search(&routes, &reply).1, Err(TradeError::Temporary(_))));
    assert_eq!(routes.next_check(), None);
}

#[test]
fn the_own_connection_does_not_wait_for_a_check_without_proxies() {
    let routes = working(true, &["10.0.0.1:80"]);
    assert!(search(&routes, &|name| if name == OWN_NAME { answer(403, &[]) } else { answer(200, &[]) }).1.is_ok());
    hurry(&routes);
    let checks = routes.checks(|_| Err(TradeError::Temporary("no connection".into())));
    routes.connect(&Connection { own: true, proxies: Vec::new() });
    // The check that was going on has nothing to say any more.
    checks.into_iter().for_each(|check| check());
    assert_eq!((routes.next_check(), search(&routes, &|_| answer(200, &[])).0.len()), (None, 1));
}

#[test]
fn an_address_is_not_checked_twice_at_the_same_time() {
    let routes = routes(false, &["10.0.0.1:80"]);
    let running = routes.checks(|_| Ok(()));
    assert_eq!((running.len(), routes.checks(|_| Ok(())).len()), (1, 0));
    routes.check_all();
    assert_eq!(routes.checks(|_| Ok(())).len(), 0);
}

#[test]
fn while_nothing_works_nobody_asks_all_the_time() {
    // Its first check is due already, but it has not been started.
    let (routes, now) = (routes(false, &["10.0.0.1:80"]), Instant::now());
    assert!(routes.reserve(Kind::Search).is_err_and(|until| until >= now + SOON));
}

/// Everything that is due now is checked once. Returns how much that was.
fn check_once(routes: &Routes, test: fn(&ureq::Agent) -> Result<(), TradeError>) -> usize {
    let checks = routes.checks(test);
    let count = checks.len();
    checks.into_iter().for_each(|check| check());
    count
}

fn silent(_: &ureq::Agent) -> Result<(), TradeError> {
    Err(TradeError::Temporary("no connection".into()))
}

/// A search that nobody can send, so it is tried from every address.
fn cut(routes: &Routes) {
    assert!(search(routes, &|_| Err(Error::HostNotFound)).1.is_err());
}

#[test]
fn when_the_connection_is_back_every_address_that_was_silent_is_checked_at_once() {
    let link = "https://proxies.example.com/list/token";
    let routes = routes(true, &["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80", link]);
    routes.lock().load_list = |_| Err(TradeError::Temporary("no connection".into()));
    check(&routes);
    assert!(search(&routes, &|name| if name == "10.0.0.3:80" { answer(403, &[]) } else { Err(Error::HostNotFound) }).1.is_err());
    assert_eq!(["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"].map(|name| down(&routes, name).0), [60, 60, 300]);
    hurry(&routes);
    assert_eq!(check_once(&routes, |_| Ok(())), 1);
    // Two proxies and the list, but not the one that was refused.
    assert_eq!((check_once(&routes, |_| Ok(())), check_once(&routes, |_| Ok(()))), (3, 0));
    assert_eq!(down(&routes, "10.0.0.3:80").0, 300);
}

#[test]
fn a_dead_proxy_is_not_checked_whenever_the_connection_is_back() {
    let routes = working(true, &["10.0.0.1:80"]);
    cut(&routes);
    hurry(&routes);
    assert_eq!((check_once(&routes, |_| Ok(())), check_once(&routes, silent)), (1, 1));
    // It was silent when everything else worked, so it keeps its growing pause.
    assert_eq!((down(&routes, "10.0.0.1:80").0, check_once(&routes, silent)), (300, 0));
    // Nor does it change that when the connection is gone once more, much later.
    cut(&routes);
    routes.lock().routes[0].condition.silent_since = Some(Instant::now() + Duration::from_secs(121));
    hurry(&routes);
    assert_eq!((check_once(&routes, |_| Ok(())), check_once(&routes, silent)), (1, 0));
}

#[test]
fn without_the_own_connection_one_proxy_after_the_other_finds_out_whether_it_is_back() {
    let proxies = ["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"];
    let routes = working(false, &proxies);
    cut(&routes);
    let due_soon = || proxies.iter().filter(|name| down(&routes, name).0 <= 60).count();
    for _ in 0..3 {
        routes.lock().routes.iter_mut().for_each(|route| route.condition.check_until(Instant::now()));
        assert_eq!(check_once(&routes, silent), 3);
        assert_eq!(due_soon(), 1, "one of them every minute, and the others less and less often");
    }
    // Those that have never worked are nobody's business.
    let routes = super::routes(false, &proxies);
    for expected in [60, 300, 900] {
        routes.lock().routes.iter_mut().for_each(|route| route.condition.check_until(Instant::now()));
        assert_eq!((check_once(&routes, silent), proxies.map(|name| down(&routes, name).0)), (3, [expected; 3]));
    }
}

#[test]
fn a_check_ends_even_if_there_is_a_mistake_in_it() {
    let link = "https://proxies.example.com/list/token";
    let routes = routes(false, &[link, "10.0.0.1:80"]);
    routes.lock().load_list = |_| panic!("a mistake in the program");
    routes.checks(|_| panic!("a mistake in the program")).into_iter().for_each(|check| check());
    assert_eq!(down(&routes, "10.0.0.1:80"), (60, "internal error".into()));
    assert_eq!(routes.network().failed_lists, [(link.to_string(), "internal error".to_string())]);
}
