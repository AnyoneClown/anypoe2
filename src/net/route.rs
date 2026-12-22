//! One address with its own limits.

use super::answer::{cut_off, header, judge, not_delivered, offline, receive, Response, TradeError};
use super::proxy::Proxy;
use super::ratelimit::RateGate;
use super::Health;
use crate::retry::pause;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Pauses before an address that does not work is checked again, in seconds.
const OWN_PAUSES: [u64; 4] = [5, 15, 30, 60];
pub(super) const PROXY_PAUSES: [u64; 4] = [60, 300, 900, 1800];
/// GGG counts refused requests, so an address that is refused stays silent for longer.
pub(super) const REFUSED_PAUSES: [u64; 3] = [300, 1800, 7200];

pub(super) struct Condition {
    pub(super) health: Health,
    /// Failures since the last search that has succeeded. Nothing else ends the row, because trade
    /// may refuse only the searches.
    pub(super) failures: usize,
}

impl Default for Condition {
    fn default() -> Self {
        Self { health: Health::Works, failures: 0 }
    }
}

impl Condition {
    pub(super) fn fails(&mut self, own: bool, error: &TradeError) {
        let (pauses, why): (&[u64], &str) = match error {
            TradeError::Refused(_) if !own => (&REFUSED_PAUSES, "trade does not let this address in"),
            TradeError::Refused(why) => (&REFUSED_PAUSES, why),
            TradeError::Temporary(why) | TradeError::Rejected(why) => (if own { &OWN_PAUSES } else { &PROXY_PAUSES }, why),
            TradeError::Limited(_) => return, // the gate knows
        };
        self.health = Health::Down { until: Instant::now() + pause(pauses, self.failures), why: why.to_string() };
        self.failures += 1;
    }
}

/// One address with its own limits.
pub struct Route {
    /// `None` is the user's own connection.
    pub(super) proxy: Option<Proxy>,
    pub(super) source: String,
    pub(super) name: String,
    pub agent: ureq::Agent,
    pub(super) search: RateGate,
    pub(super) fetch: RateGate,
    /// How often it has started to send something and has not finished.
    pub(super) cut_off: usize,
    /// Shared with the thread that checks the address.
    pub(super) condition: Arc<Mutex<Condition>>,
}

/// Every kind of request has a limit of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Search,
    Fetch,
}

/// Gets the address it has to be sent from.
pub type Request<'a> = &'a dyn Fn(&Route) -> Result<Response, ureq::Error>;

/// A request that did not succeed.
pub(super) struct Failure {
    pub(super) error: TradeError,
    /// The address is to blame, so another one may do better.
    pub(super) address: bool,
}

pub(super) const OWN_NAME: &str = "Your own connection";

pub(super) fn agent(proxy: Option<ureq::Proxy>) -> ureq::Agent {
    // Schannel and the Windows certificate store.
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(if proxy.is_some() { 20 } else { 30 })))
        .timeout_connect(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .user_agent(concat!("WaystonePricer/", env!("CARGO_PKG_VERSION")))
        .tls_config(tls);
    // Without a proxy of our own, the one from the environment variables is still respected.
    match proxy {
        Some(proxy) => config.proxy(Some(proxy)).build().into(),
        None => config.build().into(),
    }
}

impl Route {
    pub(super) fn new(proxy: Option<&Proxy>) -> Option<Self> {
        let agent = agent(proxy.map(Proxy::connect).transpose().ok()?);
        // A proxy is not used before its first check, which is due at once.
        let health = if proxy.is_some() { unchecked() } else { Health::Works };
        Some(Self {
            proxy: proxy.cloned(),
            source: String::new(),
            name: OWN_NAME.into(),
            agent,
            search: RateGate::default(),
            fetch: RateGate::default(),
            cut_off: 0,
            condition: Arc::new(Mutex::new(Condition { health, failures: 0 })),
        })
    }

    pub(super) fn is_own(&self) -> bool {
        self.proxy.is_none()
    }

    pub(super) fn condition(&self) -> MutexGuard<'_, Condition> {
        self.condition.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn gate(&self, kind: Kind) -> &RateGate {
        match kind {
            Kind::Search => &self.search,
            Kind::Fetch => &self.fetch,
        }
    }

    fn gate_mut(&mut self, kind: Kind) -> &mut RateGate {
        match kind {
            Kind::Search => &mut self.search,
            Kind::Fetch => &mut self.fetch,
        }
    }

    /// The caller has already made sure that the limit allows a request.
    pub(super) fn send(&mut self, kind: Kind, started: Instant, request: Request) -> Result<String, Failure> {
        let now = || started.elapsed().as_secs_f64();
        self.gate_mut(kind).on_sent(now());
        let response = match request(self) {
            Ok(response) => response,
            Err(e) => {
                if not_delivered(&e) {
                    self.gate_mut(kind).on_not_delivered();
                }
                return Err(Failure { error: offline(&e), address: true });
            }
        };
        let status = response.status().as_u16();
        let retry_after = (status == 429).then(|| header(&response, "retry-after").parse().unwrap_or(60));
        let names = header(&response, "x-rate-limit-rules").to_lowercase();
        let joined = |suffix: &str| {
            let all: Vec<&str> = names.split(',').map(|n| header(&response, &format!("x-rate-limit-{}{suffix}", n.trim()))).collect();
            all.join(",")
        };
        let gate = self.gate_mut(kind);
        gate.on_response(now(), &joined(""), &joined("-state"), retry_after);
        if status == 429 {
            let until = started + Duration::from_secs_f64(gate.next_allowed(now()));
            return Err(Failure { error: TradeError::Limited(until), address: true });
        }
        let body = receive(response).map_err(|e| Failure { error: cut_off(&e), address: true })?;
        judge(status, body).map_err(|error| Failure { address: matches!(error, TradeError::Refused(_)), error })
    }
}

pub(super) fn unchecked() -> Health {
    Health::Down { until: Instant::now(), why: "Not checked yet".into() }
}
