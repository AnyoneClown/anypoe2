//! A link to a list of proxies.

use super::answer::{reason, TradeError};
use super::proxy::{read_sources, Proxy, Source};
use super::route::{agent, PROXY_PAUSES};
use crate::retry::pause;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub(super) struct List {
    pub(super) link: String,
    pub(super) proxies: Vec<Proxy>,
    pub(super) failures: usize,
    pub(super) problem: Option<String>,
    /// When to read it, or `None` once that is done.
    pub(super) due: Option<Instant>,
    /// What a thread has just read, until it is put to use.
    pub(super) answer: Arc<Mutex<Option<Result<String, TradeError>>>>,
}

impl List {
    pub(super) fn new(link: String) -> Self {
        Self { link, proxies: Vec::new(), failures: 0, problem: None, due: Some(Instant::now()), answer: Arc::default() }
    }

    /// Puts the answer to use. When the list cannot be read any more, the proxies already known stay.
    pub(super) fn use_answer(&mut self) -> bool {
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

/// The link leads to the seller of the proxies, so this always uses the user's own connection.
pub(super) fn load_list(link: &str) -> Result<String, TradeError> {
    let failed = |why: String| TradeError::Temporary(why);
    let mut response = agent(None).get(link).call().map_err(|e| failed(reason(&e)))?;
    if !response.status().is_success() {
        return Err(failed(format!("the site answered {}", response.status().as_u16())));
    }
    response.body_mut().with_config().limit(1024 * 1024).read_to_string().map_err(|e| failed(reason(&e)))
}
