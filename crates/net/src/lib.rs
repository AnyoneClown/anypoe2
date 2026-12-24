//! The addresses that requests are sent from: the user's own connection and proxies.
//!
//! Trade counts requests for every IP address separately, so every address has its own gate and its
//! own state, and none of them ever goes over its limit. A proxy that does not work is left alone
//! and checked again in the background, so a dead one never holds up a price.

mod answer;
mod list;
mod percent;
mod place;
mod proxy;
mod ratelimit;
pub mod retry;
mod route;
mod routes;

pub use answer::{judge, reason, receive, Response, TradeError};
pub use percent::encode;
pub use place::Place;
pub use proxy::{read_sources, Source};
pub use ratelimit::Usage;
pub use route::{own_agent, Address, Kind};
pub use routes::{Check, Routes, Server, MOST_PROXIES, TOO_MANY};

use std::time::Instant;

/// The part of the settings that decides where requests are sent from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub own: bool,
    pub proxies: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Health {
    Works,
    Checking,
    /// Not used until a check at this moment finds that it works again.
    Down {
        until: Instant,
        why: String,
    },
}

/// What the interface shows about one address.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteStatus {
    /// The line of the settings it comes from; empty for the user's own connection.
    pub source: String,
    pub name: String,
    pub health: Health,
    /// The search limit of this address is used up until then.
    pub limited_until: Option<Instant>,
    pub usage: Vec<Usage>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub routes: Vec<RouteStatus>,
    /// Links whose list could not be read, and why.
    pub failed_lists: Vec<(String, String)>,
    /// Lines of the settings that no address in use comes from, and why.
    pub unused: Vec<(String, &'static str)>,
}

impl Network {
    /// Requests cannot be sent at all, and it is because of the proxies.
    pub fn problem(&self) -> Option<&'static str> {
        let down = |r: &RouteStatus| matches!(&r.health, Health::Down { until, .. } if *until > Instant::now());
        let proxies = !self.failed_lists.is_empty() || self.routes.iter().any(|r| !r.source.is_empty());
        (proxies && self.routes.iter().all(down)).then_some("No connection works. The Proxies tab of the settings tells why.")
    }
}
