//! Invented connections, for the status below the list and for the Proxies tab.

use net::{Health, Network, RouteStatus, Usage};
use std::time::{Duration, Instant};

/// The user's own connection and invented proxies in every state there is.
pub(super) fn network(proxies: &[String]) -> Network {
    let now = Instant::now();
    let later = now + Duration::from_secs(60);
    let limits = |used| [(used % 5, 5, 4, 10), (used, 30, 24, 300)];
    let usage = |used| limits(used).map(|(used, max, allowed, period)| Usage { max, allowed, period, ends: vec![later; used] });
    let route = |source: &str, name: &str, health, used: usize| RouteStatus {
        source: source.into(),
        name: name.into(),
        health,
        limited_until: (used >= 24).then(|| now + Duration::from_secs(154)),
        usage: if used > 0 { usage(used).to_vec() } else { Vec::new() },
    };
    let down = Health::Down { until: now + Duration::from_secs(48), why: "no connection (no answer in time)".into() };
    let states = [(Health::Works, 11), (Health::Works, 24), (Health::Checking, 0), (down, 4), (Health::Works, 0)];
    let mut routes = vec![route("", "Your own connection", Health::Works, 12)];
    for (proxy, (health, used)) in proxies.iter().zip(states) {
        routes.push(route(proxy, proxy.rsplit(['/', '@']).next().unwrap(), health, used));
    }
    Network { routes, failed_lists: Vec::new(), unused: Vec::new() }
}
