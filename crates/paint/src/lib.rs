//! The colours, the fonts, and what is drawn without egui: the prices over the cells of the game and
//! the answers beside the cursor.

mod colors;
mod fonts;
mod stamps;

pub use colors::{rgb, Theme, THEMES};
pub use fonts::{system_fonts, REGULAR, SEMIBOLD};
pub use stamps::{draw as draw_stamps, draw_tip, Picture, StampPainter};
