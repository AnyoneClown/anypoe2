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
    let result = read(&routes, Server::Other, &|_| Err(Error::ConnectionFailed));
    assert_eq!(result, (vec!["10.0.0.1:80".into()], Err(TradeError::Limited(routes.next_check().unwrap()))));
    assert!(routes.any_agent().is_none());
}
