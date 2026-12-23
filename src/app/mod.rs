//! What the program knows and does, without a window: the list of items, and the thread that prices
//! them one by one.
//!
//! All threads share one [`State`] behind a lock ([`Shared`]). The interface and the input thread
//! change it; the pricing thread looks for the next thing to do in it.

mod entry;
mod leagues;
mod shared;
mod state;
mod watched;
mod worker;

pub use entry::{count, plural, Entry, Status};
pub use leagues::is_private_league;
pub use shared::{LockedState, Shared};
pub use state::{Added, Before, Notice, State};
pub use watched::Watched;
pub use worker::run_worker;
