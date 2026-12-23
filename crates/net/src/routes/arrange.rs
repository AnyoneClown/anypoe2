//! Makes the addresses in use follow the settings and the lists of proxies.

use super::{Addresses, Routes};
use crate::list::List;
use crate::proxy::{Proxy, Source};
use crate::route::{Condition, Route};
use crate::{Connection, Health, TradeError};

/// More would only be more passwords to look after: with a hundred, the limit is not felt at all.
pub const MOST_PROXIES: usize = 100;

/// Why a proxy is not used.
pub const TOO_MANY: &str = "At most 100 proxies are used at a time";

impl Routes {
    /// Uses these addresses from now on. What is known about those that stay is kept.
    pub fn connect(&self, connection: &Connection) {
        let mut all = self.lock();
        all.connection = connection.clone();
        let mut old = std::mem::take(&mut all.lists);
        for text in &connection.proxies {
            if let Ok(Source::List(link)) = Source::parse(text) {
                let known = old.iter().position(|l| l.link == link).map(|i| old.swap_remove(i));
                all.lists.push(known.unwrap_or_else(|| List::new(link)));
            }
        }
        all.arrange();
    }
}

impl Addresses {
    /// A list has been read. It may have been taken out of the settings in the meantime.
    pub(super) fn hear_list(&mut self, link: &str, answer: Result<String, TradeError>) {
        if let Some(list) = self.lists.iter_mut().find(|l| l.link == link) {
            list.hear(answer);
            self.arrange();
        }
    }

    fn arrange(&mut self) {
        self.retired.append(&mut self.routes);
        let mut take = |source: &str, proxy: Option<&Proxy>| {
            let known = self.retired.iter().position(|r| r.address.proxy.as_ref() == proxy);
            let mut route = known.map(|i| self.retired.swap_remove(i)).or_else(|| Route::new(proxy))?;
            route.source = source.to_string();
            Some(route)
        };
        let mut routes: Vec<Route> = Vec::new();
        self.unused.clear();
        if self.connection.own {
            routes.extend(take("", None));
        }
        for text in &self.connection.proxies {
            let Ok(source) = Source::parse(text) else { continue };
            let proxies: Vec<&Proxy> = match &source {
                Source::Proxy(proxy) => vec![proxy],
                Source::List(link) => self.lists.iter().filter(|l| l.link == *link).flat_map(|l| &l.proxies).collect(),
            };
            // `None` while a list has not been read yet.
            let mut why = None;
            let before = routes.len();
            for proxy in proxies {
                if routes.iter().any(|r| r.address.proxy.as_ref() == Some(proxy)) {
                    why = why.or(Some("already used by another line"));
                } else if routes.iter().filter(|r| !r.address.is_own()).count() >= MOST_PROXIES {
                    why = Some(TOO_MANY);
                    break;
                } else {
                    routes.extend(take(text, Some(proxy)));
                    why = why.or(Some("this address cannot be used"));
                }
            }
            if let Some(why) = why.filter(|_| routes.len() == before) {
                self.unused.push((text.clone(), why));
            }
        }
        // There must be some way to send a request.
        if routes.is_empty() && self.lists.is_empty() {
            routes.extend(take("", None));
        }
        if let [route] = &mut routes[..] {
            if route.address.is_own() {
                // Without proxies the queue itself decides when to try again and tells why. A check that is
                // still going on must not interfere, so this is a new condition.
                route.condition = Condition::new(Health::Works);
            }
        }
        let names: Vec<String> = routes.iter().filter_map(|r| Some(r.address.proxy.as_ref()?.name())).collect();
        for route in &mut routes {
            if let Some(proxy) = &route.address.proxy {
                let name = proxy.name();
                let repeated = names.iter().filter(|n| **n == name).count() > 1;
                route.name = if repeated { proxy.full_name() } else { name };
            }
        }
        self.routes = routes;
    }
}
