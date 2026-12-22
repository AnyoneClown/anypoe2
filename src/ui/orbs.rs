//! Pictures of the currencies. The real ones belong to Grinding Gear Games, so they are not a part
//! of this program: it takes them from the server of the game, like the trade site does. Until
//! they are loaded, or without a connection, simple coins are drawn instead, and over the waystones
//! the name of the currency is written.

use super::widgets::coin;
use crate::trade::Icon;
use eframe::egui::{Color32, ColorImage, Context, Id, Painter, Pos2, Rect, TextureFilter, TextureHandle, TextureOptions, Vec2};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, RwLock};

static PICTURES: RwLock<BTreeMap<String, Arc<ColorImage>>> = RwLock::new(BTreeMap::new());
/// How many times pictures were added.
static VERSION: AtomicUsize = AtomicUsize::new(0);

/// Pictures that cannot be read are left out.
pub fn set_pictures(icons: Vec<Icon>) {
    let read = icons.into_iter().filter_map(|icon| Some((icon.currency, Arc::new(decode(&icon.png)?))));
    PICTURES.write().unwrap_or_else(|e| e.into_inner()).extend(read);
    VERSION.fetch_add(1, SeqCst);
}

/// What was drawn before this number changed may lack pictures that are known now.
pub fn pictures_version() -> usize {
    VERSION.load(SeqCst)
}

pub(super) fn picture(currency: &str) -> Option<Arc<ColorImage>> {
    PICTURES.read().unwrap_or_else(|e| e.into_inner()).get(base(currency)).cloned()
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size().filter(|size| *size <= 1024 * 1024)?];
    let info = reader.next_frame(&mut pixels).ok()?;
    let size = [info.width as usize, info.height as usize];
    (info.color_type == png::ColorType::Rgba).then(|| ColorImage::from_rgba_unmultiplied(size, &pixels[..info.buffer_size()]))
}

/// `Greater` and `Perfect` orbs have the picture of the usual ones.
fn base(currency: &str) -> &str {
    let plain = currency.trim_start_matches("greater-").trim_start_matches("perfect-");
    match plain {
        "exalted-orb" => "exalted",
        "chaos-orb" => "chaos",
        "regal-orb" => "regal",
        "orb-of-augmentation" => "aug",
        "orb-of-transmutation" => "transmute",
        other => other,
    }
}

fn texture(context: &Context, currency: &str) -> Option<TextureHandle> {
    let currency = base(currency);
    let id = Id::new(("orb", currency));
    if let Some(known) = context.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(known);
    }
    let picture = picture(currency)?;
    // They are drawn several times smaller than they are.
    let options = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
    let texture = context.load_texture(currency, picture, options);
    context.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Draws the orb in a square with this side.
pub fn orb(painter: &Painter, center: Pos2, side: f32, currency: &str) {
    match texture(painter.ctx(), currency) {
        Some(texture) => {
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(texture.id(), Rect::from_center_size(center, Vec2::splat(side)), whole, Color32::WHITE);
        }
        None => coin(painter, center, side * 0.4, currency),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_read() {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&[200, 200, 200, 255, 90, 90, 90, 0]).unwrap();
        let image = decode(&file).unwrap();
        assert_eq!((image.size, &image.pixels[..]), ([2, 1], &[Color32::from_gray(200), Color32::TRANSPARENT][..]));
        assert!(decode(b"<!DOCTYPE html>").is_none() && decode(&file[..40]).is_none());
    }

    #[test]
    fn better_orbs_share_the_picture() {
        for (currency, picture) in [
            ("perfect-chaos-orb", "chaos"),
            ("greater-orb-of-transmutation", "transmute"),
            ("greater-regal-orb", "regal"),
            ("divine", "divine"),
        ] {
            assert_eq!(base(currency), picture);
        }
    }
}
