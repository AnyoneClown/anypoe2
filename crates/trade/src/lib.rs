//! Where listings, rates and pictures come from. The rest of the program knows only [`Market`];
//! [`TradeClient`] is the one that talks to the real site.

mod client;
mod currencies;
mod goods;
mod history;
mod icons;
pub mod limits;
mod listings;
mod offers;
mod rates;

pub use client::{exchange_url, search_page_url, TradeClient};
pub use currencies::currency_names;
pub use goods::{Goods, Traded};
pub use history::History;
pub use listings::parse_listings;
pub use net::TradeError;
pub use offers::{offers_of, Offer, Spot};
pub use rates::{is_main, Rates};

use item::gear::Look;
use item::{Limits, Measure};
use net::{Check, Connection, Network};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Whether the seller is in the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Presence {
    #[default]
    Offline,
    /// In the game, but not at the keyboard.
    Away,
    Online,
}

/// A trade listing reduced to what the comparison needs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub seller: String,
    pub amount: f64,
    pub currency: String,
    /// Unix time when the listing appeared.
    pub indexed: Option<i64>,
    /// Can be bought right away, without the seller.
    pub instant: bool,
    pub corrupted: bool,
    #[serde(with = "limits")]
    pub values: Limits,
    /// Only for something to wear or to hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Box<Look>>,
    /// Whether the seller can be asked. That matters only for what is not instant.
    #[serde(default)]
    pub presence: Presence,
    /// Trade says that many players look at it.
    #[serde(default)]
    pub in_demand: bool,
    /// The seller has a price for everything in the tab, and none for this.
    #[serde(default)]
    pub of_tab: bool,
    /// How many support gems the skill can take that a wand, a staff or a sceptre grants.
    #[serde(default)]
    pub gem_sockets: u8,
}

impl Listing {
    /// `None` when the item does not have it at all.
    pub fn value(&self, measure: Measure) -> Option<i32> {
        self.values.iter().find(|(m, _)| *m == measure).map(|(_, value)| *value)
    }
}

/// Trade counts no further. Of so many it does not show the cheapest: it puts only those in order that it has found first.
pub const MOST_COUNTED: u64 = 10_000;

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub id: String,
    pub ids: Vec<String>,
    /// How many there are, but no more than [`MOST_COUNTED`].
    pub total: u64,
}

/// The picture of a tablet, or of something that is exchanged.
pub struct Icon {
    /// What trade calls it, or the English name of the tablet.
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
    /// The same for what the player sells: with the items themselves and not only what they are compared by.
    fn offers(&mut self, _search_id: &str, _ids: &[String]) -> Result<Call<Vec<Offer>>, Instant> {
        Ok(Box::new(|| Ok(Vec::new())))
    }
    /// Rates from the last finished hour; what was not exchanged then comes from older hours.
    /// Fails when not a single hour could be read, or when the connection has failed before the main ones were known.
    fn rates(&mut self, league: &str) -> Call<Rates>;
    /// What was exchanged in the game during the hour that began at this Unix time.
    fn goods(&mut self, _: &str, _hour: i64) -> Call<Goods> {
        Box::new(|| Err(TradeError::Rejected("nothing is known about the exchange".into())))
    }
    /// The same together with the rates of that hour, for one that began long ago. `None`: nobody can tell.
    fn past(&mut self, _league: &str, _hour: i64) -> Option<Call<(Rates, Goods)>> {
        None
    }
    /// How many searches could be sent right now, from all addresses together.
    fn free_searches(&self) -> usize {
        usize::MAX
    }
    /// From when on the limits for at least so many seconds have room for this many searches, from all addresses
    /// together. `None`: right now, as far as anybody knows.
    fn room_at(&self, _seconds: u32, _searches: usize) -> Option<Instant> {
        None
    }
    /// Sends the requests from these addresses from now on.
    fn connect(&mut self, _: &Connection) {}
    /// Checks all proxies again, whatever is known about them, and the own connection if it does not work.
    fn check_all(&mut self) {}
    /// When the next check is due.
    fn next_check(&self) -> Option<Instant> {
        None
    }
    /// The checks that are due. They take time and may run in any thread.
    fn checks(&mut self) -> Vec<Check> {
        Vec::new()
    }
    /// The pictures of the usual currencies, of the tablets and of these goods, by their names on trade.
    /// `None` while there is no working connection.
    fn icons(&self, _goods: Vec<&'static str>) -> Option<LoadIcons> {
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
