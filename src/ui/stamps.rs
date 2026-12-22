//! Draws the prices over the inventory and the stash. Their windows are not egui's, because they
//! have to be transparent and let clicks through, so the picture is made pixel by pixel.

use super::format::currency_names;
use super::orbs;
use super::theme::{Theme, THEMES};
use crate::marks::{Stamp, Tone};
use crate::settings::ThemeName;
use ab_glyph::{point, Font, FontRef, Glyph, PxScale, ScaleFont};
use eframe::egui::{Color32, ColorImage};
use std::sync::OnceLock;

/// Pixels as Windows wants them: 0xAARRGGBB with the colours already multiplied by the alpha.
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Picture {
    fn blend(&mut self, x: i32, y: i32, color: Color32, coverage: f32) {
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return;
        }
        let pixel = &mut self.pixels[(y * self.width + x) as usize];
        let coverage = coverage.clamp(0.0, 1.0);
        let left = 1.0 - coverage * color.a() as f32 / 255.0;
        let mix = |shift: u32, new: u8| {
            let old = (*pixel >> shift & 0xff) as f32;
            ((old * left + new as f32 * coverage).round().min(255.0) as u32) << shift
        };
        *pixel = mix(24, color.a()) | mix(16, color.r()) | mix(8, color.g()) | mix(0, color.b());
    }

    /// From the left top corner up to, but not including, the right bottom one.
    fn fill(&mut self, [left, top, right, bottom]: [i32; 4], color: Color32) {
        for y in top..bottom {
            for x in left..right {
                self.blend(x, y, color, 1.0);
            }
        }
    }

    /// Draws a picture in a square. Every pixel is the average of those it covers, or small pictures
    /// would look ragged.
    fn image(&mut self, image: &ColorImage, left: i32, top: i32, side: i32) {
        let [width, height] = image.size;
        // Which pixels of the original one pixel covers, and how much of each.
        let covered = |at: i32, size: usize| {
            let step = size as f32 / side as f32;
            let (from, to) = (at as f32 * step, (at + 1) as f32 * step);
            let last = (to.ceil() as usize).min(size);
            (from as usize..last).map(move |i| (i, (to.min(i as f32 + 1.0) - from.max(i as f32)).max(0.0) / step))
        };
        for y in 0..side {
            for x in 0..side {
                let mut sum = [0.0; 4];
                for (row, tall) in covered(y, height) {
                    for (column, wide) in covered(x, width) {
                        let pixel = image.pixels[row * width + column].to_array();
                        sum.iter_mut().zip(pixel).for_each(|(sum, value)| *sum += value as f32 * tall * wide);
                    }
                }
                let [r, g, b, a] = sum.map(|value| value.round() as u8);
                self.blend(left + x, top + y, Color32::from_rgba_premultiplied(r, g, b, a), 1.0);
            }
        }
    }

    fn frame(&mut self, [left, top, right, bottom]: [i32; 4], width: i32, color: Color32) {
        self.fill([left, top, right, top + width], color);
        self.fill([left, bottom - width, right, bottom], color);
        self.fill([left, top + width, left + width, bottom - width], color);
        self.fill([right - width, top + width, right, bottom - width], color);
    }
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

pub fn draw(width: i32, height: i32, stamps: &[Stamp], theme: ThemeName) -> Picture {
    let theme = THEMES.iter().find(|t| t.name == theme).unwrap_or(&THEMES[0]);
    let mut picture = Picture { width, height, pixels: vec![0; (width.max(0) * height.max(0)) as usize] };
    for stamp in stamps {
        draw_one(&mut picture, stamp, theme);
    }
    picture
}

fn draw_one(picture: &mut Picture, stamp: &Stamp, t: &Theme) {
    let (area, label) = (stamp.area, &stamp.label);
    let size = area.height as f32;
    let color = match label.tone {
        _ if stamp.taken => t.good,
        Tone::Sure => t.accent,
        Tone::Unsure => t.warn,
        Tone::Waiting => t.dim,
        Tone::Unknown => t.bad,
    };
    let edge = ((size * if stamp.taken { 0.06 } else { 0.036 }).round() as i32).max(1);
    let outer = [area.left + 1, area.top + 1, area.left + area.width - 1, area.top + area.height - 1];
    let [left, top, right, bottom] = outer;
    picture.fill([left, bottom - (size * 0.42).round() as i32, right, bottom], t.chrome.gamma_multiply(0.92));
    picture.frame(outer, edge, color);
    // A dark line inside sets the frame off from a bright icon.
    picture.frame([left + edge, top + edge, right - edge, bottom - edge], 1, Color32::from_black_alpha(140));

    // The number and the orb on one line, as large as fits. The better orbs look like the usual ones,
    // so a letter is written for them, and without a picture the whole name.
    let orb = orbs::picture(&label.currency);
    let name = currency_names(&label.currency).0;
    let unit = if orb.is_some() { name.split_once(' ').map_or("", |(letter, _)| letter) } else { name };
    let (big, small, side) = (size * 0.32, size * 0.22, if orb.is_some() { size * 0.38 } else { 0.0 });
    let gap = |shown: bool| if shown { size * 0.04 } else { 0.0 };
    let (before_unit, before_orb) = (gap(!unit.is_empty()), gap(orb.is_some()));
    let wanted = letters(&label.amount, big, 0.0, 0.0).1 + before_unit + letters(unit, small, 0.0, 0.0).1 + before_orb + side;
    let room = (right - left - 2 * edge) as f32 - size * 0.06;
    let shrink = (room / wanted.max(1.0)).min(1.0);
    let x = (left + right) as f32 / 2.0 - wanted * shrink / 2.0;
    let baseline = (bottom as f32 - edge as f32 - size * 0.09).round();
    let (amount, end) = letters(&label.amount, big * shrink, x, baseline);
    let (unit, end) = letters(unit, small * shrink, end + before_unit * shrink, baseline);
    if let Some(orb) = orb {
        // Its middle is at the middle of the digits.
        let (side, middle) = (side * shrink, baseline - big * shrink * 0.35);
        picture.image(&orb, (end + before_orb * shrink).round() as i32, (middle - side / 2.0).round() as i32, side.round() as i32);
    }
    // Mixing the two up would be expensive, so Divine Orbs stand out.
    let ink = if label.currency == "divine" { t.accent } else { t.text };
    for glyph in amount.into_iter().chain(unit) {
        let Some(outline) = font().outline_glyph(glyph) else { continue };
        let corner = outline.px_bounds().min;
        outline.draw(|x, y, coverage| picture.blend(corner.x as i32 + x as i32, corner.y as i32 + y as i32, ink, coverage));
    }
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
        Icon { currency: "red".into(), png }
    }

    #[test]
    fn a_picture_takes_the_place_of_the_name() {
        orbs::set_pictures(vec![red()]);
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
        let scaled = |pixels: Vec<Color32>, side: i32| {
            let mut picture = Picture { width: side, height: side, pixels: vec![0; (side * side) as usize] };
            picture.image(&ColorImage::new([64, 64], pixels), 0, 0, side);
            picture.pixels
        };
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
    fn a_price_stays_in_its_cell() {
        orbs::set_pictures(vec![red()]);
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
