//! The addresses that requests are sent from: the user's own connection and proxies.
//!
//! Trade counts requests for every IP address separately, so every address has its own gate and its
//! own state, and none of them ever goes over its limit. A proxy that does not work is left alone
//! and checked again in the background, so a dead one never holds up a price.

use crate::ratelimit::{RateGate, Usage};
use crate::settings::Settings;
use crate::trade::{judge, receive, TradeError};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::ProxyProtocol;

/// How many addresses one request may be tried from before the player is told that it has failed.
const MOST_TRIED: usize = 3;
/// More would only be more passwords to look after: with a hundred, the limit is not felt at all.
pub const MOST_PROXIES: usize = 100;
/// Pauses before an address that does not work is checked again, in seconds.
const OWN_PAUSES: [u64; 4] = [5, 15, 30, 60];
const PROXY_PAUSES: [u64; 4] = [60, 300, 900, 1800];
/// GGG counts refused requests, so an address that is refused stays silent for longer.
const REFUSED_PAUSES: [u64; 3] = [300, 1800, 7200];
/// Why a proxy is not used.
pub const TOO_MANY: &str = "At most 100 proxies are used at a time";
/// How soon to look whether a check that is still going on has finished.
const CHECK_POLL: Duration = Duration::from_millis(400);

// ---------- what the user writes ----------

/// One line of the proxy settings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Proxy(Proxy),
    /// A link to a text file with a proxy on every line.
    List(String),
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Proxy {
    protocol: ProxyProtocol,
    host: String,
    port: u16,
    /// The name and the password.
    login: Option<(String, String)>,
}

/// The password never gets into a message or a log.
impl std::fmt::Debug for Proxy {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.name())
    }
}

const FORMAT: &str = "Write it as host:port, host:port:user:password or socks5://user:password@host:port";

impl Source {
    /// The error is a sentence for the settings page.
    pub fn parse(line: &str) -> Result<Self, &'static str> {
        let line = line.trim();
        if let Some((scheme, rest)) = line.split_once("://") {
            let path = rest.split_once('/').map_or("", |(_, path)| path);
            if scheme.to_lowercase().starts_with("http") && !path.is_empty() {
                return match line.parse::<ureq::http::Uri>() {
                    Ok(uri) if uri.host().is_some() => Ok(Self::List(line.to_string())),
                    _ => Err("This is not a complete link"),
                };
            }
        }
        Proxy::parse(line).map(Self::Proxy)
    }

    /// What the interface calls it. Links and passwords are secrets, so neither is shown.
    pub fn name(&self) -> String {
        match self {
            Self::Proxy(proxy) => proxy.name(),
            Self::List(link) => link.parse::<ureq::http::Uri>().ok().and_then(|u| u.host().map(str::to_string)).unwrap_or_default(),
        }
    }

    /// How it is written to the settings, always in the same way.
    pub fn text(&self) -> String {
        match self {
            Self::Proxy(proxy) => proxy.text(),
            Self::List(link) => link.clone(),
        }
    }
}

impl Proxy {
    fn parse(line: &str) -> Result<Self, &'static str> {
        let (protocol, rest) = match line.split_once("://") {
            Some((scheme, rest)) => (protocol(scheme).ok_or("Only HTTP and SOCKS proxies are supported")?, rest),
            None => (ProxyProtocol::Http, line),
        };
        let rest = rest.trim_end_matches('/');
        if rest.is_empty() || rest.contains(char::is_whitespace) {
            return Err(FORMAT);
        }
        let encoded = line.contains("://");
        let parts: Vec<&str> = rest.splitn(4, ':').collect();
        // user:password@host:port, where the password itself may contain any of these signs. So may the
        // login in host:port:user:password, which is told by its beginning.
        let address_first = |parts: &[&str]| parts.len() == 4 && parts[0].contains('.') && address_of(&parts[..2].join(":")).is_some();
        if let Some((login, address)) = rest.rsplit_once('@').filter(|_| encoded || !address_first(&parts)) {
            if let Some((host, port)) = address_of(address) {
                let (user, password) = login.split_once(':').unwrap_or((login, ""));
                let decode = |s: &str| if encoded { percent_decoded(s) } else { Some(s.to_string()) };
                let login = decode(user).zip(decode(password)).ok_or(FORMAT)?;
                return Ok(Self { protocol, host, port, login: Some(login) });
            }
        }
        if let Some((host, port)) = address_of(rest) {
            return Ok(Self { protocol, host, port, login: None });
        }
        // host:port:user:password, the way most sellers write it, or the other way round
        let [a, b, c, d] = parts[..] else { return Err(FORMAT) };
        let (address, login) = match (address_of(&format!("{a}:{b}")), address_of(&format!("{c}:{d}"))) {
            // A name with a number for a password looks like an address too, but has no dot.
            (Some(first), Some(last)) if !first.0.contains('.') && last.0.contains('.') => (last, (a, b)),
            (Some(first), _) => (first, (c, d)),
            (None, Some(last)) => (last, (a, b)),
            _ => return Err(FORMAT),
        };
        Ok(Self { protocol, host: address.0, port: address.1, login: Some((login.0.into(), login.1.into())) })
    }

    fn name(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    fn text(&self) -> String {
        let login = match &self.login {
            Some((user, password)) => format!("{}:{}@", percent_encoded(user), percent_encoded(password)),
            None => String::new(),
        };
        format!("{}://{login}{}", scheme(self.protocol), self.name())
    }

    /// Several logins at one address usually lead to different ones, so the login is a part of the name.
    fn full_name(&self) -> String {
        match &self.login {
            Some((user, _)) => format!("{} ({user})", self.name()),
            None => self.name(),
        }
    }

    fn connect(&self) -> Result<ureq::Proxy, ureq::Error> {
        // The proxy looks the address of trade up itself, except where the protocol cannot do that.
        let mut builder = ureq::Proxy::builder(self.protocol).host(&self.host).port(self.port);
        if let Some((user, password)) = &self.login {
            builder = builder.username(user).password(password);
        }
        builder.build()
    }
}

fn protocol(scheme: &str) -> Option<ProxyProtocol> {
    Some(match scheme.to_lowercase().as_str() {
        "http" => ProxyProtocol::Http,
        "https" => ProxyProtocol::Https,
        "socks4" => ProxyProtocol::Socks4,
        "socks4a" => ProxyProtocol::Socks4A,
        // Plain socks5 would look the address of trade up here and tell the provider about it.
        "socks" | "socks5" | "socks5h" => ProxyProtocol::Socks5h,
        _ => return None,
    })
}

fn scheme(protocol: ProxyProtocol) -> &'static str {
    match protocol {
        ProxyProtocol::Https => "https",
        ProxyProtocol::Socks4 => "socks4",
        ProxyProtocol::Socks4A => "socks4a",
        ProxyProtocol::Socks5 | ProxyProtocol::Socks5h => "socks5",
        _ => "http",
    }
}

/// `host:port` or `[::1]:port`.
fn address_of(text: &str) -> Option<(String, u16)> {
    let (host, port) = text.rsplit_once(':')?;
    let port = port.parse().ok().filter(|p| *p > 0)?;
    let bare = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
    let valid = match bare {
        Some(ip) => ip.parse::<std::net::Ipv6Addr>().is_ok(),
        None => !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')),
    };
    valid.then(|| (host.to_string(), port))
}

fn percent_encoded(text: &str) -> String {
    crate::trade::encode(text)
}

fn percent_decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
        match (first, hex(tail.first()), hex(tail.get(1))) {
            (b'%', Some(high), Some(low)) => {
                bytes.push((high * 16 + low) as u8);
                rest = &tail[2..];
            }
            _ => {
                bytes.push(*first);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).ok()
}

/// Reads a pasted list. Returns the good lines without repetitions, and the bad ones with the reason
/// why the first of them is bad.
pub fn read_sources(text: &str) -> (Vec<Source>, Vec<String>, Option<&'static str>) {
    let (mut good, mut bad, mut why) = (Vec::new(), Vec::new(), None);
    let mut known = HashSet::new(); // public lists have thousands of lines
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        match Source::parse(line) {
            Ok(source) => {
                if known.insert(source.clone()) {
                    good.push(source);
                }
            }
            Err(reason) => {
                why.get_or_insert(reason);
                bad.push(line.to_string());
            }
        }
    }
    (good, bad, why)
}

// ---------- the state of an address ----------

/// The part of the settings that decides where requests are sent from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub own: bool,
    pub proxies: Vec<String>,
}

impl Connection {
    pub fn of(settings: &Settings) -> Self {
        Self { own: settings.own_connection, proxies: settings.proxies.clone() }
    }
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
        (proxies && self.routes.iter().all(down)).then_some("No connection works right now. The Proxies tab of the settings tells why.")
    }
}

struct Condition {
    health: Health,
    /// Failures since the last search that has succeeded. Nothing else ends the row, because trade
    /// may refuse only the searches.
    failures: usize,
}

impl Default for Condition {
    fn default() -> Self {
        Self { health: Health::Works, failures: 0 }
    }
}

/// One address with its own limits.
pub struct Route {
    /// `None` is the user's own connection.
    proxy: Option<Proxy>,
    source: String,
    pub name: String,
    pub agent: ureq::Agent,
    search: RateGate,
    fetch: RateGate,
    /// How often it has started to send something and has not finished.
    cut_off: usize,
    /// Shared with the thread that checks the address.
    condition: Arc<Mutex<Condition>>,
}

/// Every kind of request has a limit of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Search,
    Fetch,
}

/// Who answers a request that has no limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Server {
    Trade,
    /// What it thinks of an address says nothing about trade.
    Other,
}

/// Finds out whether one address works. May run in any thread.
pub type Check = Box<dyn FnOnce() + Send>;

pub type Response = ureq::http::Response<ureq::Body>;

/// A request that did not succeed.
struct Failure {
    error: TradeError,
    /// The address is to blame, so another one may do better.
    address: bool,
}

const OWN_NAME: &str = "Your own connection";

fn agent(proxy: Option<ureq::Proxy>) -> ureq::Agent {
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
    fn new(proxy: Option<&Proxy>) -> Option<Self> {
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

    fn is_own(&self) -> bool {
        self.proxy.is_none()
    }

    fn condition(&self) -> MutexGuard<'_, Condition> {
        self.condition.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn gate(&self, kind: Kind) -> &RateGate {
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
    fn send(&mut self, kind: Kind, started: Instant, request: Request) -> Result<String, Failure> {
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

/// Gets the address it has to be sent from.
pub type Request<'a> = &'a dyn Fn(&Route) -> Result<Response, ureq::Error>;

fn unchecked() -> Health {
    Health::Down { until: Instant::now(), why: "Not checked yet".into() }
}

fn header<'a>(response: &'a Response, name: &str) -> &'a str {
    response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}

fn offline(error: &ureq::Error) -> TradeError {
    TradeError::Temporary(format!("no connection ({})", reason(error)))
}

fn cut_off(error: &ureq::Error) -> TradeError {
    TradeError::Temporary(format!("the response was cut off ({})", reason(error)))
}

/// The pauses grow with every failure in a row, up to the last one.
fn pause(pauses: &[u64], failures: usize) -> Duration {
    Duration::from_secs(pauses[failures.min(pauses.len() - 1)])
}

impl Condition {
    fn fails(&mut self, own: bool, error: &TradeError) {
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

struct List {
    link: String,
    proxies: Vec<Proxy>,
    failures: usize,
    problem: Option<String>,
    /// When to read it, or `None` once that is done.
    due: Option<Instant>,
    /// What a thread has just read, until it is put to use.
    answer: Arc<Mutex<Option<Result<String, TradeError>>>>,
}

impl List {
    fn new(link: String) -> Self {
        Self { link, proxies: Vec::new(), failures: 0, problem: None, due: Some(Instant::now()), answer: Arc::default() }
    }

    /// Puts the answer to use. When the list cannot be read any more, the proxies already known stay.
    fn use_answer(&mut self) -> bool {
        let Some(answer) = self.answer.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
        let why = match answer {
            Ok(text) => {
                let proxies = read_sources(&text).0.into_iter().filter_map(|s| if let Source::Proxy(p) = s { Some(p) } else { None });
                let proxies: Vec<Proxy> = proxies.collect();
                if !proxies.is_empty() {
                    (self.proxies, self.failures, self.problem, self.due) = (proxies, 0, None, None);
                    return true;
                }
                "there are no proxies in it".to_string()
            }
            Err(TradeError::Temporary(why) | TradeError::Rejected(why) | TradeError::Refused(why)) => why,
            Err(TradeError::Limited(_)) => "not now".into(),
        };
        self.due = Some(Instant::now() + pause(&PROXY_PAUSES, self.failures));
        self.failures += 1;
        self.problem = Some(why);
        true
    }
}

/// All addresses in use.
pub struct Routes {
    started: Instant,
    connection: Connection,
    routes: Vec<Route>,
    lists: Vec<List>,
    unused: Vec<(String, &'static str)>,
    /// Addresses taken out of use. Trade still remembers their requests, so they are remembered here
    /// too, in case one of them comes back.
    retired: Vec<Route>,
    /// Loads a proxy list; replaced in tests.
    load_list: fn(&str) -> Result<String, TradeError>,
}

impl Default for Routes {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            connection: Connection { own: true, proxies: Vec::new() },
            routes: Route::new(None).into_iter().collect(),
            lists: Vec::new(),
            unused: Vec::new(),
            retired: Vec::new(),
            load_list,
        }
    }
}

/// The link leads to the seller of the proxies, so this always uses the user's own connection.
fn load_list(link: &str) -> Result<String, TradeError> {
    let failed = |why: String| TradeError::Temporary(why);
    let mut response = agent(None).get(link).call().map_err(|e| failed(reason(&e)))?;
    if !response.status().is_success() {
        return Err(failed(format!("the site answered {}", response.status().as_u16())));
    }
    response.body_mut().with_config().limit(1024 * 1024).read_to_string().map_err(|e| failed(reason(&e)))
}

impl Routes {
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn instant(&self, seconds: f64) -> Instant {
        self.started + Duration::from_secs_f64(seconds)
    }

    /// Uses these addresses from now on. What is known about those that stay is kept.
    pub fn connect(&mut self, connection: &Connection) {
        self.connection = connection.clone();
        let mut old = std::mem::take(&mut self.lists);
        for text in &connection.proxies {
            if let Ok(Source::List(link)) = Source::parse(text) {
                let known = old.iter().position(|l| l.link == link).map(|i| old.swap_remove(i));
                self.lists.push(known.unwrap_or_else(|| List::new(link)));
            }
        }
        self.arrange();
    }

    /// Checks every proxy and reads every list again.
    pub fn check_all(&mut self) {
        let now = Instant::now();
        for list in &mut self.lists {
            (list.due, list.failures) = (Some(now), 0);
        }
        for route in self.routes.iter().filter(|r| !r.is_own()) {
            let mut condition = route.condition();
            if condition.health != Health::Checking {
                *condition = Condition { health: unchecked(), failures: 0 };
            }
        }
    }

    /// Makes `routes` follow the settings and the lists that have been read.
    fn arrange(&mut self) {
        self.retired.append(&mut self.routes);
        let mut take = |source: &str, proxy: Option<&Proxy>| {
            let known = self.retired.iter().position(|r| r.proxy.as_ref() == proxy);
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
                if routes.iter().any(|r| r.proxy.as_ref() == Some(proxy)) {
                    why = why.or(Some("already used by another line"));
                } else if routes.iter().filter(|r| !r.is_own()).count() >= MOST_PROXIES {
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
            if route.is_own() {
                // Without proxies the pricing thread itself decides when to try again and tells why. A
                // check that is still going on must not interfere, so this is a new condition.
                route.condition = Arc::default();
            }
        }
        let names: Vec<String> = routes.iter().filter_map(|r| Some(r.proxy.as_ref()?.name())).collect();
        for route in &mut routes {
            if let Some(proxy) = &route.proxy {
                let name = proxy.name();
                let repeated = names.iter().filter(|n| **n == name).count() > 1;
                route.name = if repeated { proxy.full_name() } else { name };
            }
        }
        self.routes = routes;
    }

    // ---------- checks ----------

    /// When something has to be checked or read again.
    pub fn next_check(&self) -> Option<Instant> {
        let checks = self.routes.iter().filter_map(|r| match r.condition().health {
            Health::Down { until, .. } => Some(until),
            _ => None,
        });
        checks.chain(self.lists.iter().filter_map(|l| l.due)).min()
    }

    /// Everything that is due to be checked or read. `test` is a request that costs nothing.
    pub fn checks(&mut self, test: fn(&ureq::Agent) -> Result<(), TradeError>) -> Vec<Check> {
        let now = Instant::now();
        let mut checks: Vec<Check> = Vec::new();
        for list in self.lists.iter_mut().filter(|l| l.due.is_some_and(|at| at <= now)) {
            list.due = None;
            let (load, link, answer) = (self.load_list, list.link.clone(), list.answer.clone());
            checks.push(Box::new(move || {
                let text = load(&link);
                *answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
            }));
        }
        for route in &self.routes {
            let mut condition = route.condition();
            if !matches!(condition.health, Health::Down { until, .. } if until <= now) {
                continue;
            }
            condition.health = Health::Checking;
            let (agent, shared, own) = (route.agent.clone(), route.condition.clone(), route.is_own());
            checks.push(Box::new(move || {
                let answer = test(&agent);
                let mut condition = shared.lock().unwrap_or_else(|e| e.into_inner());
                match &answer {
                    Err(error) if !matches!(error, TradeError::Limited(_)) => condition.fails(own, error),
                    _ => condition.health = Health::Works,
                }
            }));
        }
        checks
    }

    /// The connection for something that has no limit and can wait: the own one if it is in use.
    pub fn any_agent(&self) -> Option<ureq::Agent> {
        let works = |r: &&Route| r.condition().health == Health::Works;
        self.routes.iter().filter(works).min_by_key(|r| !r.is_own()).map(|r| r.agent.clone())
    }

    // ---------- requests ----------

    /// When this address may be used, or `None` if it does not work.
    fn free_at(route: &Route, kind: Kind, now: f64) -> Option<f64> {
        let soon = match route.condition().health {
            Health::Works => now,
            Health::Checking => now + CHECK_POLL.as_secs_f64(),
            Health::Down { .. } => return None,
        };
        Some(route.gate(kind).next_allowed(soon))
    }

    /// The working address that is free first; among several, the one that has been used the least.
    fn best(&self, kind: Kind, now: f64) -> Option<(f64, usize)> {
        let free = self.routes.iter().enumerate().filter_map(|(i, r)| Some((Self::free_at(r, kind, now)?, r.gate(kind).load(now), i)));
        free.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|(at, _, i)| (at, i))
    }

    /// Sends a limited request from whichever address is free. Never waits: when none is, the caller
    /// decides what to do in the meantime.
    pub fn send(&mut self, kind: Kind, request: Request) -> Result<String, TradeError> {
        for _ in 0..MOST_TRIED {
            let now = self.now();
            let Some((_, index)) = self.best(kind, now).filter(|(at, _)| *at <= now) else { break };
            let answer = self.routes[index].send(kind, self.started, request);
            if let Some(done) = self.note(index, Some(kind), answer) {
                return done;
            }
        }
        // None of this is the end: another address will be free soon, or its check may help.
        Err(match self.best(kind, self.now()) {
            Some((at, _)) => TradeError::Limited(self.instant(at)),
            None => self.nothing_works(),
        })
    }

    /// Reads something that has no limit. The user's own connection comes first: it is faster, and
    /// proxies are often paid for by the megabyte.
    pub fn read(&mut self, server: Server, request: Request) -> Result<String, TradeError> {
        let mut tried = Vec::new();
        let mut problem = None;
        for _ in 0..MOST_TRIED {
            let working = self.routes.iter().enumerate();
            let working = working.filter(|(i, r)| !tried.contains(i) && r.condition().health == Health::Works);
            let Some((index, _)) = working.min_by_key(|(_, r)| (!r.is_own(), r.cut_off)) else { break };
            tried.push(index);
            let answer = match request(&self.routes[index]) {
                Ok(response) => {
                    let status = response.status().as_u16();
                    match receive(response) {
                        Ok(body) => judge(status, body).map_err(|error| {
                            // Trade may refuse one address and answer another.
                            let refused = server == Server::Trade && matches!(error, TradeError::Refused(_));
                            Failure { error, address: refused && self.routes.len() > 1 }
                        }),
                        // Too slow for something this large, but it may still do for a search.
                        Err(e) => {
                            self.routes[index].cut_off += 1;
                            problem = Some(cut_off(&e));
                            continue;
                        }
                    }
                }
                Err(e) => Err(Failure { error: offline(&e), address: true }),
            };
            if let Some(done) = self.note(index, None, answer) {
                return done;
            }
        }
        Err(problem.unwrap_or_else(|| self.nothing_works()))
    }

    /// Remembers what an answer tells about the address. `None`: another one may do better.
    fn note(&mut self, index: usize, kind: Option<Kind>, answer: Result<String, Failure>) -> Option<Result<String, TradeError>> {
        let now = self.now();
        let only = self.routes.len() == 1;
        let route = &mut self.routes[index];
        match answer {
            Ok(body) => {
                if kind == Some(Kind::Search) {
                    route.condition().failures = 0;
                }
                Some(Ok(body))
            }
            Err(Failure { error, address: false }) => Some(Err(error)),
            // With nothing to switch to, the pricing thread itself knows best when to try again.
            Err(Failure { error, .. }) if only && route.is_own() => {
                if matches!(error, TradeError::Refused(_)) {
                    let until = now + REFUSED_PAUSES[0] as f64;
                    route.search.block(until);
                    route.fetch.block(until);
                }
                Some(Err(error))
            }
            Err(Failure { error, .. }) => {
                let own = route.is_own();
                route.condition().fails(own, &error);
                None
            }
        }
    }

    /// Nothing can be sent now; says when to try again.
    fn nothing_works(&self) -> TradeError {
        let soon = Instant::now() + CHECK_POLL;
        let down = |r: &Route| matches!(r.condition().health, Health::Down { .. });
        if !self.routes.iter().all(down) {
            return TradeError::Limited(soon);
        }
        // While a list is being read, there may be no addresses at all.
        TradeError::Limited(self.next_check().map_or(soon, |at| at.max(soon)))
    }

    /// Also starts using the lists that have been read since the last time.
    pub fn network(&mut self) -> Network {
        let read = self.lists.iter_mut().map(List::use_answer).filter(|new| *new).count();
        if read > 0 {
            self.arrange();
        }
        let now = self.now();
        let status = |r: &Route| {
            let free = r.search.next_allowed(now);
            RouteStatus {
                source: r.source.clone(),
                name: r.name.clone(),
                health: r.condition().health.clone(),
                limited_until: (free > now).then(|| self.instant(free)),
                usage: r.search.usage(now, |seconds| self.instant(seconds)),
            }
        };
        let failed = self.lists.iter().filter_map(|l| Some((l.link.clone(), l.problem.clone()?)));
        Network { routes: self.routes.iter().map(status).collect(), failed_lists: failed.collect(), unused: self.unused.clone() }
    }
}

/// The request has certainly not reached trade, so it does not count towards the limit.
fn not_delivered(error: &ureq::Error) -> bool {
    use std::io::ErrorKind::{ConnectionRefused, PermissionDenied};
    match error {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::ConnectProxyFailed(_) | ureq::Error::NativeTls(_) => true,
        ureq::Error::Timeout(limit) => *limit == ureq::Timeout::Connect,
        ureq::Error::Io(e) => matches!(e.kind(), ConnectionRefused | PermissionDenied) || e.raw_os_error() == Some(NO_SUCH_HOST),
        _ => false,
    }
}

const NO_SUCH_HOST: i32 = 11001; // WSAHOST_NOT_FOUND

/// A short reason in words, without the address and the password of the proxy.
pub fn reason(error: &ureq::Error) -> String {
    use std::io::ErrorKind::PermissionDenied;
    match error {
        ureq::Error::HostNotFound => "the address was not found".into(),
        ureq::Error::Io(e) if e.raw_os_error() == Some(NO_SUCH_HOST) => "the address was not found".into(),
        ureq::Error::Io(e) if e.kind() == PermissionDenied => "the proxy does not accept the login".into(),
        ureq::Error::Io(e) => e.kind().to_string(),
        ureq::Error::ConnectionFailed => "could not connect".into(),
        ureq::Error::Timeout(_) => "no answer in time".into(),
        ureq::Error::ConnectProxyFailed(why) if why.contains("407") => "the proxy does not accept the login".into(),
        ureq::Error::ConnectProxyFailed(why) => match why.rsplit(|c: char| !c.is_ascii_digit()).next() {
            Some(status) if status.len() == 3 => format!("the proxy answered {status}"),
            _ => "this is not an HTTP proxy, or it is out of order".into(),
        },
        ureq::Error::Protocol(_) => "this is not an HTTP proxy, or it is out of order".into(),
        ureq::Error::NativeTls(_) => "no secure connection".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn proxy(line: &str) -> Proxy {
        match Source::parse(line) {
            Ok(Source::Proxy(proxy)) => proxy,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn proxies_are_read_the_way_people_write_them() {
        for (line, text) in [
            ("10.0.0.1:8080", "http://10.0.0.1:8080"),
            ("10.0.0.1:8080:me:secret", "http://me:secret@10.0.0.1:8080"),
            ("me:secret:10.0.0.1:8080", "http://me:secret@10.0.0.1:8080"),
            ("me:12345:gate.example.com:8080", "http://me:12345@gate.example.com:8080"),
            ("me:p@ss:w%rd@gate.example.com:80", "http://me:p%40ss%3Aw%25rd@gate.example.com:80"),
            (" SOCKS5://me:p%40ss@gate.example.com:1080/ ", "socks5://me:p%40ss@gate.example.com:1080"),
            ("socks4://10.0.0.1:1080", "socks4://10.0.0.1:1080"),
            ("[::1]:3128", "http://[::1]:3128"),
            ("10.0.0.1:8080:me@mail.com:secret", "http://me%40mail.com:secret@10.0.0.1:8080"),
            ("10.0.0.1:8080:me@mail.com:12345", "http://me%40mail.com:12345@10.0.0.1:8080"),
            ("localhost:8080:me:p@ss", "http://me:p%40ss@localhost:8080"),
            ("me:12345:x@gate.example.com:80", "http://me:12345%3Ax@gate.example.com:80"),
        ] {
            assert_eq!(proxy(line).text(), text);
            assert_eq!(proxy(text), proxy(line), "read back");
            assert!(proxy(line).connect().is_ok(), "{line}");
        }
        for bad in ["", "host", "host:0", "host:99999", "ftp://host:21", "two words:80", "http://", "a:b:c:d", "a:b:c"] {
            assert!(Source::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn passwords_and_links_are_never_shown() {
        let source = Source::parse("me:secret@10.0.0.1:80").unwrap();
        assert_eq!((source.name().as_str(), format!("{source:?}").contains("secret")), ("10.0.0.1:80", false));
        let list = Source::parse("https://proxies.example.com/list/token123?plan=1").unwrap();
        assert_eq!((&list, list.name().as_str()), (&Source::List(list.text()), "proxies.example.com"));
    }

    #[test]
    fn a_pasted_list_keeps_only_the_lines_to_correct() {
        let (good, bad, why) = read_sources("10.0.0.1:80:me:secret\r\n\r\n# mine\n10.0.0.1:80:me:secret\nwrong line\n10.0.0.2:80\n");
        assert_eq!((good.len(), bad, why), (2, vec!["wrong line".to_string()], Some(FORMAT)));
    }

    // ---- several addresses ----

    const LIMITS: &str = "5:10:60";

    fn answer(status: u16, headers: &[(&str, &str)]) -> Result<Response, ureq::Error> {
        let mut response = ureq::http::Response::builder().status(status);
        for (name, value) in headers {
            response = response.header(*name, *value);
        }
        Ok(response.body(ureq::Body::builder().data("{}")).unwrap())
    }

    fn routes(own: bool, proxies: &[&str]) -> Routes {
        let mut routes = Routes { load_list: |_| Ok("10.0.0.8:80\n10.0.0.9:80".into()), ..Default::default() };
        routes.connect(&Connection { own, proxies: proxies.iter().map(|p| Source::parse(p).unwrap().text()).collect() });
        routes
    }

    /// The same, with every list read and every proxy checked.
    fn working(own: bool, proxies: &[&str]) -> Routes {
        let mut routes = routes(own, proxies);
        check(&mut routes);
        routes
    }

    fn check(routes: &mut Routes) {
        while routes.next_check().is_some_and(|at| at <= Instant::now()) {
            routes.checks(|_| Ok(())).into_iter().for_each(|check| check());
            routes.network();
        }
    }

    /// Sends one search and returns the addresses it was tried from.
    fn search(routes: &mut Routes, reply: &dyn Fn(&str) -> Result<Response, ureq::Error>) -> (Vec<String>, Result<String, TradeError>) {
        let tried = RefCell::new(Vec::new());
        let result = routes.send(Kind::Search, &|route| {
            tried.borrow_mut().push(route.name.clone());
            reply(&route.name)
        });
        (tried.into_inner(), result)
    }

    fn state<'a>(network: &'a Network, name: &str) -> &'a RouteStatus {
        network.routes.iter().find(|r| r.name == name).unwrap()
    }

    #[test]
    fn requests_are_spread_and_no_address_goes_over_its_limit() {
        let mut routes = working(true, &["10.0.0.1:80", "10.0.0.2:80"]);
        let counts = RefCell::new(std::collections::HashMap::new());
        let reply = |name: &str| {
            let mut counts = counts.borrow_mut();
            let count: &mut u32 = counts.entry(name.to_string()).or_default();
            *count += 1;
            answer(200, &[("x-rate-limit-rules", "Ip"), ("x-rate-limit-ip", LIMITS), ("x-rate-limit-ip-state", &format!("{count}:10:0"))])
        };
        for _ in 0..12 {
            assert!(search(&mut routes, &reply).1.is_ok());
        }
        // Four of five on every address, and then all of them have to wait.
        let (tried, result) = search(&mut routes, &reply);
        assert!(tried.is_empty() && matches!(result, Err(TradeError::Limited(_))));
        assert!(counts.borrow().len() == 3 && counts.borrow().values().all(|n| *n == 4));
        assert!(routes.network().routes.iter().all(|r| r.limited_until.is_some() && r.usage[0].used(Instant::now()) == 4));
    }

    #[test]
    fn the_least_used_address_goes_first() {
        let mut routes = working(true, &["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"]);
        // Somebody else has already used the second address a lot.
        let state = |name: &str| if name == "10.0.0.1:80" { "9:300:0" } else { "1:300:0" };
        let reply = |name: &str| {
            answer(200, &[("x-rate-limit-rules", "Ip"), ("x-rate-limit-ip", "30:300:60"), ("x-rate-limit-ip-state", state(name))])
        };
        let mut order = Vec::new();
        for _ in 0..8 {
            order.extend(search(&mut routes, &reply).0);
        }
        assert_eq!(order[..4], [OWN_NAME, "10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80"]);
        assert!(!order[4..].contains(&"10.0.0.1:80".to_string()), "{order:?}");
    }

    #[test]
    fn a_limited_address_is_replaced_by_another() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        let reply = |name: &str| if name == OWN_NAME { answer(429, &[("retry-after", "60")]) } else { answer(200, &[]) };
        assert_eq!(search(&mut routes, &reply), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
        let network = routes.network();
        let left = state(&network, OWN_NAME).limited_until.unwrap() - Instant::now();
        assert!((55..=61).contains(&left.as_secs()) && state(&network, OWN_NAME).health == Health::Works);
        assert_eq!(state(&network, "10.0.0.1:80").limited_until, None);
        assert_eq!(search(&mut routes, &reply).0, ["10.0.0.1:80"]);
        // The limits of listings are counted separately.
        assert!(routes.send(Kind::Fetch, &|route| reply(&route.name)).is_ok());
    }

    #[test]
    fn an_address_that_fails_is_left_alone_until_its_check() {
        let mut routes = working(true, &["10.0.0.1:80", "10.0.0.2:80"]);
        routes.connect(&Connection { own: false, ..routes.connection.clone() });
        let reply = |name: &str| match name {
            "10.0.0.1:80" => Err(ureq::Error::ConnectionFailed),
            _ => answer(403, &[]),
        };
        let (tried, result) = search(&mut routes, &reply);
        assert_eq!(tried, ["10.0.0.1:80", "10.0.0.2:80"]);
        assert!(matches!(result, Err(TradeError::Limited(_))));
        let network = routes.network();
        assert!(network.problem().is_some());
        let wait = |name: &str| match &state(&network, name).health {
            Health::Down { until, why } => ((*until - Instant::now()).as_secs() + 1, why.clone()),
            other => panic!("{other:?}"),
        };
        assert_eq!(wait("10.0.0.1:80"), (60, "no connection (could not connect)".into()));
        assert_eq!(wait("10.0.0.2:80"), (300, "trade does not let this address in".into()));
        // Nothing is sent, and the queue learns when to come back.
        let (tried, result) = search(&mut routes, &reply);
        let Err(TradeError::Limited(until)) = result else { panic!("{result:?}") };
        assert!(tried.is_empty() && Some(until) == routes.next_check());

        routes.check_all();
        let checks = routes.checks(|_| Ok(()));
        assert_eq!(checks.len(), 2);
        // While a check is going on, the address is not used, but it will be soon.
        assert!(matches!(search(&mut routes, &reply).1, Err(TradeError::Limited(until)) if until <= Instant::now() + CHECK_POLL));
        checks.into_iter().for_each(|check| check());
        assert_eq!((routes.network().problem(), routes.next_check()), (None, None));
    }

    #[test]
    fn trouble_on_the_side_of_trade_is_not_the_fault_of_the_address() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        for (status, expected) in [(503, "trade answered 503"), (400, "trade answered 400")] {
            let (tried, result) = search(&mut routes, &|_| answer(status, &[]));
            assert_eq!(tried.len(), 1);
            assert!(matches!(result, Err(TradeError::Temporary(text) | TradeError::Rejected(text)) if text == expected));
        }
        assert!(routes.network().routes.iter().all(|r| r.health == Health::Works));
    }

    #[test]
    fn without_proxies_nothing_changes() {
        let mut routes = routes(true, &[]);
        // The pricing thread repeats failed requests by itself.
        assert!(matches!(search(&mut routes, &|_| Err(ureq::Error::HostNotFound)).1, Err(TradeError::Temporary(_))));
        assert_eq!((search(&mut routes, &|_| answer(200, &[])).0.len(), routes.next_check()), (1, None));
        // A refusal stops both kinds of requests.
        assert!(matches!(search(&mut routes, &|_| answer(403, &[])).1, Err(TradeError::Refused(_))));
        for kind in [Kind::Search, Kind::Fetch] {
            let result = routes.send(kind, &|_| panic!("must not be sent"));
            assert!(matches!(result, Err(TradeError::Limited(until)) if until > Instant::now() + Duration::from_secs(290)));
        }
        assert_eq!(routes.network().problem(), None);
    }

    #[test]
    fn repeated_failures_make_the_pauses_longer() {
        let mut routes = working(false, &["10.0.0.1:80"]);
        for expected in [300, 1800, 7200, 7200] {
            assert!(search(&mut routes, &|_| answer(403, &[])).1.is_err());
            let wait = routes.next_check().unwrap() - Instant::now();
            assert_eq!(wait.as_secs() + 1, expected);
            // The check asks only for the list of leagues, which trade gives to everybody.
            let mut condition = routes.routes[0].condition();
            let Health::Down { until, .. } = &mut condition.health else { panic!() };
            *until = Instant::now();
            drop(condition);
            check(&mut routes);
            assert!(routes.send(Kind::Fetch, &|_| answer(200, &[])).is_ok());
            assert!(routes.read(Server::Other, &|_| answer(200, &[])).is_ok());
        }
        assert!(search(&mut routes, &|_| answer(200, &[])).1.is_ok());
        assert_eq!(routes.routes[0].condition().failures, 0);
    }

    /// An answer that ends too early.
    fn broken() -> Result<Response, ureq::Error> {
        struct Broken;
        impl std::io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        Ok(Response::new(ureq::Body::builder().reader(Broken)))
    }

    #[test]
    fn an_answer_that_is_cut_off_is_asked_for_again_elsewhere() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        let reply = |name: &str| if name == OWN_NAME { broken() } else { answer(200, &[]) };
        assert_eq!(search(&mut routes, &reply), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
        assert!(matches!(state(&routes.network(), OWN_NAME).health, Health::Down { .. }));
        let mut routes = working(true, &[]);
        assert!(matches!(search(&mut routes, &reply).1, Err(TradeError::Temporary(_))));
        assert_eq!(routes.next_check(), None);
    }

    /// Reads something and returns the addresses it was tried from.
    fn read(
        routes: &mut Routes,
        server: Server,
        reply: &dyn Fn(&str) -> Result<Response, ureq::Error>,
    ) -> (Vec<String>, Result<String, TradeError>) {
        let tried = RefCell::new(Vec::new());
        let result = routes.read(server, &|route| {
            tried.borrow_mut().push(route.name.clone());
            reply(&route.name)
        });
        (tried.into_inner(), result)
    }

    #[test]
    fn what_has_no_limit_is_read_from_whoever_can() {
        let proxies = ["10.0.0.1:80", "10.0.0.2:80", "10.0.0.3:80", "10.0.0.4:80"];
        let mut routes = working(true, &proxies);
        // Trade refuses the own address, which another server does not have to know about.
        let refused = |name: &str| if name == OWN_NAME { answer(403, &[]) } else { answer(200, &[]) };
        assert!(matches!(read(&mut routes, Server::Other, &refused), (tried, Err(TradeError::Refused(_))) if tried == [OWN_NAME]));
        assert_eq!(state(&routes.network(), OWN_NAME).health, Health::Works);
        assert_eq!(read(&mut routes, Server::Trade, &refused), (vec![OWN_NAME.into(), "10.0.0.1:80".into()], Ok("{}".into())));
        assert!(matches!(state(&routes.network(), OWN_NAME).health, Health::Down { .. }));

        // Three of the proxies are too slow for this, so the fourth has its turn the next time.
        let mut routes = working(false, &proxies);
        let slow = |name: &str| if name == "10.0.0.4:80" { answer(200, &[]) } else { broken() };
        let (tried, result) = read(&mut routes, Server::Other, &slow);
        assert_eq!(tried, proxies[..3]);
        assert!(matches!(result, Err(TradeError::Temporary(_))));
        assert_eq!(read(&mut routes, Server::Other, &slow), (vec!["10.0.0.4:80".into()], Ok("{}".into())));
        assert!(routes.network().routes.iter().all(|r| r.health == Health::Works));

        // The own connection alone: the pricing thread hears the reason, and searches are not stopped.
        let mut routes = working(true, &[]);
        assert!(matches!(read(&mut routes, Server::Trade, &refused).1, Err(TradeError::Refused(_))));
        assert!(search(&mut routes, &|_| answer(200, &[])).1.is_ok());
    }

    #[test]
    fn the_own_connection_does_not_wait_for_a_check_without_proxies() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        assert!(search(&mut routes, &|name| if name == OWN_NAME { answer(403, &[]) } else { answer(200, &[]) }).1.is_ok());
        assert!(routes.next_check().is_some());
        routes.connect(&Connection { own: true, proxies: Vec::new() });
        assert_eq!((routes.next_check(), search(&mut routes, &|_| answer(200, &[])).0.len()), (None, 1));
    }

    #[test]
    fn lines_without_an_address_tell_why() {
        let link = "https://proxies.example.com/list/token"; // 10.0.0.8 and 10.0.0.9
        let mut routes = routes(true, &[link, "10.0.0.9:80"]);
        assert_eq!(routes.network().unused, []);
        check(&mut routes);
        assert_eq!(routes.network().unused, [("http://10.0.0.9:80".to_string(), "already used by another line")]);

        let many: Vec<String> = (0..=MOST_PROXIES).map(|n| format!("10.0.1.{n}:80")).collect();
        let mut routes = working(true, &many.iter().map(String::as_str).collect::<Vec<_>>());
        let network = routes.network();
        assert_eq!((network.routes.len(), network.unused), (MOST_PROXIES + 1, vec![("http://10.0.1.100:80".to_string(), TOO_MANY)]));
    }

    #[test]
    fn an_address_that_comes_back_keeps_its_limit() {
        let mut routes = working(true, &["10.0.0.1:80"]);
        let both = routes.connection.clone();
        for _ in 0..2 {
            let _ = search(&mut routes, &|_| answer(429, &[("retry-after", "60")]));
        }
        routes.connect(&Connection { own: true, proxies: Vec::new() });
        assert_eq!(routes.routes.len(), 1);
        routes.connect(&both);
        assert!(routes.network().routes.iter().all(|r| r.limited_until.is_some() && r.health == Health::Works));
    }

    #[test]
    fn a_list_is_read_from_its_link() {
        let link = "https://proxies.example.com/list/token";
        let mut routes = working(false, &[link, "10.0.0.9:80"]);
        let network = routes.network();
        let names: Vec<_> = network.routes.iter().map(|r| (r.name.as_str(), r.source == link)).collect();
        assert_eq!(names, [("10.0.0.8:80", true), ("10.0.0.9:80", true)]); // the repeated one is used once

        // When it cannot be read any more, the proxies already known stay.
        routes.load_list = |_| Err(TradeError::Temporary("the site answered 404".into()));
        routes.check_all();
        check(&mut routes);
        let network = routes.network();
        assert_eq!((network.routes.len(), &network.failed_lists[..]), (2, &[(link.to_string(), "the site answered 404".to_string())][..]));
        assert!(routes.next_check().is_some_and(|at| at > Instant::now()));
    }

    #[test]
    fn proxies_at_one_address_differ_by_login() {
        let mut routes = working(false, &["gate.example.com:80:first:x", "gate.example.com:80:second:x"]);
        let network = routes.network();
        let names: Vec<_> = network.routes.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["gate.example.com:80 (first)", "gate.example.com:80 (second)"]);
    }
}
