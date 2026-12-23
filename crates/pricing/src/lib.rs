//! Turns an item into a search, and the listings found into a suggested price.
//!
//! Nothing here waits for the network. `query` and `estimate` calculate, `Engine` keeps what the market has
//! answered, and `question` is what it has to be asked next.

mod engine;
mod estimate;
mod query;
mod question;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use engine::{Engine, PriceResult, Unfinished, CACHE_TIME};
pub use estimate::{estimate, Comparable, Confidence, Estimate, Price};
pub use query::{Conditions, QuerySpec, MOST_STEPS};
pub use question::{price_now, Answer, Plan, Question};
