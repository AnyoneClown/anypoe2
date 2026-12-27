//! Turns an item into a search, and the listings found into a suggested price. What is exchanged in the game needs no
//! search: its price is in `stack`.
//!
//! Nothing here waits for the network. `query` and `estimate` calculate, `Engine` keeps what the market has
//! answered, and `question` is what it has to be asked next.

mod choice;
mod engine;
mod estimate;
mod past;
mod query;
mod question;
mod stack;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use choice::{slack_of, Choice, Picked, Picks, Terms};
pub use engine::{Engine, Found, PriceResult, Unfinished, CACHE_TIME};
pub use estimate::{digits, estimate, Comparable, Confidence, Estimate, Price, Waiting};
pub use past::Past;
pub use query::{Conditions, QuerySpec, Shown, MOST_STEPS};
pub use question::{price_now, Answer, Plan, Question};
pub use stack::Stack;
