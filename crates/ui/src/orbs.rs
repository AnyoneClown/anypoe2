//! Draws the pictures of the currencies and tablets. When they cannot be loaded, simple coins and slabs
//! are drawn instead.

use super::theme::theme;
use super::widgets::{coin, slab, stroke};
use eframe::egui::{vec2, Color32, Context, Id, Painter, Pos2, Rect, Shape, TextureFilter, TextureHandle, TextureOptions, Vec2};
use pictures::{are_awaited, base, picture};

fn texture(context: &Context, name: &str) -> Option<TextureHandle> {
    let name = base(name);
    let id = Id::unique(("picture", name));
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

/// The same for anything that is exchanged. Its picture is loaded when the first of them is in the list, and until then there
/// is only a faint sign, which the picture may replace without a jolt.
pub fn good(painter: &Painter, center: Pos2, side: f32, name: &str) {
    if !draw(painter, center, side, name, 1.0) {
        let r = side * 0.26;
        let corners = [vec2(0.0, -r), vec2(r, 0.0), vec2(0.0, r), vec2(-r, 0.0)].map(|corner| center + corner);
        painter.add(Shape::closed_line(corners.to_vec(), stroke(1.5, theme().line)));
    }
}

/// The picture of a type of rare items, as large as this place allows. Returns `false` when it is not there yet.
pub fn item(painter: &Painter, place: Rect, name: Option<&str>) -> bool {
    let Some(texture) = name.and_then(|name| texture(painter.ctx(), name)) else { return false };
    let size = texture.resolution_vec2();
    let size = size * (place.width() / size.x).min(place.height() / size.y);
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    painter.image(texture.id(), Rect::from_center_size(place.center(), size), whole, Color32::WHITE);
    true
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
