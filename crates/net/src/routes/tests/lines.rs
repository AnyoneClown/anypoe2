//! What the lines of the settings and the lists of proxies lead to.

use super::*;

const LINK: &str = "https://proxies.example.com/list/token"; // 10.0.0.8 and 10.0.0.9

#[test]
fn lines_without_an_address_tell_why() {
    let routes = routes(true, &[LINK, "10.0.0.9:80"]);
    assert_eq!(routes.network().unused, []);
    check(&routes);
    assert_eq!(routes.network().unused, [("http://10.0.0.9:80".to_string(), "already used by another line")]);

    let many: Vec<String> = (0..=MOST_PROXIES).map(|n| format!("10.0.1.{n}:80")).collect();
    let routes = working(true, &many.iter().map(String::as_str).collect::<Vec<_>>());
    let network = routes.network();
    assert_eq!((network.routes.len(), network.unused), (MOST_PROXIES + 1, vec![("http://10.0.1.100:80".to_string(), TOO_MANY)]));
}

#[test]
fn a_list_is_read_from_its_link() {
    let routes = working(false, &[LINK, "10.0.0.9:80"]);
    let network = routes.network();
    let names: Vec<_> = network.routes.iter().map(|r| (r.name.as_str(), r.source == LINK)).collect();
    assert_eq!(names, [("10.0.0.8:80", true), ("10.0.0.9:80", true)]); // the repeated one is used once

    // When it cannot be read any more, the proxies already known stay.
    routes.lock().load_list = |_| Err(TradeError::Temporary("the site answered 404".into()));
    routes.check_all();
    check(&routes);
    let network = routes.network();
    assert_eq!((network.routes.len(), &network.failed_lists[..]), (2, &[(LINK.to_string(), "the site answered 404".to_string())][..]));
    assert!(routes.next_check().is_some_and(|at| at > Instant::now()));

    // One that is taken out while it is being read is not used any more.
    routes.check_all();
    let checks = routes.checks(|_| Ok(()));
    routes.connect(&Connection { own: true, proxies: Vec::new() });
    checks.into_iter().for_each(|check| check());
    assert_eq!((routes.network().routes.len(), routes.network().failed_lists), (1, Vec::new()));
}

#[test]
fn proxies_at_one_address_differ_by_login() {
    let routes = working(false, &["gate.example.com:80:first:x", "gate.example.com:80:second:x"]);
    let network = routes.network();
    let names: Vec<_> = network.routes.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["gate.example.com:80 (first)", "gate.example.com:80 (second)"]);
}
