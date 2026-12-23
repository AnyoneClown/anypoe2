//! What is drawn without egui and without a window: the prices over the cells of the game.

use super::save;
use marks::{Area, Container, Label, Layout, Stamp, Tab, Tone};
use paint::draw_stamps;
use settings::{StashTab, ThemeName};

/// The prices over an inventory or a tab of the stash. The one in the game belongs to Grinding Gear Games, so this one is
/// only a plain grid with stones.
pub(super) fn cells(output: &str, height: i32, kind: StashTab) {
    let layout = Layout::of(Area { left: 0, top: 0, width: height * 16 / 9, height }, Tab::new(kind, false));
    let container = if kind == StashTab::Off { Container::Inventory } else { Container::Stash };
    let grid = layout.grid(container).unwrap();
    let whole = grid.whole();
    let price = |amount: &str, currency: &str, tone| (Label { amount: amount.into(), currency: currency.into(), tone }, false);
    let stones = [
        ((0, 0), (price("3", "divine", Tone::Sure).0, true)),
        ((1, 0), price("85", "exalted", Tone::Sure)),
        ((2, 0), price("120", "exalted", Tone::Sure)),
        ((0, 1), price("35", "chaos", Tone::Sure)),
        ((1, 1), price("~12", "exalted", Tone::Unsure)),
        ((2, 1), price("1", "divine", Tone::Sure)),
        ((0, 2), price("…", "", Tone::Waiting)),
        ((1, 2), price("?", "", Tone::Unknown)),
        ((2, 2), price("~150", "chaos", Tone::Unsure)),
        ((3, 0), price("6", "exalted", Tone::Sure)),
        ((4, 0), price("2", "divine", Tone::Sure)),
        ((5, 0), price("48", "exalted", Tone::Sure)),
        ((3, 1), price("18", "chaos", Tone::Sure)),
        ((4, 1), price("90", "exalted", Tone::Sure)),
        ((5, 1), price("…", "", Tone::Waiting)),
    ];
    let mut colors = vec![[0x12u8, 0x10, 0x0f]; (whole.width * whole.height) as usize];
    let (columns, rows) = grid.size();
    for cell in (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row))) {
        let a = grid.place(cell);
        let stone = stones.iter().any(|(c, _)| *c == cell);
        for (x, y) in (1..a.height).flat_map(|y| (1..a.width).map(move |x| (x, y))) {
            // A leaning oval with the light from above.
            let (u, v) = (x as f32 / a.width as f32 * 2.0 - 1.0, y as f32 / a.height as f32 * 2.0 - 1.0);
            let far = ((u * 1.45 + v * 0.3).powi(2) + (v * 1.15).powi(2)).sqrt();
            let light = (1.25 - v * 0.6 - u * 0.4 - far * 0.5).clamp(0.3, 1.6);
            let color = if stone && far < 0.92 { [96.0, 84.0, 74.0].map(|c| (c * light) as u8) } else { [0x1c, 0x19, 0x17] };
            colors[((a.top + y) * whole.width + a.left + x) as usize] = color;
        }
    }
    let stamps: Vec<Stamp> = stones.into_iter().map(|(cell, (label, taken))| Stamp { area: grid.place(cell), label, taken }).collect();
    let picture = draw_stamps(whole.width, whole.height, &stamps, ThemeName::Ember);
    let over = |(below, pixel): (&[u8; 3], &u32)| {
        let left = 255 - (pixel >> 24);
        let mix = |i: usize| (below[i] as u32 * left / 255 + (pixel >> (16 - 8 * i) & 0xff)).min(255) as u8;
        [mix(0), mix(1), mix(2), 255]
    };
    let bytes: Vec<u8> = colors.iter().zip(&picture.pixels).flat_map(over).collect();
    save(output, whole.width as u32, whole.height as u32, &bytes);
}
