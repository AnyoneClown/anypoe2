//! Prices over the inventory and the stash of the game: which cell holds which item, and when
//! they are shown.
//!
//! Nothing here looks at the screen. Where an item lies is known from the cursor at the moment it was
//! copied, and what is open is concluded from the keys and clicks that open and close it.

mod answers;
mod board;
mod card;
mod clicks;
mod clock;
mod copying;
mod hover;
mod label;
mod layout;
mod progress;
mod reply;
mod slots;
mod sweep;
#[cfg(test)]
mod testing;
mod total;
mod tracker;
mod window;

pub use answers::{Answer, Item, Known};
pub use card::{Card, Chart, Course, Detail, Headline, Note, Worth};
pub use clicks::{Click, Clicks};
pub use clock::Clock;
pub use copying::{Copied, Copying, Outcome, Point};
pub use hover::Hover;
pub use label::{Label, Stamp, Tone};
pub use layout::{Area, Cell, Container, Grid, Layout, Tab, Tabs, Target};
pub use progress::Progress;
pub use reply::{reply, Hint, Reply, Tip};
pub use sweep::{Cells, Step, Sweep};
pub use total::{Sum, Total};
pub use tracker::{Marks, Placed, Pressed};
