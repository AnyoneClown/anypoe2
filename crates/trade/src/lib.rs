//! Where listings, rates and pictures come from. The rest of the program knows only [`Market`];
//! [`TradeClient`] is the one that talks to the real site.

mod client;
mod currencies;
mod icons;
mod listings;
mod rates;

pub use client::{search_page_url, TradeClient};
pub use currencies::currency_names;
pub use listings::parse_listings;
pub use net::TradeError;
pub use rates::Rates;

use item::{Limits, Measure};
use net::{Check, Connection, Network};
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

/// A request that has got its address and only has to be sent. This takes a while, so it is run in a thread
/// of its own, beside the others.
pub type Call<T> = Box<dyn FnOnce() -> Result<T, TradeError> + Send>;

/// Where listings and rates come from: the real site, or a made-up one in tests.
///
/// Nothing here waits for an answer: whatever takes a while is returned as a [`Call`].
pub trait Market {
    /// All leagues of the game; the current challenge league comes first.
    fn leagues(&mut self) -> Call<Vec<String>>;
    /// `Err`: no address may send it now, and when to try again.
    fn search(&mut self, league: &str, query: &Value) -> Result<Call<SearchResult>, Instant>;
    /// At most 10 listings per call. `Err` means the same.
    fn fetch(&mut self, search_id: &str, ids: &[String]) -> Result<Call<Vec<Listing>>, Instant>;
    /// Rates from the last finished hour; what was not exchanged then comes from older hours.
    /// Fails only when not a single hour could be read.
    fn rates(&mut self, league: &str) -> Call<Rates>;
    /// How many searches could be sent right now, from all addresses together.
    fn free_searches(&self) -> usize {
        usize::MAX
    }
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
