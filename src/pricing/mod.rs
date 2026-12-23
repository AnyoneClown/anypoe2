//! Turns an item into a search, and the listings found into a suggested price.
//!
//! `query` and `estimate` only calculate. `Engine` asks the market, and keeps what it has answered.

mod engine;
mod estimate;
mod query;
#[cfg(test)]
pub(crate) mod testing;

pub use engine::{Engine, Interrupted, PriceResult, CACHE_TIME};
pub use estimate::{estimate, Comparable, Confidence, Estimate, Price};
pub use query::{Conditions, QuerySpec};
