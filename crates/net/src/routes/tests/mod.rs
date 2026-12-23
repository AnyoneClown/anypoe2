use super::*;
use crate::Source;
use ureq::Error;

mod failures;
mod limits;
mod lines;
mod reading;
mod together;

const OWN_NAME: &str = "Your own connection";
const LIMITS: &str = "5:10:60";

type Reply<'a> = &'a dyn Fn(&str) -> Result<Response, Error>;

fn answer(status: u16, headers: &[(&str, &str)]) -> Result<Response, Error> {
    let mut response = ureq::http::Response::builder().status(status);
    for (name, value) in headers {
        response = response.header(*name, *value);
    }
    Ok(response.body(ureq::Body::builder().data("{}")).unwrap())
}

/// A good answer that tells how much is used up.
fn counted(limits: &str, states: &str) -> Result<Response, Error> {
    answer(200, &[("x-rate-limit-rules", "Ip"), ("x-rate-limit-ip", limits), ("x-rate-limit-ip-state", states)])
}

/// An answer that ends too early.
fn broken() -> Result<Response, Error> {
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::ConnectionReset.into())
        }
    }
    Ok(Response::new(ureq::Body::builder().reader(Broken)))
}

fn routes(own: bool, proxies: &[&str]) -> Routes {
    let routes = Routes::default();
    routes.lock().load_list = |_| Ok("10.0.0.8:80\n10.0.0.9:80".into());
    routes.connect(&Connection { own, proxies: proxies.iter().map(|p| Source::parse(p).unwrap().text()).collect() });
    routes
}

/// The same, with every list read and every proxy checked.
fn working(own: bool, proxies: &[&str]) -> Routes {
    let routes = routes(own, proxies);
    check(&routes);
    routes
}

fn check(routes: &Routes) {
    while routes.next_check().is_some_and(|at| at <= Instant::now()) {
        routes.checks(|_| Ok(())).into_iter().for_each(|check| check());
    }
}

/// The next check of the only address is due now.
fn hurry(routes: &Routes) {
    let mut all = routes.lock();
    let Health::Down { until, .. } = &mut all.routes[0].condition.health else { panic!() };
    *until = Instant::now();
}

/// Sends one request the way the queue does, which asks for another address when one is to blame. Returns the
/// addresses it was tried from.
fn send(routes: &Routes, kind: Kind, reply: Reply) -> (Vec<String>, Result<String, TradeError>) {
    let mut tried = Vec::new();
    loop {
        let place = match routes.reserve(kind) {
            Ok(place) => place,
            Err(until) => return (tried, Err(TradeError::Limited(until))),
        };
        let name = place.name();
        tried.push(name.clone());
        match place.send(|_| reply(&name)) {
            Err(TradeError::Limited(_)) => {}
            result => return (tried, result),
        }
    }
}

fn search(routes: &Routes, reply: Reply) -> (Vec<String>, Result<String, TradeError>) {
    send(routes, Kind::Search, reply)
}

fn state<'a>(network: &'a Network, name: &str) -> &'a RouteStatus {
    network.routes.iter().find(|r| r.name == name).unwrap()
}

/// Why an address is not used, and for how many seconds.
fn down(routes: &Routes, name: &str) -> (u64, String) {
    match &state(&routes.network(), name).health {
        Health::Down { until, why } => ((*until - Instant::now()).as_secs() + 1, why.clone()),
        other => panic!("{other:?}"),
    }
}
