//! One address: whether it works, and how much of its limits is used up.

use super::answer::TradeError;
use super::proxy::Proxy;
use super::ratelimit::{Next, RateGate};
use super::Health;
use crate::retry::pause;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Pauses before an address that does not work is checked again, in seconds.
const OWN_PAUSES: [u64; 4] = [5, 15, 30, 60];
pub(super) const PROXY_PAUSES: [u64; 4] = [60, 300, 900, 1800];
/// Refused requests are counted too, so an address that is refused stays silent for longer.
pub(super) const REFUSED_PAUSES: [u64; 3] = [300, 1800, 7200];

/// How soon to look again when nobody knows how long something takes: a check, or an answer that will tell
/// whether there is room for another request.
pub(super) const SOON: Duration = Duration::from_millis(400);

/// Every kind of request has a limit of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Search,
    Fetch,
}

/// Where requests are sent from.
pub struct Address {
    /// `None` is the user's own connection.
    pub(super) proxy: Option<Proxy>,
    pub agent: ureq::Agent,
}

impl Address {
    pub(super) fn is_own(&self) -> bool {
        self.proxy.is_none()
    }

    pub(super) fn name(&self) -> String {
        self.proxy.as_ref().map_or("Your own connection".into(), Proxy::name)
    }
}

fn agent(proxy: Option<ureq::Proxy>) -> ureq::Agent {
    // Schannel and the Windows certificate store.
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(if proxy.is_some() { 20 } else { 30 })))
        .timeout_connect(Some(Duration::from_secs(10)))
        // A new connection takes longer than the answer itself, so all that were used together are kept, and for
        // as long as a player may look at an item. With proxies every search goes to another one, so each of them is
        // silent for a while. Trade closes a silent one only after two minutes, and this ends well before that.
        .max_idle_age(Duration::from_secs(100))
        .max_idle_connections_per_host(8)
        .http_status_as_error(false)
        .user_agent(concat!("WaystonePricer/", env!("CARGO_PKG_VERSION")))
        .tls_config(tls);
    // Without a proxy of our own, the one from the environment variables is still respected.
    match proxy {
        Some(proxy) => config.proxy(Some(proxy)).build().into(),
        None => config.build().into(),
    }
}

/// The user's own connection.
pub fn own_agent() -> ureq::Agent {
    agent(None)
}

/// Whether an address works.
pub(super) struct Condition {
    pub(super) health: Health,
    /// Failures since the last search that has succeeded. Nothing else ends the row, because trade
    /// may refuse only the searches.
    pub(super) failures: usize,
    /// What was sent before this moment tells nothing new: requests that are on their way together fail
    /// together, and that is one failure.
    since: Instant,
    /// When it has stopped answering, if it has not answered since then. A refusal is an answer.
    pub(super) silent_since: Option<Instant>,
    /// It has worked at some time, so it is not simply a dead proxy.
    pub(super) has_worked: bool,
}

/// Whether something has begun to fail when the other did, or later: not every address is used all the time.
pub(super) fn is_together(since: Instant, other: Instant) -> bool {
    since + Duration::from_secs(120) >= other
}

impl Condition {
    pub(super) fn new(health: Health) -> Self {
        let has_worked = health == Health::Works;
        Self { health, failures: 0, since: Instant::now(), silent_since: None, has_worked }
    }

    /// Not used before its first check, which is due at once.
    pub(super) fn unchecked() -> Self {
        Self::new(Health::Down { until: Instant::now(), why: "Not checked yet".into() })
    }

    pub(super) fn succeeds(&mut self, sent: Instant) {
        if sent >= self.since {
            self.failures = 0;
        }
    }

    fn fails(&mut self, is_own: bool, sent: Instant, error: &TradeError) {
        let (pauses, why): (&[u64], &str) = match error {
            TradeError::Refused(_) if !is_own => (&REFUSED_PAUSES, "trade does not let this address in"),
            TradeError::Refused(why) => (&REFUSED_PAUSES, why),
            TradeError::Temporary(why) | TradeError::Rejected(why) => (if is_own { &OWN_PAUSES } else { &PROXY_PAUSES }, why),
            TradeError::Limited(_) => return, // the gate knows
        };
        if sent >= self.since {
            self.since = Instant::now();
            self.health = Health::Down { until: self.since + pause(pauses, self.failures), why: why.to_string() };
            self.failures += 1;
            let is_silent = matches!(error, TradeError::Temporary(_));
            self.silent_since = is_silent.then_some(self.silent_since.unwrap_or(self.since));
        }
    }

    /// Whether it is left alone because it does not answer.
    pub(super) fn is_silent(&self) -> bool {
        matches!(self.health, Health::Down { .. }) && self.silent_since.is_some()
    }

    /// Another address was silent since then, and what was sent from it at the moment `back` was answered. So it was the
    /// connection of the player, and this address may be all right too. But one that was silent long before that keeps
    /// its pause, and so does one that was silent even afterwards: some proxies are simply dead.
    pub(super) fn look_again(&mut self, silent_since: Instant, back: Instant) {
        if self.since < back && self.silent_since.is_some_and(|since| is_together(since, silent_since)) {
            self.check_until(Instant::now());
        }
    }

    /// If it does not work, it is checked at this moment or sooner.
    pub(super) fn check_until(&mut self, at: Instant) {
        if let Health::Down { until, .. } = &mut self.health {
            *until = (*until).min(at);
        }
    }
}

/// What is known about one address.
pub(super) struct Route {
    pub(super) address: Arc<Address>,
    /// The line of the settings it comes from; empty for the user's own connection.
    pub(super) source: String,
    pub(super) name: String,
    gates: [RateGate; 2],
    /// How often something without a limit could not be read from it, although it may do for a search.
    pub(super) cut_off: usize,
    pub(super) condition: Condition,
}

impl Route {
    /// `None` when there cannot be such a proxy.
    pub(super) fn new(proxy: Option<&Proxy>) -> Option<Self> {
        let agent = agent(proxy.map(Proxy::connect).transpose().ok()?);
        let address = Address { proxy: proxy.cloned(), agent };
        Some(Self {
            source: String::new(),
            name: address.name(),
            gates: Default::default(),
            cut_off: 0,
            condition: if address.is_own() { Condition::new(Health::Works) } else { Condition::unchecked() },
            address: Arc::new(address),
        })
    }

    pub(super) fn gate(&self, kind: Kind) -> &RateGate {
        &self.gates[kind as usize]
    }

    pub(super) fn gate_mut(&mut self, kind: Kind) -> &mut RateGate {
        &mut self.gates[kind as usize]
    }

    pub(super) fn block(&mut self, until: f64) {
        self.gates.iter_mut().for_each(|gate| gate.block(until));
    }

    /// When it may be used, or `None` if it does not work.
    pub(super) fn free_at(&self, kind: Kind, now: f64) -> Option<f64> {
        let soon = now + SOON.as_secs_f64();
        let start = match self.condition.health {
            Health::Works => now,
            Health::Checking => soon,
            Health::Down { .. } => return None,
        };
        Some(match self.gate(kind).next_allowed(start) {
            Next::Now => start,
            Next::At(at) => at,
            Next::AfterAnswer => soon,
        })
    }

    pub(super) fn fails(&mut self, sent: Instant, error: &TradeError) {
        self.condition.fails(self.address.is_own(), sent, error);
    }

    /// A check has ended, unless there is no need for it any more. If the address was silent and works again, this
    /// returns since when it was silent.
    pub(super) fn hear_check(&mut self, sent: Instant, answer: Result<(), TradeError>) -> Option<Instant> {
        if self.condition.health != Health::Checking {
            return None;
        }
        self.condition.health = Health::Works;
        if let Err(error) = answer {
            self.fails(sent, &error);
            return None;
        }
        self.condition.has_worked = true;
        self.condition.silent_since.take()
    }
}
