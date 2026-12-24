//! The colours, the fonts, and what is drawn without egui: the prices over the cells of the game and
//! the answers beside the cursor.

mod card;
mod colors;
mod fonts;
mod maps;
mod stamps;

pub use card::{draw_card, draw_total};
pub use colors::{rgb, Theme, THEMES};
pub use fonts::{system_fonts, REGULAR, SEMIBOLD};
pub use maps::{draw_clock, draw_progress};
pub use stamps::{draw as draw_stamps, draw_loose, draw_tip, Picture, StampPainter};
