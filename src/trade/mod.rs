//! Where listings, rates and pictures come from. The rest of the program knows only [`Market`];
//! [`TradeClient`] is the one that talks to the real site.

mod client;
mod icons;
mod listings;
mod rates;

pub use crate::net::TradeError;
pub use client::{search_page_url, TradeClient};
pub use listings::parse_listings;
pub use rates::Rates;

use crate::item::{Limits, Measure};
use crate::net::{Check, Connection, Network};
use serde_json::Value;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// A trade listing reduced to what the comparison needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub seller: String,
    pub amount: f64,
    pub currency: String,
    /// Unix time when the listing appeared.
    pub indexed: Option<i64>,
    /// Can be bought right away, without the seller.
    pub instant: bool,
    pub corrupted: bool,
    pub values: Limits,
}

impl Listing {
    /// `None` when the item does not have it at all.
    pub fn value(&self, measure: Measure) -> Option<i32> {
        self.values.iter().find(|(m, _)| *m == measure).map(|(_, value)| *value)
    }
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub id: String,
    pub ids: Vec<String>,
    pub total: u64,
}

/// The picture of a currency or of a tablet.
pub struct Icon {
    /// The id of the currency on trade, or the English name of the tablet.
    pub name: String,
    pub png: Vec<u8>,
}

/// Loads the pictures that are not known yet, and tells whether these are all of them. Takes a while, so
/// it is run in a thread of its own.
pub type LoadIcons = Box<dyn FnOnce(&dyn Fn(&str) -> bool) -> (Vec<Icon>, bool) + Send>;

/// Where listings and rates come from: the real site, or a made-up one in tests.
pub trait Market {
    /// All leagues of the game; the current challenge league comes first.
    fn leagues(&mut self) -> Result<Vec<String>, TradeError>;
    fn search(&mut self, league: &str, query: &Value) -> Result<SearchResult, TradeError>;
    /// At most 10 listings per call.
    fn fetch(&mut self, search_id: &str, ids: &[String]) -> Result<Vec<Listing>, TradeError>;
    /// Rates from the last finished hour; what was not exchanged then comes from older hours.
    /// Fails only when not a single hour could be read.
    fn rates(&mut self, league: &str) -> Result<Rates, TradeError>;
    /// Sends the requests from these addresses from now on.
    fn connect(&mut self, _: &Connection) {}
    /// Checks all proxies again, whatever is known about them.
    fn check_all(&mut self) {}
    /// When the next check is due.
    fn next_check(&self) -> Option<Instant> {
        None
    }
    /// The checks that are due. They take time and may run in any thread.
    fn checks(&mut self) -> Vec<Check> {
        Vec::new()
    }
    /// `None` while there is no working connection.
    fn icons(&self) -> Option<LoadIcons> {
        None
    }
    /// The state of every address and how much of its search limit is used up, by all programs together.
    fn network(&mut self) -> Network {
        Network::default()
    }
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}
