//! Prices over the inventory and the stash of the game: which cell holds which item, and when
//! they are shown.
//!
//! GGG allows a program to read the screen only once for every key press, so nothing here looks at
//! it. Where an item lies is known from the cursor at the moment it was copied, and what is open
//! is concluded from the keys and clicks that open and close it.

mod answers;
mod board;
mod card;
mod clock;
mod copying;
mod label;
mod layout;
mod progress;
mod reply;
#[cfg(test)]
mod testing;
mod total;
mod tracker;
mod window;

pub use answers::{Answer, Item, Known};
pub use card::{Card, Detail, Headline, Note, Worth};
pub use clock::Clock;
pub use copying::{Copied, Copying, Outcome, Point};
pub use label::{Label, Stamp, Tone};
pub use layout::{Area, Cell, Container, Grid, Layout, Tab, Tabs, Target};
pub use progress::Progress;
pub use reply::{reply, Hint, Reply, Tip};
pub use total::{Sum, Total};
pub use tracker::{Marks, Placed, Pressed};
