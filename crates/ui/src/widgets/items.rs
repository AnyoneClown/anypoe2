//! How tablets, coins and prices are drawn, and the bars that tell how far a price can be trusted.

use super::icons::{arc, at};
use super::{stroke, ROUND};
use crate::format;
use crate::orbs::{self, orb, tablet};
use crate::theme::{confidence_color, regular, semibold, tablet_color, theme, Theme};
use eframe::egui::{pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use item::{Gear, Item, Tablet};
use pricing::Confidence;
use trade::currency_names;

// ---------- tablets ----------

/// A plain tablet with a sign in the colour of its type.
pub(crate) fn slab(painter: &Painter, c: Pos2, r: f32, base: &str, opacity: f32) {
    let color = |hex: u32| Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8).gamma_multiply(opacity);
    let sign = tablet_color(base).gamma_multiply(opacity);
    let side = [(0.62, -0.95), (0.85, -0.8), (0.85, 0.95), (0.62, 0.8)];
    painter.add(Shape::convex_polygon(at(c, r, &side), color(0x2b3331), Stroke::NONE));
    let face = [(-0.72, -0.95), (0.62, -0.95), (0.62, 0.8), (0.4, 0.95), (-0.72, 0.95), (-0.85, 0.75), (-0.85, -0.8)];
    painter.add(Shape::convex_polygon(at(c, r, &face), color(0x59635f), stroke((r * 0.07).max(0.8), color(0x87928d))));
    let center = c + vec2(-0.1, 0.0) * r;
    painter.circle_stroke(center, r * 0.44, stroke((r * 0.11).max(1.0), sign));
    painter.circle_filled(center, r * 0.17, sign);
}

/// The picture of a tablet on a tile with a glow in the colour of its type.
pub(crate) fn tablet_tile(painter: &Painter, rect: Rect, item: &Tablet) {
    let t = theme();
    let (base, name) = (item.base.name(), item.unique.unwrap_or(item.base).name());
    let color = tablet_color(base);
    painter.rect_filled(rect, ROUND, t.inset);
    let inside = painter.with_clip_rect(rect.shrink(1.0).intersect(painter.clip_rect()));
    for part in [0.62, 0.5, 0.38, 0.26] {
        inside.circle_filled(rect.center(), rect.width() * part, color.gamma_multiply(0.07));
    }
    painter.rect_stroke(rect, ROUND, stroke(1.0, t.line.lerp_to_gamma(color, 0.35)), StrokeKind::Inside);
    tablet(painter, rect.center(), rect.width() - 4.0, name, base, 1.0);
}

/// The picture of something whose name says everything, on a tile like that of a tablet.
pub(crate) fn good_tile(painter: &Painter, rect: Rect, item: &Item) {
    let t = theme();
    painter.rect_filled(rect, ROUND, t.inset);
    painter.rect_stroke(rect, ROUND, stroke(1.0, t.line), StrokeKind::Inside);
    orbs::good(painter, rect.center(), rect.width() - 8.0, item.picture().unwrap_or(&item.name));
}

/// The picture of a rare item, or a word for its class until it is there.
pub(crate) fn gear_tile(painter: &Painter, rect: Rect, gear: &Gear) {
    let t = theme();
    painter.rect_filled(rect, ROUND, t.inset);
    // Most weapons and armours are dark, and could hardly be seen without some light behind them.
    let inside = painter.with_clip_rect(rect.shrink(1.0).intersect(painter.clip_rect()));
    for part in 1..=10 {
        inside.circle_filled(rect.center(), rect.height() * 0.07 * part as f32, t.dim.gamma_multiply(0.03));
    }
    painter.rect_stroke(rect, ROUND, stroke(1.0, t.line), StrokeKind::Inside);
    if !orbs::item(painter, rect.shrink(3.0), gear.picture) {
        let size = if rect.width() < 40.0 { 9.0 } else { 11.0 };
        painter.text(rect.center(), Align2::CENTER_CENTER, format::short_class(gear.class.category), regular(size), t.dim);
    }
}

/// How many maps a tablet is still good for, in rows of five. `most` is how many a new one has.
pub(crate) fn pips(painter: &Painter, center_top: Pos2, uses: i32, most: i32) {
    let t = theme();
    const SIZE: Vec2 = vec2(8.0, 4.0);
    const GAP: f32 = 3.0;
    for i in 0..most.max(uses).clamp(0, 10) {
        let (row, column) = (i / 5, i % 5);
        let left = center_top.x - (SIZE.x * 5.0 + GAP * 4.0) / 2.0;
        let min = pos2(left + column as f32 * (SIZE.x + GAP), center_top.y + row as f32 * (SIZE.y + GAP));
        painter.rect_filled(Rect::from_min_size(min, SIZE), 1, if i < uses { t.accent } else { t.line });
    }
}

// ---------- currency ----------

/// A small coin in the colours of the orb.
pub(crate) fn coin(painter: &Painter, c: Pos2, r: f32, currency: &str) {
    let color = |hex: u32| Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    let has = |word: &str| currency.contains(word);
    // The rim, the face and the sign on it.
    let (rim, face, sign) = match currency {
        "divine" => (0xffe9a8, 0xd9a13a, 0xfff7dd),
        "mirror" => (0xf2f6fa, 0x8fa3b5, 0xffffff),
        "vaal" => (0xe0705f, 0x7d1f1c, 0xffb3a3),
        "annul" => (0xe9e2f7, 0x6d5f94, 0xffffff),
        "alch" => (0xf4e27a, 0x8c7420, 0xfff6c4),
        "chance" => (0xd9b08c, 0x7a5233, 0xffe2c6),
        _ if has("exalted") => (0xf0dcae, 0x9c7a45, 0xfff3d6),
        _ if has("chaos") => (0xb9c7a4, 0x59653f, 0xeaf3d8),
        _ if has("regal") => (0xb9cdf5, 0x3f5b9c, 0xe6efff),
        _ if has("aug") => (0x9fd0ef, 0x2f6d94, 0xe0f3ff),
        _ if has("trans") => (0xa9b8e8, 0x47579a, 0xe5eaff),
        _ => (0xc8c8c8, 0x666666, 0xf0f0f0),
    };
    let (rim, face, sign) = (color(rim), color(face), color(sign));
    painter.circle(c, r, face, stroke((r * 0.24).max(1.0), rim));
    let filled = |points: &[(f32, f32)]| {
        painter.add(Shape::convex_polygon(at(c, r, points), sign, Stroke::NONE));
    };
    match currency {
        "divine" => {
            painter.circle_filled(c, r * 0.36, sign);
        }
        _ if has("exalted") => filled(&[(0.0, -0.55), (0.42, 0.0), (0.0, 0.55), (-0.42, 0.0)]),
        _ if has("chaos") => {
            for i in 0..3 {
                let turn = i as f32 / 3.0;
                painter.add(Shape::line(arc(c, r * 0.42, turn, turn + 0.2), stroke((r * 0.24).max(1.0), sign)));
            }
        }
        _ => filled(&[(-0.38, -0.38), (0.38, -0.38), (0.38, 0.38), (-0.38, 0.38)]),
    }
    // Greater and Perfect versions have one and two pips.
    let pips = if currency.starts_with("greater") {
        1
    } else if currency.starts_with("perfect") {
        2
    } else {
        0
    };
    for i in 0..pips {
        painter.circle(c + vec2(0.85 - i as f32 * 0.75, 0.85) * r, r * 0.28, sign, stroke(1.0, face));
    }
}

/// The word for the currency stands back a little behind the number, unless that is faint itself.
pub(crate) fn unit_ink(ink: Color32, t: &Theme) -> Color32 {
    if ink == t.faint {
        ink
    } else {
        ink.gamma_multiply(0.85)
    }
}

/// Draws `35 chaos` and the orb with the left or right edge at `pos` and returns the area it takes.
pub(crate) fn price(painter: &Painter, pos: Pos2, anchor: Align2, size: f32, amount: &str, currency: &str, color: Color32) -> Rect {
    let side = (size * 1.45).round();
    let unit = currency_names(currency).0;
    let number = painter.layout_no_wrap(amount.to_string(), semibold(size), color);
    let unit = painter.layout_no_wrap(unit.to_string(), regular((size * 0.8).max(12.0)), unit_ink(color, theme()));
    let gap = size * 0.25;
    let total = vec2(number.size().x + gap + unit.size().x + gap + side, number.size().y.max(side));
    let rect = anchor.anchor_size(pos, total);
    let baseline = rect.center().y + number.size().y / 2.0;
    let unit_x = rect.left() + number.size().x + gap;
    painter.galley(pos2(rect.left(), rect.center().y - number.size().y / 2.0), number, color);
    // Both words stand on the same line although they differ in size.
    let descent = size * 0.05;
    painter.galley(pos2(unit_x, baseline - unit.size().y - descent), unit, color);
    orb(painter, pos2(rect.right() - side / 2.0, rect.center().y), side, currency);
    rect
}

/// Three bars like a signal meter: the state is visible even without telling the colours apart.
pub(crate) fn confidence_bars(painter: &Painter, left_bottom: Pos2, height: f32, confidence: Confidence) {
    let t = theme();
    let level = confidence as usize; // None, Low, Medium, High
    for i in 0..3 {
        let h = height * [0.45, 0.72, 1.0][i];
        let bar = Rect::from_min_max(left_bottom + vec2(i as f32 * 4.5, -h), left_bottom + vec2(i as f32 * 4.5 + 3.0, 0.0));
        painter.rect_filled(bar, 1, if i < level { confidence_color(confidence) } else { t.line });
    }
}
