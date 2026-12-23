//! Draws the prices over the inventory and the stash, and the answers beside the cursor. Their windows
//! are not egui's, because they have to be transparent and let clicks through, so the picture is made
//! pixel by pixel.
//!
//! When a price arrives, all the others in the same window are still the same. So every cell is drawn
//! once, kept, and only copied to its place after that; see [`StampPainter`].

use super::format::currency_names;
use super::theme::{Theme, THEMES};
use crate::marks::{Label, Stamp, Tone};
use crate::pictures::{self, pictures_version};
use crate::settings::ThemeName;
use ab_glyph::{point, Font, FontRef, Glyph, PxScale, ScaleFont};
use eframe::egui::{Color32, ColorImage};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// A cell that was not needed this many times in a row is forgotten.
const KEPT_FOR: u32 = 8;

/// Pixels as Windows wants them: 0xAARRGGBB with the colours already multiplied by the alpha.
#[derive(Default)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

fn packed(color: Color32) -> u32 {
    u32::from_be_bytes([color.a(), color.r(), color.g(), color.b()])
}

/// Puts a colour over a pixel.
fn over(below: u32, color: u32) -> u32 {
    let left = 255 - (color >> 24);
    if left == 0 || below == 0 {
        return color;
    }
    let mix = |shift: u32| ((((below >> shift) & 0xff) * left + 127) / 255 + ((color >> shift) & 0xff)).min(255) << shift;
    mix(24) | mix(16) | mix(8) | mix(0)
}

impl Picture {
    fn new(width: i32, height: i32) -> Self {
        Self { width, height, pixels: vec![0; (width.max(0) * height.max(0)) as usize] }
    }

    /// The part of a row between two columns, as far as it is inside the picture.
    fn row(&mut self, y: i32, left: i32, right: i32) -> &mut [u32] {
        if !(0..self.height).contains(&y) {
            return &mut [];
        }
        let (left, right) = (left.clamp(0, self.width), right.clamp(0, self.width));
        let start = (y * self.width) as usize;
        &mut self.pixels[start + left as usize..start + right.max(left) as usize]
    }

    fn blend(&mut self, x: i32, y: i32, color: Color32, coverage: f32) {
        if coverage <= 0.0 {
            return;
        }
        let Some(pixel) = self.row(y, x, x.saturating_add(1)).first_mut() else { return };
        let coverage = coverage.min(1.0);
        let left = 1.0 - coverage * color.a() as f32 / 255.0;
        let mix = |shift: u32, new: u8| {
            let old = (*pixel >> shift & 0xff) as f32;
            ((old * left + new as f32 * coverage).round().min(255.0) as u32) << shift
        };
        *pixel = mix(24, color.a()) | mix(16, color.r()) | mix(8, color.g()) | mix(0, color.b());
    }

    /// From the left top corner up to, but not including, the right bottom one.
    fn fill(&mut self, [left, top, right, bottom]: [i32; 4], color: Color32) {
        let color = packed(color);
        for y in top..bottom {
            self.row(y, left, right).iter_mut().for_each(|pixel| *pixel = over(*pixel, color));
        }
    }

    fn frame(&mut self, [left, top, right, bottom]: [i32; 4], width: i32, color: Color32) {
        self.fill([left, top, right, top + width], color);
        self.fill([left, bottom - width, right, bottom], color);
        self.fill([left, top + width, left + width, bottom - width], color);
        self.fill([right - width, top + width, right, bottom - width], color);
    }

    fn put(&mut self, other: &Picture, left: i32, top: i32) {
        for (y, line) in (top..).zip(other.pixels.chunks_exact(other.width.max(1) as usize)) {
            // What sticks out on the left does not fit into the row.
            let line = &line[(-left).clamp(0, other.width) as usize..];
            self.row(y, left, left + other.width).iter_mut().zip(line).for_each(|(pixel, color)| *pixel = over(*pixel, *color));
        }
    }
}

/// A picture with another size. Every pixel is the average of those it covers, or small pictures
/// would look ragged.
fn scaled(image: &ColorImage, side: i32) -> Picture {
    // Which pixels of the original one pixel covers, and how much of each.
    let covered = |size: usize| -> Vec<Vec<(usize, f32)>> {
        let step = size as f32 / side as f32;
        let one = |at: i32| {
            let (from, to) = (at as f32 * step, (at + 1) as f32 * step);
            let last = (to.ceil() as usize).min(size);
            (from as usize..last).map(|i| (i, (to.min(i as f32 + 1.0) - from.max(i as f32)).max(0.0) / step)).collect()
        };
        (0..side).map(one).collect()
    };
    let [width, height] = image.size;
    let (columns, rows) = (covered(width), covered(height));
    let mut picture = Picture::new(side, side);
    for (pixels, rows) in picture.pixels.chunks_exact_mut(side.max(1) as usize).zip(&rows) {
        for (pixel, columns) in pixels.iter_mut().zip(&columns) {
            let mut sum = [0.0; 4];
            for (row, tall) in rows {
                for (column, wide) in columns {
                    let color = image.pixels[row * width + column].to_array();
                    let share = tall * wide;
                    sum.iter_mut().zip(color).for_each(|(sum, value)| *sum += value as f32 * share);
                }
            }
            let [r, g, b, a] = sum.map(|value| value.round() as u8);
            *pixel = packed(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    picture
}

fn font() -> &'static FontRef<'static> {
    static FONT: OnceLock<FontRef<'static>> = OnceLock::new();
    FONT.get_or_init(|| FontRef::try_from_slice(super::theme::SEMIBOLD).expect("the font is a part of the program"))
}

/// The letters from `x` on, and where the next one would stand.
fn letters(text: &str, size: f32, mut x: f32, baseline: f32) -> (Vec<Glyph>, f32) {
    let font = font();
    // Font sizes are measured in ems, but the library counts the full height of a line.
    let scale = PxScale::from(size * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0));
    let scaled = font.as_scaled(scale);
    let mut glyphs: Vec<Glyph> = Vec::new();
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(previous) = glyphs.last() {
            x += scaled.kern(previous.id, id);
        }
        glyphs.push(id.with_scale_and_position(scale, point(x, baseline)));
        x += scaled.h_advance(id);
    }
    (glyphs, x)
}

/// One cell as it looks with one price.
struct Cell {
    taken: bool,
    picture: Picture,
    /// The number of the last drawing that needed it.
    used: u32,
}

/// What everything drawn depends on besides the prices: the theme and the pictures known.
type Look = (ThemeName, usize);

/// Draws the prices of one window and remembers how each of them looks.
#[derive(Default)]
pub struct StampPainter {
    look: Option<Look>,
    /// The same price may be needed in cells that differ by a pixel, or both taken and not.
    cells: HashMap<Label, Vec<Cell>>,
    /// The orbs in the sizes needed.
    orbs: HashMap<(String, i32), Picture>,
    /// How many times it has drawn.
    drawings: u32,
}

impl StampPainter {
    /// `canvas` is what the window shows, row by row, and is as wide as `width`. Everything that was
    /// on it disappears.
    pub fn draw(&mut self, canvas: &mut [u32], width: i32, stamps: &[Stamp], theme: ThemeName) {
        let look = (theme, pictures_version());
        if self.look != Some(look) {
            *self = Self { look: Some(look), ..Self::default() };
        }
        self.drawings = self.drawings.wrapping_add(1);
        let now = self.drawings;
        let theme = named(theme);
        canvas.fill(0);
        for stamp in stamps {
            let known = self.cells.get_mut(&stamp.label);
            let fits = |cell: &&mut Cell| {
                (cell.taken, cell.picture.width, cell.picture.height) == (stamp.taken, stamp.area.width, stamp.area.height)
            };
            if let Some(cell) = known.and_then(|cells| cells.iter_mut().find(fits)) {
                cell.used = now;
                copy(canvas, width, stamp, &cell.picture);
                continue;
            }
            let picture = draw_cell(stamp, theme, &mut self.orbs);
            copy(canvas, width, stamp, &picture);
            self.cells.entry(stamp.label.clone()).or_default().push(Cell { taken: stamp.taken, picture, used: now });
        }
        self.cells.retain(|_, cells| {
            cells.retain(|cell| now.wrapping_sub(cell.used) < KEPT_FOR);
            !cells.is_empty()
        });
    }
}

/// The cells never overlap, so nothing has to be mixed.
fn copy(canvas: &mut [u32], width: i32, stamp: &Stamp, cell: &Picture) {
    let (left, right) = (stamp.area.left, stamp.area.left + cell.width);
    if left < 0 || right > width || stamp.area.top < 0 || cell.width <= 0 {
        return;
    }
    let rows = canvas.chunks_exact_mut(width as usize).skip(stamp.area.top as usize);
    for (row, line) in rows.zip(cell.pixels.chunks_exact(cell.width as usize)) {
        row[left as usize..right as usize].copy_from_slice(line);
    }
}

/// The same for a picture that is needed only once.
pub fn draw(width: i32, height: i32, stamps: &[Stamp], theme: ThemeName) -> Picture {
    let mut picture = Picture::new(width, height);
    StampPainter::default().draw(&mut picture.pixels, width, stamps, theme);
    picture
}

/// A price or a few words on a dark plate of this height. It is as wide as they need, but a price is not
/// narrower than the sign that was there before it, so the plate keeps its size when the price comes.
pub fn draw_tip(label: &Label, height: i32, theme: ThemeName) -> Picture {
    let t = named(theme);
    let line = Line::of(label);
    let size = height as f32;
    let big = size * 0.5;
    let wide = line.width(big);
    let width = (wide + size * 0.8).max(size * 2.8).ceil() as i32;
    let mut picture = Picture::new(width, height);
    let whole = [0, 0, width, height];
    picture.fill(whole, t.chrome.gamma_multiply(0.95));
    picture.frame(whole, ((size * 0.05).round() as i32).max(1), tone(label, t));
    // The middle of the capital letters is the middle of the plate.
    line.draw(&mut picture, (width as f32 - wide) / 2.0, (size * 0.5 + big * 0.36).round(), big, t, &mut HashMap::new());
    picture
}

fn named(name: ThemeName) -> &'static Theme {
    THEMES.iter().find(|t| t.name == name).unwrap_or(&THEMES[0])
}

fn tone(label: &Label, t: &Theme) -> Color32 {
    match label.tone {
        Tone::Sure => t.accent,
        Tone::Unsure => t.warn,
        Tone::Waiting => t.dim,
        Tone::Unknown => t.bad,
    }
}

/// The number and the orb. The better orbs look like the usual ones, so a letter is written for them,
/// and without a picture the whole name. All the sizes follow that of the number.
struct Line<'a> {
    label: &'a Label,
    unit: &'a str,
    orb: Option<Arc<ColorImage>>,
}

impl<'a> Line<'a> {
    const UNIT: f32 = 0.6875;
    const ORB: f32 = 1.1875;
    const GAP: f32 = 0.125;

    fn of(label: &'a Label) -> Self {
        let orb = pictures::picture(&label.currency);
        let name = currency_names(&label.currency).0;
        let unit = if orb.is_some() { name.split_once(' ').map_or("", |(letter, _)| letter) } else { name };
        Self { label, unit, orb }
    }

    fn before_unit(&self, big: f32) -> f32 {
        if self.unit.is_empty() {
            0.0
        } else {
            big * Self::GAP
        }
    }

    fn width(&self, big: f32) -> f32 {
        let orb = if self.orb.is_some() { big * (Self::GAP + Self::ORB) } else { 0.0 };
        letters(&self.label.amount, big, 0.0, 0.0).1 + self.before_unit(big) + letters(self.unit, big * Self::UNIT, 0.0, 0.0).1 + orb
    }

    fn draw(&self, picture: &mut Picture, x: f32, baseline: f32, big: f32, t: &Theme, orbs: &mut HashMap<(String, i32), Picture>) {
        let (amount, end) = letters(&self.label.amount, big, x, baseline);
        let (unit, end) = letters(self.unit, big * Self::UNIT, end + self.before_unit(big), baseline);
        if let Some(orb) = &self.orb {
            // Its middle is at the middle of the digits.
            let (side, middle) = (big * Self::ORB, baseline - big * 0.35);
            let size = side.round() as i32;
            let orb = orbs.entry((self.label.currency.clone(), size)).or_insert_with(|| scaled(orb, size));
            picture.put(orb, (end + big * Self::GAP).round() as i32, (middle - side / 2.0).round() as i32);
        }
        // Mixing the two up would be expensive, so Divine Orbs stand out.
        let ink = if self.label.currency == "divine" { t.accent } else { t.text };
        for glyph in amount.into_iter().chain(unit) {
            let Some(outline) = font().outline_glyph(glyph) else { continue };
            let corner = outline.px_bounds().min;
            outline.draw(|x, y, coverage| picture.blend(corner.x as i32 + x as i32, corner.y as i32 + y as i32, ink, coverage));
        }
    }
}

fn draw_cell(stamp: &Stamp, t: &Theme, orbs: &mut HashMap<(String, i32), Picture>) -> Picture {
    let (width, height, label) = (stamp.area.width, stamp.area.height, &stamp.label);
    let mut picture = Picture::new(width, height);
    let size = height as f32;
    let color = if stamp.taken { t.good } else { tone(label, t) };
    let edge = ((size * if stamp.taken { 0.06 } else { 0.036 }).round() as i32).max(1);
    let outer = [1, 1, width - 1, height - 1];
    let [left, top, right, bottom] = outer;
    picture.fill([left, bottom - (size * 0.42).round() as i32, right, bottom], t.chrome.gamma_multiply(0.92));
    picture.frame(outer, edge, color);
    // A dark line inside sets the frame off from a bright icon.
    picture.frame([left + edge, top + edge, right - edge, bottom - edge], 1, Color32::from_black_alpha(140));

    // As large as fits.
    let line = Line::of(label);
    let big = size * 0.32;
    let wanted = line.width(big);
    let room = (right - left - 2 * edge) as f32 - size * 0.06;
    let shrink = (room / wanted.max(1.0)).min(1.0);
    let x = (left + right) as f32 / 2.0 - wanted * shrink / 2.0;
    let baseline = (bottom as f32 - edge as f32 - size * 0.09).round();
    line.draw(&mut picture, x, baseline, big * shrink, t, orbs);
    picture
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::{Area, Label};
    use crate::trade::Icon;

    fn stamp(amount: &str, currency: &str, left: i32, cell: i32) -> Stamp {
        let label = Label { amount: amount.into(), currency: currency.into(), tone: Tone::Sure };
        Stamp { area: Area { left, top: 0, width: cell, height: cell }, label, taken: false }
    }

    /// A red square instead of an orb.
    fn red() -> Icon {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 64, 64);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&[255, 0, 0, 255].repeat(64 * 64)).unwrap();
        Icon { name: "red".into(), png }
    }

    #[test]
    fn a_picture_takes_the_place_of_the_name() {
        pictures::set_pictures(vec![red()]);
        let reds = |amount: &str, currency: &str| {
            let picture = draw(70, 70, &[stamp(amount, currency, 0, 70)], ThemeName::Ember);
            let places = (0..70 * 70).filter(|i| picture.pixels[*i as usize] == 0xffff0000).map(|i| (i % 70, i / 70));
            places.collect::<Vec<_>>()
        };
        let places = reds("35", "red");
        let side = (places.len() as f32).sqrt();
        assert!((26.0..=27.0).contains(&side), "the picture is whole: {side}");
        // To the right of the number, in the lower part of the cell.
        assert!(places.iter().all(|(x, y)| *x >= 35 && *y >= 35));
        assert!(reds("35", "unknown").is_empty());
    }

    #[test]
    fn a_picture_keeps_its_light_at_any_size() {
        let scaled = |pixels: Vec<Color32>, side: i32| scaled(&ColorImage::new([64, 64], pixels), side).pixels;
        // The sides at which an edge falls inside a pixel, and those at which it does not.
        for side in [10, 13, 16, 27, 32, 40, 64, 80] {
            let plain = scaled(vec![Color32::from_rgba_premultiplied(100, 50, 20, 128); 64 * 64], side);
            assert!(plain.iter().all(|p| *p == 0x80643214), "{side}: {:x}", plain[0]);
            // White and transparent columns by turns are half of the light together.
            let columns = (0..64 * 64).map(|i| if i % 2 == 0 { Color32::WHITE } else { Color32::TRANSPARENT }).collect();
            let striped = scaled(columns, side);
            let light = striped.iter().map(|p| (p >> 24) as f32).sum::<f32>() / striped.len() as f32;
            assert!((light - 127.5).abs() <= 1.0, "{side}: {light}");
        }
    }

    #[test]
    fn an_answer_has_room_for_its_words() {
        pictures::set_pictures(vec![red()]);
        for height in [30, 40, 60] {
            let plate = |text: &str, currency: &str, tone| {
                let label = Label { amount: text.into(), currency: currency.into(), tone };
                let picture = draw_tip(&label, height, ThemeName::Ember);
                assert_eq!((picture.height, picture.pixels.len()), (height, (picture.width * height) as usize));
                // Windows adds the colours to the background, so none may be larger than the alpha.
                assert!(picture.pixels.iter().all(|p| p >> 24 > 0xf0 && (0..3).all(|i| (p >> (i * 8)) & 0xff <= p >> 24)));
                picture
            };
            let waiting = plate("…", "", Tone::Waiting).width;
            for (amount, currency) in [("35", "red"), ("~1", "divine"), ("7", "chaos")] {
                assert_eq!(plate(amount, currency, Tone::Sure).width, waiting, "{amount} {currency} at {height}");
            }
            // Whatever is written, there is space on both sides of it.
            for (text, currency) in [("Not a waystone or a tablet", ""), ("~1250", "red"), ("99", "perfect-chaos-orb")] {
                let picture = plate(text, currency, Tone::Unsure);
                let paper = picture.pixels[(picture.width * 3 + 3) as usize];
                let is_empty = |x: i32| (3..height - 3).all(|y| picture.pixels[(y * picture.width + x) as usize] == paper);
                let margin = (height as f32 * 0.35) as i32;
                assert!((3..margin).all(|x| is_empty(x) && is_empty(picture.width - 1 - x)), "{text} at {height}");
                assert!(!(margin..picture.width - margin).all(is_empty));
            }
        }
    }

    #[test]
    fn a_price_stays_in_its_cell() {
        pictures::set_pictures(vec![red()]);
        for cell in [26, 35, 53, 105] {
            // The last one is made up for this test and has a picture.
            for (amount, currency) in [("2", "divine"), ("~1250", "exalted"), ("99", "perfect-chaos-orb"), ("…", ""), ("~1250", "red")] {
                let picture = draw(cell * 3, cell, &[stamp(amount, currency, cell, cell)], ThemeName::Ember);
                let at = |x: i32, y: i32| picture.pixels[(y * picture.width + x) as usize];
                assert!((0..cell).all(|y| (0..cell).chain(cell * 2..cell * 3).all(|x| at(x, y) == 0)), "{amount} {currency} at {cell}");
                assert_eq!(at(cell * 3 / 2, cell / 3), 0, "the item stays visible");
                assert_eq!(at(cell + 1, cell / 2) >> 24, 0xff);
                // Windows adds the colours to the background, so none may be larger than the alpha.
                assert!(picture.pixels.iter().all(|p| (0..3).all(|i| (p >> (i * 8)) & 0xff <= p >> 24)));
            }
        }
    }
}
