//! Draws the prices over the inventory and the stash, and the answers beside the cursor. Their windows
//! are not egui's, because they have to be transparent and let clicks through, so the picture is made
//! pixel by pixel.
//!
//! When a price arrives, all the others in the same window are still the same. So every cell is drawn
//! once and kept, and only the part of the window where something is different is put together again;
//! see [`StampPainter`].

use crate::card::{plate, rounded};
use crate::{Theme, THEMES};
use ab_glyph::{point, Font, FontRef, Glyph, PxScale, ScaleFont};
use epaint::{Color32, ColorImage};
use marks::{Area, Label, Stamp, Tone};
use pictures::pictures_version;
use settings::ThemeName;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use trade::currency_names;

/// A cell that was not needed this many times in a row is forgotten.
const KEPT_FOR: u32 = 8;
/// Cells below this height are those of a quad tab, unless the screen has very many pixels.
const SMALL: i32 = 40;

/// Pixels as Windows wants them: 0xAARRGGBB with the colours already multiplied by the alpha.
#[derive(Default)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    /// How much of every side is only a shadow.
    pub margin: i32,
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
    /// With so much more on every side, for the shadow.
    pub(crate) fn with_margin(width: i32, height: i32, margin: i32) -> Self {
        Self { margin, ..Self::new(width + 2 * margin, height + 2 * margin) }
    }

    fn new(width: i32, height: i32) -> Self {
        Self { width, height, margin: 0, pixels: vec![0; (width.max(0) * height.max(0)) as usize] }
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

    pub(crate) fn blend(&mut self, x: i32, y: i32, color: Color32, coverage: f32) {
        if coverage <= 0.0 {
            return;
        }
        let Some(pixel) = self.row(y, x, x.saturating_add(1)).first_mut() else { return };
        let coverage = coverage.min(1.0);
        let left = 1.0 - coverage * color.a() as f32 / 255.0;
        let mix = |shift: u32, new: u8| {
            let old = (*pixel >> shift & 0xff) as f32;
            ((old * left + new as f32 * coverage + 0.5).min(255.0) as u32) << shift
        };
        *pixel = mix(24, color.a()) | mix(16, color.r()) | mix(8, color.g()) | mix(0, color.b());
    }

    /// From the left top corner up to, but not including, the right bottom one.
    pub(crate) fn fill(&mut self, [left, top, right, bottom]: [i32; 4], color: Color32) {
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

    /// Fills whatever `is_inside` says is inside, up to this far from the point. It is asked about places given in
    /// units of `r` around the point.
    pub(crate) fn shape(&mut self, (x, y): (f32, f32), r: f32, reach: f32, color: Color32, is_inside: impl Fn(f32, f32) -> bool) {
        const PARTS: i32 = 4;
        let around = |middle: f32| (middle - r * reach).floor() as i32..(middle + r * reach).ceil() as i32;
        for row in around(y) {
            for column in around(x) {
                let at = |pixel: i32, part: i32, middle: f32| (pixel as f32 + (part as f32 + 0.5) / PARTS as f32 - middle) / r;
                let parts = (0..PARTS * PARTS).filter(|i| is_inside(at(column, i % PARTS, x), at(row, i / PARTS, y))).count();
                self.blend(column, row, color, parts as f32 / (PARTS * PARTS) as f32);
            }
        }
    }

    /// A triangle with an exclamation mark, about `2 * r` pixels in size. A dark edge sets it off from a bright icon.
    fn warning(&mut self, center: (f32, f32), r: f32, t: &Theme) {
        let triangle = |x: f32, y: f32| y < 0.8 && x.abs() < (y + 0.95) * 0.57;
        self.shape(center, r, 1.4, t.chrome, |x, y| triangle(x / 1.38, (y - 0.03) / 1.38));
        self.shape(center, r, 1.0, t.bad, triangle);
        self.shape(center, r, 1.0, t.chrome, |x, y| x.abs() < 0.12 && ((-0.35..0.25).contains(&y) || (0.4..0.63).contains(&y)));
    }

    fn write(&mut self, weight: Weight, glyphs: impl IntoIterator<Item = Glyph>, ink: Color32) {
        for glyph in glyphs {
            let Some(outline) = font(weight).outline_glyph(glyph) else { continue };
            let corner = outline.px_bounds().min;
            outline.draw(|x, y, coverage| self.blend(corner.x as i32 + x as i32, corner.y as i32 + y as i32, ink, coverage));
        }
    }

    pub(crate) fn put(&mut self, other: &Picture, left: i32, top: i32) {
        for (y, line) in (top..).zip(other.pixels.chunks_exact(other.width.max(1) as usize)) {
            // What sticks out on the left does not fit into the row.
            let line = &line[(-left).clamp(0, other.width) as usize..];
            self.row(y, left, left + other.width).iter_mut().zip(line).for_each(|(pixel, color)| *pixel = over(*pixel, *color));
        }
    }
}

/// A picture with another size. Every pixel is the average of those it covers, or small pictures
/// would look ragged.
pub(crate) fn scaled(image: &ColorImage, side: i32) -> Picture {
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
    let [width, height] = image.resolution();
    let (columns, rows) = (covered(width), covered(height));
    let mut picture = Picture::new(side, side);
    for (pixels, rows) in picture.pixels.chunks_exact_mut(side.max(1) as usize).zip(&rows) {
        for (pixel, columns) in pixels.iter_mut().zip(&columns) {
            let mut sum = [0.0; 4];
            for (row, tall) in rows {
                for (column, wide) in columns {
                    let color = image.pixels()[row * width + column].to_array();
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

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Weight {
    Regular,
    Semibold,
}

fn font(weight: Weight) -> &'static FontRef<'static> {
    static FONTS: OnceLock<[FontRef<'static>; 2]> = OnceLock::new();
    let read = |font| FontRef::try_from_slice(font).expect("the font is a part of the program");
    &FONTS.get_or_init(|| [read(crate::REGULAR), read(crate::SEMIBOLD)])[weight as usize]
}

/// The letters from `x` on, and where the next one would stand.
fn letters(weight: Weight, text: &str, size: f32, mut x: f32, baseline: f32) -> (Vec<Glyph>, f32) {
    let font = font(weight);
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

/// Writes a text from a point of its lower line on, and returns where the next letter would stand.
pub(crate) fn write(picture: &mut Picture, weight: Weight, text: &str, size: f32, (x, baseline): (f32, f32), ink: Color32) -> f32 {
    let (glyphs, end) = letters(weight, text, size, x, baseline);
    picture.write(weight, glyphs, ink);
    end
}

pub(crate) fn width(weight: Weight, text: &str, size: f32) -> f32 {
    letters(weight, text, size, 0.0, 0.0).1
}

/// One cell as it looks with one price.
struct Cell {
    taken: bool,
    picture: Rc<Picture>,
    /// The number of the last drawing that needed it.
    used: u32,
}

/// What everything drawn depends on besides the prices: the theme and the pictures known.
type Look = (ThemeName, usize);

/// Draws the prices of one window and remembers how each of them looks.
#[derive(Default)]
pub struct StampPainter {
    look: Option<Look>,
    /// What is on the canvas, and how large it is.
    drawn: Vec<(Stamp, Rc<Picture>)>,
    canvas: Area,
    /// The same price may be needed in cells that differ by a pixel, or both taken and not.
    cells: HashMap<Label, Vec<Cell>>,
    /// The orbs in the sizes needed.
    orbs: HashMap<(String, i32), Picture>,
    /// How many times it has drawn.
    drawings: u32,
}

impl StampPainter {
    /// `canvas` is what the window shows, row by row, and is as wide as `width`. Everything that was
    /// on it disappears. While its size stays the same, it has to be the one from the last time: only
    /// the part of it that is returned is drawn again.
    pub fn draw(&mut self, canvas: &mut [u32], width: i32, stamps: &[Stamp], theme: ThemeName) -> Area {
        let look = (theme, pictures_version());
        if self.look != Some(look) {
            *self = Self { look: Some(look), ..Self::default() };
        }
        self.drawings = self.drawings.wrapping_add(1);
        let now = self.drawings;
        let theme = named(theme);
        let whole = Area { left: 0, top: 0, width, height: canvas.len() as i32 / width.max(1) };
        let is_new = std::mem::replace(&mut self.canvas, whole) != whole;

        // Nearly always only one cell is different, so what is the same at both ends of the lists stays.
        let is_same = |(old, new): &(&(Stamp, Rc<Picture>), &Stamp)| !is_new && old.0 == **new;
        let first = self.drawn.iter().zip(stamps).take_while(is_same).count();
        let last = self.drawn[first..].iter().rev().zip(stamps[first..].iter().rev()).take_while(is_same).count();
        let (gone, new) = (first..self.drawn.len() - last, &stamps[first..stamps.len() - last]);
        let places = self.drawn[gone.clone()].iter().map(|(stamp, _)| stamp).chain(new).map(|stamp| stamp.area);
        let changed = if is_new { whole } else { common(Area::around(places), whole) };

        let (cells, orbs) = (&mut self.cells, &mut self.orbs);
        let mut look_of = |stamp: &Stamp| {
            let fits =
                |cell: &&Cell| (cell.taken, cell.picture.width, cell.picture.height) == (stamp.taken, stamp.area.width, stamp.area.height);
            let known = cells.get(&stamp.label).and_then(|cells| cells.iter().find(fits)).map(|cell| cell.picture.clone());
            known.unwrap_or_else(|| {
                let picture = Rc::new(draw_cell(stamp, theme, orbs));
                let cell = Cell { taken: stamp.taken, picture: picture.clone(), used: now };
                cells.entry(stamp.label.clone()).or_default().push(cell);
                picture
            })
        };
        self.drawn.splice(gone, new.iter().map(|stamp| (stamp.clone(), look_of(stamp))));

        if is_new {
            canvas.fill(0); // faster than row by row
        } else {
            rows(canvas, width, changed).for_each(|row| row.fill(0));
        }
        for (stamp, picture) in &self.drawn {
            let part = common(stamp.area, changed);
            if part.width > 0 && part.height > 0 {
                copy(canvas, width, stamp.area, picture);
            }
        }
        self.cells.retain(|_, cells| {
            cells.retain_mut(|cell| {
                if Rc::strong_count(&cell.picture) > 1 {
                    cell.used = now; // it is on the canvas
                }
                now.wrapping_sub(cell.used) < KEPT_FOR
            });
            !cells.is_empty()
        });
        changed
    }
}

/// The part that is in both of them. Without a width or a height there is none.
fn common(a: Area, b: Area) -> Area {
    let (left, top) = (a.left.max(b.left), a.top.max(b.top));
    let (right, bottom) = ((a.left + a.width).min(b.left + b.width), (a.top + a.height).min(b.top + b.height));
    Area { left, top, width: right - left, height: bottom - top }
}

/// The rows of this part of the canvas. There are none if it sticks out.
fn rows(canvas: &mut [u32], width: i32, Area { left, top, width: wide, height }: Area) -> impl Iterator<Item = &mut [u32]> {
    let is_inside = left >= 0 && top >= 0 && wide > 0 && left + wide <= width;
    let count = if is_inside { height.max(0) as usize } else { 0 };
    let rows = canvas.chunks_exact_mut(width.max(1) as usize).skip(top.max(0) as usize);
    rows.take(count).map(move |row| &mut row[left as usize..(left + wide) as usize])
}

/// The cells never overlap, so nothing has to be mixed.
fn copy(canvas: &mut [u32], width: i32, area: Area, cell: &Picture) {
    let lines = cell.pixels.chunks_exact(cell.width.max(1) as usize);
    rows(canvas, width, area).zip(lines).for_each(|(row, line)| row.copy_from_slice(line));
}

/// Draws the prices of the currency whose cells in the stash are not known, so a price hangs on a small plate in the
/// middle of its place. There are few of them, so none is kept.
pub fn draw_loose(canvas: &mut [u32], width: i32, stamps: &[Stamp], theme: ThemeName) {
    let (t, mut orbs) = (named(theme), HashMap::new());
    canvas.fill(0);
    for stamp in stamps {
        let line = Line::of(&stamp.label);
        let size = stamp.area.height as f32;
        let big = size * 0.62;
        let wide = (line.width(big) + size * 0.5).max(size * 1.4).min(stamp.area.width as f32).round();
        let mut picture = Picture::new(wide as i32, stamp.area.height);
        let edge = (size / 24.0).round().max(1.0);
        rounded(&mut picture, [0.0, 0.0, wide, size], size * 0.2, 0.0, t.line);
        rounded(&mut picture, [edge, edge, wide - edge, size - edge], size * 0.2 - edge, 0.0, t.chrome);
        let baseline = (size * 0.5 + big * 0.36).round();
        line.draw(&mut picture, (wide - line.width(big)) / 2.0, baseline, big, t, &mut orbs);
        let left = stamp.area.left + (stamp.area.width - picture.width) / 2;
        // Two of them may cover each other.
        let lines = picture.pixels.chunks_exact(picture.width.max(1) as usize);
        for (row, line) in rows(canvas, width, Area { left, width: picture.width, ..stamp.area }).zip(lines) {
            row.iter_mut().zip(line).for_each(|(pixel, color)| *pixel = over(*pixel, *color));
        }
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
    // The sign is there from the start, so it does not change the size later either.
    let sign = if label.danger { size * 0.6 } else { 0.0 };
    let wide = line.width(big);
    let width = ((wide + size * 0.8).max(size * 2.8) + sign).ceil();
    let (mut picture, _) = plate(width as i32, height, size / 40.0, t);
    let corner = picture.margin as f32;
    if label.danger {
        picture.warning((corner + size * 0.6, corner + size * 0.5), size * 0.24, t);
    }
    // The middle of the capital letters is the middle of the plate.
    let baseline = (corner + size * 0.5 + big * 0.36).round();
    line.draw(&mut picture, corner + sign + (width - sign - wide) / 2.0, baseline, big, t, &mut HashMap::new());
    picture
}

pub(crate) fn named(name: ThemeName) -> &'static Theme {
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
    /// How large the orb is, compared with the number.
    orb_size: f32,
}

impl<'a> Line<'a> {
    const UNIT: f32 = 0.6875;
    const ORB: f32 = 1.1875;
    const GAP: f32 = 0.125;

    fn of(label: &'a Label) -> Self {
        let orb = pictures::picture(&label.currency);
        let name = currency_names(&label.currency).0;
        let unit = if orb.is_some() { name.split_once(' ').map_or("", |(letter, _)| letter) } else { name };
        Self { label, unit, orb, orb_size: Self::ORB }
    }

    fn before_unit(&self, big: f32) -> f32 {
        if self.unit.is_empty() {
            0.0
        } else {
            big * Self::GAP
        }
    }

    fn width(&self, big: f32) -> f32 {
        let orb = if self.orb.is_some() { big * (Self::GAP + self.orb_size) } else { 0.0 };
        letters(Weight::Semibold, &self.label.amount, big, 0.0, 0.0).1
            + self.before_unit(big)
            + letters(Weight::Semibold, self.unit, big * Self::UNIT, 0.0, 0.0).1
            + orb
    }

    fn draw(&self, picture: &mut Picture, x: f32, baseline: f32, big: f32, t: &Theme, orbs: &mut HashMap<(String, i32), Picture>) {
        let (amount, end) = letters(Weight::Semibold, &self.label.amount, big, x, baseline);
        let (unit, end) = letters(Weight::Semibold, self.unit, big * Self::UNIT, end + self.before_unit(big), baseline);
        if let Some(orb) = &self.orb {
            // Its middle is at the middle of the digits.
            let (side, middle) = (big * self.orb_size, baseline - big * 0.35);
            let size = side.round() as i32;
            let orb = orbs.entry((self.label.currency.clone(), size)).or_insert_with(|| scaled(orb, size));
            picture.put(orb, (end + big * Self::GAP).round() as i32, (middle - side / 2.0).round() as i32);
        }
        // Mixing the two up would be expensive, so Divine Orbs stand out.
        let ink = if self.label.currency == "divine" { t.accent } else { t.text };
        picture.write(Weight::Semibold, amount.into_iter().chain(unit), ink);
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
    let mut line = Line::of(label);
    let mut big = size * 0.32;
    if height < SMALL {
        // There the number is hard to read, so it gets some of the room of the orb. It still fits on the dark strip.
        (big, line.orb_size) = (size * 0.38, 0.8);
    }
    let wanted = line.width(big);
    let room = (right - left - 2 * edge) as f32 - size * 0.06;
    let shrink = (room / wanted.max(1.0)).min(1.0);
    let x = (left + right) as f32 / 2.0 - wanted * shrink / 2.0;
    let baseline = (bottom as f32 - edge as f32 - size * 0.09).round();
    line.draw(&mut picture, x, baseline, big * shrink, t, orbs);
    if label.danger {
        // In the corner, so that the item stays visible.
        let r = size * 0.15;
        let inside = edge as f32 + r * 1.3;
        picture.warning((left as f32 + inside, top as f32 + inside), r, t);
    }
    picture
}

#[cfg(test)]
mod tests {
    use super::*;
    use marks::{Container, Layout, Tab};
    use settings::StashTab;
    use trade::Icon;

    fn stamp(amount: &str, currency: &str, left: i32, cell: i32) -> Stamp {
        let label = Label { amount: amount.into(), currency: currency.into(), tone: Tone::Sure, ..Label::default() };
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
    fn in_a_small_cell_the_orb_leaves_more_room_for_the_number() {
        pictures::set_pictures(vec![red()]);
        for (cell, wanted) in [(26, 0.25..0.33), (35, 0.25..0.33), (40, 0.36..0.4), (53, 0.36..0.4), (105, 0.36..0.4)] {
            let picture = draw(cell, cell, &[stamp("35", "red", 0, cell)], ThemeName::Ember);
            let side = (picture.pixels.iter().filter(|p| **p == 0xffff0000).count() as f32).sqrt() / cell as f32;
            assert!(wanted.contains(&side), "{cell}: {side}");
        }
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
                let label = Label { amount: text.into(), currency: currency.into(), tone, ..Label::default() };
                let picture = draw_tip(&label, height, ThemeName::Ember);
                assert_eq!(picture.height - 2 * picture.margin, height);
                assert_eq!(picture.pixels.len(), (picture.width * picture.height) as usize);
                // Windows adds the colours to the background, so none may be larger than the alpha.
                assert!(picture.pixels.iter().all(|p| (0..3).all(|i| (p >> (i * 8)) & 0xff <= p >> 24)));
                picture
            };
            let waiting = plate("…", "", Tone::Waiting).width;
            for (amount, currency) in [("35", "red"), ("~1", "divine"), ("7", "chaos")] {
                assert_eq!(plate(amount, currency, Tone::Sure).width, waiting, "{amount} {currency} at {height}");
            }
            // Whatever is written, there is space on both sides of it.
            for (text, currency) in [("Not a waystone or a tablet", ""), ("~1250", "red"), ("99", "perfect-chaos-orb")] {
                let picture = plate(text, currency, Tone::Unsure);
                let (width, edge) = (picture.width - 2 * picture.margin, picture.margin);
                let at = |x: i32, y: i32| picture.pixels[((y + edge) * picture.width + x + edge) as usize];
                // The corners are round, so the paper is looked for in the middle.
                let is_empty = |x: i32| (height / 4..height * 3 / 4).all(|y| at(x, y) == at(3, height / 2));
                let margin = (height as f32 * 0.35) as i32;
                assert!((3..margin).all(|x| is_empty(x) && is_empty(width - 1 - x)), "{text} at {height}");
                assert!(!(margin..width - margin).all(is_empty));
            }
        }
    }

    #[test]
    fn a_hanging_price_covers_only_a_part_of_its_place() {
        pictures::set_pictures(vec![red()]);
        let place = Area { left: 20, top: 10, width: 117, height: 24 };
        for (amount, currency) in [("2", "divine"), ("~1250", "red"), ("…", ""), ("?", ""), ("~99999", "perfect-chaos-orb")] {
            let mut canvas = vec![0; 160 * 40];
            let stamp = Stamp { area: place, ..stamp(amount, currency, 0, 0) };
            draw_loose(&mut canvas, 160, &[stamp], ThemeName::Ember);
            let drawn: Vec<(i32, i32)> = (0..160 * 40).filter(|i| canvas[*i as usize] != 0).map(|i| (i % 160, i / 160)).collect();
            let inside = |(x, y): &(i32, i32)| (20..137).contains(x) && (10..34).contains(y);
            assert!(!drawn.is_empty() && drawn.iter().all(inside), "{amount}");
            let (first, last) = (drawn.iter().map(|p| p.0).min().unwrap(), drawn.iter().map(|p| p.0).max().unwrap());
            assert!((first + last - 2 * 20 - 116).abs() <= 1, "{amount} is in the middle: {first} to {last}");
            assert!(canvas.iter().all(|p| (0..3).all(|i| (p >> (i * 8)) & 0xff <= p >> 24)));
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

    /// Numbers that look random, but are the same every time.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 32) as usize % sides
        }

        fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
            all[self.roll(all.len())]
        }

        fn label(&mut self) -> Label {
            Label {
                amount: self.one_of(&["2", "48", "~1250", "…", "?"]).into(),
                currency: self.one_of(&["divine", "red", "perfect-chaos-orb", ""]).into(),
                tone: self.one_of(&[Tone::Sure, Tone::Unsure, Tone::Waiting, Tone::Unknown]),
                danger: self.roll(4) == 0,
            }
        }

        fn change(&mut self, stamps: &mut Vec<Stamp>, places: &[Area]) {
            let what = self.roll(10);
            if what < 3 || stamps.is_empty() {
                // It may be a cell that has a price already: then the last one is seen.
                let stamp = Stamp { area: self.one_of(places), label: self.label(), taken: false };
                return stamps.insert(self.roll(stamps.len() + 1), stamp);
            }
            let i = self.roll(stamps.len());
            match what {
                3 | 4 => drop(stamps.remove(i)),
                5 => stamps[i].taken ^= true,
                6 => stamps[i].label.danger ^= true,
                7 => stamps.rotate_left(i),
                8 => stamps.iter_mut().for_each(|stamp| stamp.label.amount = "7".into()),
                _ => stamps[i].label = self.label(),
            }
        }
    }

    #[test]
    fn a_changed_price_leaves_the_same_picture_as_a_new_drawing() {
        pictures::set_pictures(vec![red()]);
        let (mut dice, mut painter) = (Dice(0x5eed), StampPainter::default());
        for (height, kind, container) in [
            (1080, StashTab::Quad, Container::Stash),
            (1440, StashTab::Quad, Container::Stash),
            (1080, StashTab::Off, Container::Inventory),
            (1440, StashTab::Normal, Container::Stash),
        ] {
            let layout = Layout::of(Area { left: 0, top: 0, width: height * 16 / 9, height }, Tab::new(kind, false));
            let grid = layout.grid(container).unwrap();
            let Area { width, height, .. } = grid.whole();
            // The first cells and the last ones, so that most prices have neighbours and the edges are reached.
            let (columns, rows) = grid.size();
            let columns = [0, 1, 2, columns - 1];
            let places: Vec<Area> = [0, 1, rows - 1].iter().flat_map(|row| columns.map(|column| grid.place((column, *row)))).collect();
            // A new window: nobody knows what is in its memory.
            let mut canvas = vec![0xdeadbeef; (width * height) as usize];
            let mut window = canvas.clone();
            let mut stamps = Vec::new();
            for step in 0..90 {
                (0..dice.roll(3)).for_each(|_| dice.change(&mut stamps, &places));
                stamps.truncate(9);
                if dice.roll(30) == 0 {
                    pictures::set_pictures(vec![red()]);
                }
                let theme = if step % 40 < 35 { ThemeName::Ember } else { ThemeName::Abyss };
                let changed = painter.draw(&mut canvas, width, &stamps, theme);
                // The window gets no more than it is told about.
                for y in changed.top..changed.top + changed.height {
                    let row = (y * width + changed.left) as usize..(y * width + changed.left + changed.width) as usize;
                    window[row.clone()].copy_from_slice(&canvas[row]);
                }
                let new = draw(width, height, &stamps, theme).pixels;
                assert!(canvas == new, "step {step} with cells of {}: {stamps:?}", places[0].width);
                assert!(window == new, "step {step} with cells of {}: only {changed:?} was told", places[0].width);
            }
        }
    }

    #[test]
    fn only_the_cell_with_another_price_is_drawn_again() {
        let changed = || {
            let mut stamps: Vec<Stamp> = (0..8).map(|i| stamp(&i.to_string(), "divine", i * 35, 35)).collect();
            let (mut painter, mut canvas) = (StampPainter::default(), vec![0; 280 * 35]);
            painter.draw(&mut canvas, 280, &stamps, ThemeName::Ember);
            stamps[5].label.amount = "99".into();
            let new_price = painter.draw(&mut canvas, 280, &stamps, ThemeName::Ember);
            stamps.remove(2);
            [new_price, painter.draw(&mut canvas, 280, &stamps, ThemeName::Ember)]
        };
        let cells = [5, 2].map(|i| stamp("", "", i * 35, 35).area);
        // Another test may add a picture at the same moment, and then everything is drawn again.
        assert!((0..100).any(|_| changed() == cells), "{:?}", changed());
    }

    #[test]
    fn only_prices_that_are_gone_are_forgotten() {
        let mut stamps: Vec<Stamp> = (0..3).map(|i| stamp("5", ["divine", "chaos", "exalted"][i], i as i32 * 26, 26)).collect();
        let (mut painter, mut canvas) = (StampPainter::default(), vec![0; 78 * 26]);
        for price in 0..50 {
            stamps[1].label.amount = price.to_string();
            painter.draw(&mut canvas, 78, &stamps, ThemeName::Ember);
            assert!(stamps.iter().all(|stamp| painter.cells.contains_key(&stamp.label)), "{price}");
            assert!(painter.cells.len() <= 2 + KEPT_FOR as usize, "{price}: {}", painter.cells.len());
        }
    }

    #[test]
    fn a_dangerous_item_has_a_sign() {
        for cell in [26, 53, 105] {
            let drawn = |danger| {
                let mut stamp = stamp("2", "divine", 0, cell);
                stamp.label.danger = danger;
                draw(cell, cell, &[stamp], ThemeName::Ember)
            };
            // How much of the cell has this colour.
            let count = |picture: &Picture, color: Color32| picture.pixels.iter().filter(|p| **p == packed(color)).count() as i32;
            let theme = named(ThemeName::Ember);
            let (safe, dangerous) = (drawn(false), drawn(true));
            assert_eq!(count(&safe, theme.bad), 0);
            assert!(count(&dangerous, theme.bad) > 0, "{cell}");
            // The item and its price are as visible as before.
            let at = |picture: &Picture, x: i32, y: i32| picture.pixels[(y * cell + x) as usize];
            let is_same = |x: i32, y: i32| at(&safe, x, y) == at(&dangerous, x, y);
            assert!((0..cell).all(|y| (cell / 2..cell).all(|x| is_same(x, y))));
            assert!((cell / 2 + 2..cell).all(|y| (0..cell).all(|x| is_same(x, y))), "{cell}");
        }
    }
}
