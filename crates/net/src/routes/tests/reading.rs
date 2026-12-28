//! What has no limit is read from whoever can.

use super::*;
use std::cell::RefCell;

/// Returns the addresses it was tried from.
fn read(routes: &Routes, server: Server, reply: Reply) -> (Vec<String>, Result<String, TradeError>) {
    let tried = RefCell::new(Vec::new());
    let result = routes.read(server, &|address| {
        tried.borrow_mut().push(address.name());
        reply(&address.name())
    });
    (tried.into_inner(), result)
}

/// Trade refuses the own connection.
fn refused(name: &str) -> Result<Response, Error> {
    answer(if name == OWN_NAME { 403 } else { 200 }, &[])
}

#[test]
fn only_trade_tells_something_about_an_address() {
    let routes = working(true, &["10.0.0.1:80"]);
    assert!(matches!(read(&routes, Server::Other, &refused), (tried, Err(TradeError::Refused(_))) if tried == [OWN_NAME]));
    assert_eq!(state(&routes.network(), OWN_NAME).health, Health::Works);
    assert_eq!(read(&routes, Server::Trade, &refused), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
    assert!(matches!(state(&routes.network(), OWN_NAME).health, Health::Down { .. }));
}

#[test]
fn an_address_that_is_too_slow_for_this_has_its_turn_later() {
    let proxies = ["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80", "10.0.0.4:80"];
    let routes = working(false, &proxies);
    let slow = |name: &str| if name == "10.0.0.4:80" { answer(200, &[]) } else { broken() };
    let (tried, result) = read(&routes, Server::Other, &slow);
    assert_eq!(tried, proxies[..3]);
    assert!(matches!(result, Err(TradeError::Temporary(_))));
    assert_eq!(read(&routes, Server::Other, &slow), (vec!["10.0.0.4:80".into()], Ok("{}".into())));
    assert!(routes.network().routes.iter().all(|r| r.health == Health::Works));
}

#[test]
fn the_own_connection_alone_tells_why_and_searches_go_on() {
    let routes = working(true, &[]);
    assert!(matches!(read(&routes, Server::Trade, &refused).1, Err(TradeError::Refused(_))));
    assert!(search(&routes, &|_| answer(200, &[])).1.is_ok());
}

#[test]
fn without_a_working_address_there_is_a_moment_to_try_again() {
    let routes = working(false, &["10.0.0.1:80"]);
    let result = read(&routes, Server::Trade, &|_| Err(Error::ConnectionFailed));
    assert_eq!(result, (vec!["10.0.0.1:80".into()], Err(TradeError::Limited(routes.next_check().unwrap()))));
    assert!(routes.any_agent().is_none());
    // Neither can anything else be read then.
    let result = read(&routes, Server::Other, &|_| answer(200, &[]));
    assert_eq!(result, (Vec::new(), Err(TradeError::Limited(routes.next_check().unwrap()))));
}

#[test]
fn another_server_that_is_out_of_order_does_not_stop_the_searches() {
    let routes = working(true, &["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"]);
    for _ in 0..2 {
        let (tried, result) = read(&routes, Server::Other, &|_| Err(Error::HostNotFound));
        assert_eq!((tried.len(), &tried[0][..]), (3, OWN_NAME));
        assert!(matches!(result, Err(TradeError::Temporary(_))));
    }
    assert!(routes.network().routes.iter().all(|r| r.health == Health::Works));
    assert!(search(&routes, &|_| answer(200, &[])).1.is_ok());
}

/// The trade site is all right then, and to open it would explain nothing.
#[test]
fn a_failure_is_told_of_the_server_that_has_failed() {
    let routes = working(true, &[]);
    let why = |server: Server, status: u16| match read(&routes, server, &|_| answer(status, &[])).1 {
        Err(TradeError::Temporary(why) | TradeError::Refused(why) | TradeError::Rejected(why)) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(why(Server::Other, 503), "the history of the exchange answered 503");
    assert_eq!(why(Server::Other, 403), "the history of the exchange answered 403");
    assert_eq!(why(Server::Trade, 503), "trade answered 503");
    assert_eq!(why(Server::Trade, 403), "trade answered 403. Open the trade site in a browser to see why");
}
