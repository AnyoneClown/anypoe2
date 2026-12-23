//! The building blocks of the interface. Icons are painted, so they need neither a font nor files.

use super::format;
use super::orbs::{orb, tablet};
use super::theme::{regular, semibold, tablet_color, theme};
use crate::item::Tablet;
use crate::pricing::Confidence;
use crate::settings::Choice;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2,
};
use std::f32::consts::TAU;
use std::ops::RangeInclusive;
use std::sync::Arc;

pub const ROUND: CornerRadius = CornerRadius::same(5);

pub fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

// ---------- text ----------

/// One line that ends in `…` when it does not fit.
pub fn elided(painter: &Painter, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    painter.layout_job(job)
}

/// A line of differently coloured pieces.
pub fn pieces(painter: &Painter, font: FontId, parts: &[(&str, Color32)], width: f32) -> Arc<Galley> {
    let mut job = LayoutJob { wrap: TextWrapping::truncate_at_width(width.max(0.0)), ..Default::default() };
    for (text, color) in parts {
        job.append(text, 0.0, TextFormat::simple(font.clone(), *color));
    }
    painter.layout_job(job)
}

/// Draws the galley with its anchor point at `pos` and returns the area it takes.
pub fn put(painter: &Painter, pos: Pos2, anchor: Align2, galley: Arc<Galley>) -> Rect {
    let rect = anchor.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, theme().text);
    rect
}

/// A paragraph that wraps.
pub fn note(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    ui.label(egui::RichText::new(text).size(12.5).color(color))
}

// ---------- icons ----------

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Close,
    Minimize,
    Settings,
    Open,
    Copy,
    Trash,
    Refresh,
    Paste,
    Plus,
    Minus,
    Check,
    Warning,
    Instant,
    Person,
    Hide,
    Sort,
}

/// Points around a centre, given in units of `r`.
fn at(c: Pos2, r: f32, points: &[(f32, f32)]) -> Vec<Pos2> {
    points.iter().map(|(x, y)| c + vec2(x * r, y * r)).collect()
}

fn arc(c: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    (0..=20).map(|i| c + Vec2::angled((from + (to - from) * i as f32 / 20.0) * TAU) * r).collect()
}

/// Draws the icon about `2 * r` pixels in size.
pub fn icon(painter: &Painter, icon: Icon, c: Pos2, r: f32, color: Color32) {
    let s = stroke((r * 0.27).max(1.3), color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(at(c, r, points), s));
    };
    let closed = |points: &[(f32, f32)]| {
        painter.add(Shape::closed_line(at(c, r, points), s));
    };
    let filled = |points: &[(f32, f32)]| {
        painter.add(Shape::convex_polygon(at(c, r, points), color, Stroke::NONE));
    };
    match icon {
        Icon::Close => {
            line(&[(-0.7, -0.7), (0.7, 0.7)]);
            line(&[(-0.7, 0.7), (0.7, -0.7)]);
        }
        Icon::Minimize => line(&[(-0.8, 0.5), (0.8, 0.5)]),
        Icon::Settings => {
            for (y, knob) in [(-0.7, 0.35), (0.0, -0.4), (0.7, 0.15)] {
                line(&[(-1.0, y), (1.0, y)]);
                painter.circle_filled(c + vec2(knob, y) * r, r * 0.32, color);
            }
        }
        Icon::Open => {
            line(&[(-0.1, -0.7), (-0.8, -0.7), (-0.8, 0.8), (0.7, 0.8), (0.7, 0.1)]);
            line(&[(-0.1, 0.1), (0.85, -0.85)]);
            line(&[(0.3, -0.85), (0.85, -0.85), (0.85, -0.3)]);
        }
        Icon::Copy => {
            closed(&[(-0.35, -0.4), (0.8, -0.4), (0.8, 0.9), (-0.35, 0.9)]);
            line(&[(-0.7, 0.45), (-0.8, 0.45), (-0.8, -0.85), (0.35, -0.85), (0.35, -0.75)]);
        }
        Icon::Trash => {
            line(&[(-0.85, -0.55), (0.85, -0.55)]);
            line(&[(-0.3, -0.6), (-0.3, -0.9), (0.3, -0.9), (0.3, -0.6)]);
            line(&[(-0.6, -0.5), (-0.5, 0.9), (0.5, 0.9), (0.6, -0.5)]);
        }
        Icon::Refresh => {
            painter.add(Shape::line(arc(c, r * 0.8, 0.02, 0.8), s));
            filled(&[(0.95, -0.85), (0.95, -0.05), (0.2, -0.45)]);
        }
        Icon::Paste => {
            closed(&[(-0.75, -0.65), (0.75, -0.65), (0.75, 0.95), (-0.75, 0.95)]);
            filled(&[(-0.4, -0.95), (0.4, -0.95), (0.4, -0.35), (-0.4, -0.35)]);
        }
        Icon::Hide => line(&[(-0.75, -0.3), (0.0, 0.4), (0.75, -0.3)]),
        Icon::Sort => {
            for (y, end) in [(-0.65, 0.9), (0.0, 0.35), (0.65, -0.2)] {
                line(&[(-0.9, y), (end, y)]);
            }
        }
        Icon::Plus => {
            line(&[(-0.75, 0.0), (0.75, 0.0)]);
            line(&[(0.0, -0.75), (0.0, 0.75)]);
        }
        Icon::Minus => line(&[(-0.75, 0.0), (0.75, 0.0)]),
        Icon::Check => line(&[(-0.75, 0.05), (-0.2, 0.6), (0.8, -0.6)]),
        Icon::Warning => {
            closed(&[(0.0, -0.9), (0.95, 0.75), (-0.95, 0.75)]);
            line(&[(0.0, -0.3), (0.0, 0.2)]);
            painter.circle_filled(c + vec2(0.0, 0.48) * r, r * 0.13, color);
        }
        Icon::Instant => {
            filled(&[(0.25, -1.0), (0.1, 0.1), (-0.6, 0.1)]);
            filled(&[(-0.25, 1.0), (-0.1, -0.1), (0.6, -0.1)]);
        }
        Icon::Person => {
            painter.circle_filled(c + vec2(0.0, -0.45) * r, r * 0.42, color);
            filled(&[(-0.8, 0.9), (-0.65, 0.3), (-0.3, 0.1), (0.3, 0.1), (0.65, 0.3), (0.8, 0.9)]);
        }
    }
}

/// The program's own sign: a waystone.
pub fn logo(painter: &Painter, c: Pos2, r: f32) {
    let t = theme();
    let stone = [(0.0, -1.0), (0.72, -0.55), (0.72, 0.55), (0.0, 1.0), (-0.72, 0.55), (-0.72, -0.55)];
    painter.add(Shape::convex_polygon(at(c, r, &stone), t.accent.gamma_multiply(0.22), stroke((r * 0.14).max(1.2), t.accent)));
    painter.add(Shape::convex_polygon(at(c, r, &[(0.0, -0.5), (0.3, 0.0), (0.0, 0.5), (-0.3, 0.0)]), t.accent, Stroke::NONE));
}

// ---------- tablets ----------

/// A plain tablet with a sign in the colour of its type.
pub fn slab(painter: &Painter, c: Pos2, r: f32, base: &str, opacity: f32) {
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
pub fn tablet_tile(painter: &Painter, rect: Rect, item: &Tablet) {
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

/// How many maps a tablet is still good for, in rows of five. `most` is how many a new one has.
pub fn pips(painter: &Painter, center_top: Pos2, uses: i32, most: i32) {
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
pub fn coin(painter: &Painter, c: Pos2, r: f32, currency: &str) {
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

/// Draws `35 chaos` and the orb with the left or right edge at `pos` and returns the area it takes.
pub fn price(painter: &Painter, pos: Pos2, anchor: Align2, size: f32, amount: &str, currency: &str, color: Color32) -> Rect {
    let side = (size * 1.45).round();
    let unit = format::currency_names(currency).0;
    let number = painter.layout_no_wrap(amount.to_string(), semibold(size), color);
    let unit = painter.layout_no_wrap(unit.to_string(), regular((size * 0.8).max(12.0)), color.gamma_multiply(0.85));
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
pub fn confidence_bars(painter: &Painter, left_bottom: Pos2, height: f32, confidence: Confidence) {
    let t = theme();
    let level = confidence as usize; // None, Low, Medium, High
    for i in 0..3 {
        let h = height * [0.45, 0.72, 1.0][i];
        let bar = Rect::from_min_max(left_bottom + vec2(i as f32 * 4.5, -h), left_bottom + vec2(i as f32 * 4.5 + 3.0, 0.0));
        painter.rect_filled(bar, 1, if i < level { t.confidence(confidence) } else { t.line });
    }
}

// ---------- buttons ----------

fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(1.0), ROUND, stroke(1.5, theme().accent), StrokeKind::Outside);
    }
}

/// A square button with an icon and no frame, for the title bar and the headers.
pub fn icon_button(ui: &mut Ui, kind: Icon, size: Vec2, hint: &str) -> Response {
    let t = theme();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    if hovered {
        let fill = if kind == Icon::Close && size.x > 30.0 { Color32::from_rgb(0xb5, 0x33, 0x2c) } else { t.hover };
        ui.painter().rect_filled(rect, if size.x > 30.0 { CornerRadius::ZERO } else { ROUND }, fill);
    }
    icon(ui.painter(), kind, rect.center(), 5.5, if hovered { t.text } else { t.dim });
    focus_ring(ui, rect, &response);
    response.on_hover_text(hint)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Accent,
    Danger,
}

pub fn button(ui: &mut Ui, kind: Option<Icon>, text: &str, tone: Tone, enabled: bool) -> Response {
    let t = theme();
    let font = if tone == Tone::Accent { semibold(13.5) } else { regular(13.5) };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let icon_space = if kind.is_some() { 18.0 } else { 0.0 };
    let size = vec2(galley.size().x + icon_space + 20.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && response.hovered();
    let (fill, border, ink) = match tone {
        Tone::Accent => (if hovered { t.accent.lerp_to_gamma(Color32::WHITE, 0.18) } else { t.accent }, t.accent, t.on_accent),
        Tone::Danger if hovered => (t.bad.gamma_multiply(0.25), t.bad, t.text),
        _ if hovered => (t.hover, t.faint, t.text),
        _ => (t.surface, t.line, t.text),
    };
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.4) };
    ui.painter().rect(rect, ROUND, fade(fill), stroke(1.0, fade(border)), StrokeKind::Inside);
    if let Some(kind) = kind {
        icon(ui.painter(), kind, pos2(rect.left() + 17.0, rect.center().y), 5.0, fade(ink));
    }
    let pos = pos2(rect.left() + 10.0 + icon_space, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley_with_override_text_color(pos, galley, fade(ink));
    focus_ring(ui, rect, &response);
    response
}

/// Text that acts as a button.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    let t = theme();
    let galley = ui.painter().layout_no_wrap(text.to_string(), regular(12.5), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(2.0, 4.0), Sense::click());
    let color = if response.hovered() { t.text } else { t.accent };
    ui.painter().galley_with_override_text_color(rect.min + vec2(1.0, 2.0), galley, color);
    if response.hovered() {
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, stroke(1.0, color));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    focus_ring(ui, rect, &response);
    response
}

/// A row of options of which exactly one is on. Returns the one that was clicked.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, options: &[(T, &str)], current: T, width: Option<f32>) -> Option<T> {
    let t = theme();
    let galleys: Vec<_> =
        options.iter().map(|(_, label)| ui.painter().layout_no_wrap(label.to_string(), regular(13.0), Color32::PLACEHOLDER)).collect();
    let text_width: f32 = galleys.iter().map(|g| g.size().x).sum();
    let count = options.len() as f32;
    // The space left over is shared equally, so long labels get more room than short ones.
    let padding = width.map_or(9.0, |w| ((w - text_width) / count / 2.0).max(4.0));
    let size = vec2(text_width + padding * 2.0 * count, 28.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(rect, ROUND, t.inset, stroke(1.0, t.line), StrokeKind::Inside);
    let mut clicked = None;
    let mut x = rect.left();
    for ((value, _), galley) in options.iter().zip(galleys) {
        let part = Rect::from_min_size(pos2(x, rect.top()), vec2(galley.size().x + padding * 2.0, size.y));
        x = part.right();
        let response = ui.interact(part, ui.id().with(("segment", part.left() as i32, rect.top() as i32)), Sense::click());
        let on = *value == current;
        if on {
            ui.painter().rect(part.shrink(2.0), 4, t.selected, stroke(1.0, t.accent.gamma_multiply(0.7)), StrokeKind::Inside);
        }
        let color = if on || response.hovered() { t.text } else { t.dim };
        let pos = part.center() - galley.size() / 2.0;
        ui.painter().galley_with_override_text_color(pos, galley, color);
        focus_ring(ui, part.shrink(2.0), &response);
        if response.clicked() && !on {
            clicked = Some(*value);
        }
    }
    clicked
}

// ---------- settings controls ----------

pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let t = theme();
    let (rect, mut response) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let position = ui.ctx().animate_bool(response.id, *on);
    let track = t.inset.lerp_to_gamma(t.accent, position);
    ui.painter().rect(rect, 10, track, stroke(1.0, if *on { t.accent } else { t.line }), StrokeKind::Inside);
    let knob = pos2(egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, position), rect.center().y);
    ui.painter().circle_filled(knob, 6.5, if *on { t.on_accent } else { t.faint });
    focus_ring(ui, rect, &response);
    response
}

/// A slider with the value written next to it. The mouse wheel is left to the page.
pub fn slider(ui: &mut Ui, value: &mut i32, range: RangeInclusive<i32>, step: i32, show: impl Fn(i32) -> String) -> Response {
    let t = theme();
    let (min, max) = (*range.start(), *range.end());
    let width = ui.available_width();
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    let track = Rect::from_min_max(pos2(rect.left() + 8.0, rect.center().y - 2.0), pos2(rect.right() - 74.0, rect.center().y + 2.0));
    let before = *value;
    if let Some(pos) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked()) {
        let part = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        *value = min + ((part * (max - min) as f32 / step as f32).round() as i32) * step;
    }
    if response.has_focus() {
        let arrows = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as i32 - i.num_presses(egui::Key::ArrowLeft) as i32);
        *value += arrows * step;
    }
    *value = (*value).clamp(min, max);
    if *value != before {
        response.mark_changed();
    }
    let part = (*value - min) as f32 / (max - min) as f32;
    let knob = pos2(egui::lerp(track.x_range().min..=track.x_range().max, part), track.center().y);
    ui.painter().rect_filled(track, 2, t.line);
    ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(knob.x, track.max.y)), 2, t.accent);
    let active = response.hovered() || response.dragged() || response.has_focus();
    ui.painter().circle(knob, if active { 8.0 } else { 7.0 }, t.accent, stroke(2.0, t.background));
    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, show(*value), semibold(13.5), t.text);
    response
}

pub fn choice<T: Choice>(ui: &mut Ui, id: &str, value: &mut T, width: f32) {
    egui::ComboBox::from_id_salt(id).width(width).selected_text(value.label()).show_ui(ui, |ui| {
        for (option, label) in T::ALL {
            ui.selectable_value(value, *option, *label);
        }
    });
}

/// A hotkey drawn as key caps: `[Ctrl] + [Q]`.
pub fn key_caps(ui: &mut Ui, hotkey: &str) {
    let t = theme();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (i, key) in hotkey.split('+').enumerate() {
            if i > 0 {
                ui.label(egui::RichText::new("+").size(12.0).color(t.faint));
            }
            let galley = ui.painter().layout_no_wrap(key.trim().to_string(), semibold(12.5), t.text);
            let (rect, _) = ui.allocate_exact_size(vec2((galley.size().x + 14.0).max(24.0), 24.0), Sense::hover());
            ui.painter().rect_filled(rect, 5, t.line);
            ui.painter().rect(rect.with_max_y(rect.bottom() - 2.5), 5, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
            put(ui.painter(), rect.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, galley);
        }
    });
}
