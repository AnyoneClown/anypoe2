//! What the player has done: which maps were played and for how long, and how much experience they have brought.
//!
//! The game writes a log for the player, and it tells when an area is entered and left ([`Follower`]). It does not tell the
//! experience. Only the game itself does, in the words over the experience bar, and [`experience::read`] understands them.
//!
//! What others say in the chat is in the same log. Nobody looks at it: a line is either one of those the game writes about
//! the player, or it is forgotten at once.

pub mod experience;
mod follow;
mod gain;
mod line;
mod played;
mod when;

pub use experience::Experience;
pub use follow::Follower;
pub use gain::{percent, short, Gain, Look};
pub use played::{by_level, sessions, since, usual, Level, Played, Run};
pub use when::{clock, date, day, span, time, weekday};
