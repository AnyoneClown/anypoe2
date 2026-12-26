//! A link to a list of proxies.

use super::answer::{reason, TradeError};
use super::proxy::{read_sources, Proxy, Source};
use super::route::{is_together, own_agent, PROXY_PAUSES};
use crate::retry::pause;
use std::time::Instant;

pub(super) struct List {
    pub(super) link: String,
    pub(super) proxies: Vec<Proxy>,
    pub(super) failures: usize,
    pub(super) problem: Option<String>,
    /// When to read it, or `None` once that is done.
    pub(super) due: Option<Instant>,
    /// When it could not be read for the first and for the last time in a row.
    failed: Option<(Instant, Instant)>,
}

impl List {
    pub(super) fn new(link: String) -> Self {
        Self { link, proxies: Vec::new(), failures: 0, problem: None, due: Some(Instant::now()), failed: None }
    }

    /// The same as for an address: the connection of the player was gone since then, and now it is back.
    pub(super) fn look_again(&mut self, silent_since: Instant, back: Instant) {
        if self.failed.is_some_and(|(first, last)| last < back && is_together(first, silent_since)) {
            self.due = self.due.map(|due| due.min(Instant::now()));
        }
    }

    /// When the list cannot be read any more, the proxies already known stay.
    pub(super) fn hear(&mut self, answer: Result<String, TradeError>) {
        let why = match answer {
            Ok(text) => {
                let proxies = read_sources(&text).0.into_iter().filter_map(|s| if let Source::Proxy(p) = s { Some(p) } else { None });
                let proxies: Vec<Proxy> = proxies.collect();
                if !proxies.is_empty() {
                    (self.proxies, self.failures, self.problem, self.due) = (proxies, 0, None, None);
                    self.failed = None;
                    return;
                }
                "there are no proxies in it".to_string()
            }
            Err(TradeError::Temporary(why) | TradeError::Rejected(why) | TradeError::Refused(why)) => why,
            Err(TradeError::Limited(_)) => "not now".into(),
        };
        let now = Instant::now();
        self.failed = Some((self.failed.map_or(now, |(first, _)| first), now));
        self.due = Some(now + pause(&PROXY_PAUSES, self.failures));
        self.failures += 1;
        self.problem = Some(why);
    }
}

/// The link leads to the seller of the proxies, so this always uses the user's own connection.
pub(super) fn load_list(link: &str) -> Result<String, TradeError> {
    let failed = |why: String| TradeError::Temporary(why);
    let mut response = own_agent().get(link).call().map_err(|e| failed(reason(&e)))?;
    if !response.status().is_success() {
        return Err(failed(format!("the site answered {}", response.status().as_u16())));
    }
    response.body_mut().with_config().limit(1024 * 1024).read_to_string().map_err(|e| failed(reason(&e)))
}
