//! Draws the pictures of the currencies and tablets. When they cannot be loaded, simple coins and slabs
//! are drawn instead.

use super::widgets::{coin, slab};
use crate::pictures::{are_awaited, base, picture};
use eframe::egui::{Color32, Context, Id, Painter, Pos2, Rect, TextureFilter, TextureHandle, TextureOptions, Vec2};

fn texture(context: &Context, name: &str) -> Option<TextureHandle> {
    let name = base(name);
    let id = Id::new(("picture", name));
    if let Some(known) = context.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(known);
    }
    let picture = picture(name)?;
    // They are drawn several times smaller than they are.
    let options = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
    let texture = context.load_texture(name, picture, options);
    context.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Draws the orb in a square with this side.
pub fn orb(painter: &Painter, center: Pos2, side: f32, currency: &str) {
    if !draw(painter, center, side, currency, 1.0) {
        coin(painter, center, side * 0.4, currency);
    }
}

/// The same for a tablet. `name` is the English name of its type or of a unique one of this type.
pub fn tablet(painter: &Painter, center: Pos2, side: f32, name: &str, base: &str, opacity: f32) {
    if !draw(painter, center, side, name, opacity) {
        slab(painter, center, side * 0.4, base, opacity);
    }
}

/// Returns `false` when there is no picture, and none is going to come.
fn draw(painter: &Painter, center: Pos2, side: f32, name: &str, opacity: f32) -> bool {
    let Some(texture) = texture(painter.ctx(), name) else { return are_awaited() };
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    painter.image(texture.id(), Rect::from_center_size(center, Vec2::splat(side)), whole, Color32::WHITE.gamma_multiply(opacity));
    true
}
