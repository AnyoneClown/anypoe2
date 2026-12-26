//! What the program knows and does, without a window: the list of items, and the thread that decides
//! what to ask trade about them.
//!
//! All threads share one [`State`] behind a lock ([`Shared`]). The interface and the input thread
//! change it; the pricing thread looks for the next thing to do in it, and sends another one for it.

mod desktop;
mod entry;
mod leagues;
mod maps;
mod saved;
mod shared;
mod shop;
mod state;
mod updates;
mod watched;
mod worker;

pub use desktop::Desktop;
pub use entry::{count, plural, Entry, Status};
pub use leagues::is_private_league;
pub use maps::{run_maps, Log, Maps};
pub use shared::{run_keeper, LockedState, Shared};
pub use shop::{Check, Sale, Shop, Verdict, Ware};
pub use state::{Added, Before, Notice, Popup, State, Trouble};
pub use updates::{run_updates, Update};
pub use watched::{must_be_unlocked, Watched};
pub use worker::run_worker;
