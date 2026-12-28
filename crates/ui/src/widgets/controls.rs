//! What can be clicked, dragged and chosen, and the key caps of the hotkeys.

use super::icons::{icon, Icon};
use super::{put, stroke, ROUND};
use crate::theme::{regular, semibold, theme};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, EventFilter, FocusDirection, Id, Rect, Response, Sense, StrokeKind, Ui, Vec2,
};
use settings::Choice;
use std::ops::RangeInclusive;

// ---------- buttons ----------

/// Scrolls to what the keyboard has just come to, or Space would change something that nobody sees. A click never does that,
/// and whoever turns the wheel afterwards is not pulled back.
pub(crate) fn follow_keyboard(response: &Response) {
    let (context, id) = (&response.ctx, response.id);
    if !context.memory(|memory| memory.has_focus(id) && memory.focused_via() != Some(FocusDirection::None)) {
        return;
    }
    // `gained_focus` does not tell about the arrows.
    let pass = context.cumulative_pass_nr();
    let last = context.data_mut(|data| data.get_temp_mut_or_default::<Option<(Id, u64)>>(Id::unique("keyboard")).replace((id, pass)));
    if last.is_none_or(|(last, at)| last != id || at + 1 < pass) {
        response.scroll_to_me_animation(None, ScrollAnimation::none());
    }
}

pub(crate) fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    follow_keyboard(response);
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(1.0), ROUND, stroke(1.5, theme().accent), StrokeKind::Outside);
    }
}

/// A square button with an icon and no frame, for the title bar and the headers.
pub(crate) fn icon_button(ui: &mut Ui, kind: Icon, size: Vec2, hint: &str) -> Response {
    let t = theme();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    if hovered {
        let fill = if kind == Icon::Close && size.y > 30.0 { Color32::from_rgb(0xb5, 0x33, 0x2c) } else { t.hover };
        ui.painter().rect_filled(rect, if size.y > 30.0 { CornerRadius::ZERO } else { ROUND }, fill);
    }
    icon(ui.painter(), kind, rect.center(), 5.5, if hovered { t.text } else { t.dim });
    focus_ring(ui, rect, &response);
    response.on_hover_text(hint)
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tone {
    Plain,
    Accent,
    Danger,
}

pub(crate) fn button(ui: &mut Ui, kind: Option<Icon>, text: &str, tone: Tone, enabled: bool) -> Response {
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
pub(crate) fn link(ui: &mut Ui, text: &str) -> Response {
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
pub(crate) fn segmented<T: Copy + PartialEq>(ui: &mut Ui, options: &[(T, &str)], current: T, width: Option<f32>) -> Option<T> {
    segmented_with(ui, options, current, width, "")
}

/// `widest`: what may stand on the first one at another time. There is always room for it, so that the next one stays where
/// it is.
pub(crate) fn segmented_with<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str)],
    current: T,
    width: Option<f32>,
    widest: &str,
) -> Option<T> {
    let t = theme();
    let layout = |label: &str| ui.painter().layout_no_wrap(label.to_string(), regular(13.0), Color32::PLACEHOLDER);
    let galleys: Vec<_> = options.iter().map(|(_, label)| layout(label)).collect();
    let mut widths: Vec<f32> = galleys.iter().map(|g| g.size().x).collect();
    widths[0] = widths[0].max(layout(widest).size().x);
    let text_width: f32 = widths.iter().sum();
    let count = options.len() as f32;
    // The space left over is shared equally, so long labels get more room than short ones.
    let padding = width.map_or(9.0, |w| ((w - text_width) / count / 2.0).max(4.0));
    let size = vec2(text_width + padding * 2.0 * count, 28.0);
    let (rect, place) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(rect, ROUND, t.inset, stroke(1.0, t.line), StrokeKind::Inside);
    let mut clicked = None;
    let mut x = rect.left();
    for (at, ((value, _), galley)) in options.iter().zip(galleys).enumerate() {
        let part = Rect::from_min_size(pos2(x, rect.top()), vec2(widths[at] + padding * 2.0, size.y));
        x = part.right();
        // It is the same one wherever the page has been scrolled to, or it would lose the keyboard on the way.
        let response = ui.interact(part, place.id.with(at), Sense::click());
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

pub(crate) fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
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
pub(crate) fn slider(ui: &mut Ui, value: &mut i32, range: RangeInclusive<i32>, step: i32, show: impl Fn(i32) -> String) -> Response {
    let t = theme();
    let (min, max) = (*range.start(), *range.end());
    let width = ui.available_width();
    let (rect, place) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let track = Rect::from_min_max(pos2(rect.left() + 8.0, rect.center().y - 2.0), pos2(rect.right() - 74.0, rect.center().y + 2.0));
    // A click on the number is not a click on the end of the track.
    let mut response = ui.interact(rect.with_max_x(track.right() + 10.0), place.id.with("track"), Sense::click_and_drag());
    let before = *value;
    if let Some(pos) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked()) {
        let part = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        *value = min + ((part * (max - min) as f32 / step as f32).round() as i32) * step;
    }
    follow_keyboard(&response);
    if response.has_focus() {
        // Otherwise every arrow would also move the focus to whatever stands on that side.
        let filter = EventFilter { horizontal_arrows: true, ..EventFilter::default() };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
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

pub(crate) fn choice<T: Choice>(ui: &mut Ui, id: &str, value: &mut T, width: f32) {
    let list = egui::ComboBox::from_id_salt(id).width(width).selected_text(value.label()).show_ui(ui, |ui| {
        for (option, label) in T::ALL {
            ui.selectable_value(value, *option, *label);
        }
    });
    follow_keyboard(&list.response);
}

/// A hotkey drawn as key caps: `[Ctrl] + [Q]`.
pub(crate) fn key_caps(ui: &mut Ui, hotkey: &str) {
    let t = theme();
    let keys: Vec<_> = hotkey.split('+').map(|key| ui.painter().layout_no_wrap(key.trim().to_string(), semibold(12.5), t.text)).collect();
    let width = |key: &egui::Galley| (key.size().x + 14.0).max(24.0);
    // Between two keys there is a plus with some space on both sides.
    const GAP: f32 = 17.0;
    let whole = keys.iter().map(|key| width(key)).sum::<f32>() + GAP * (keys.len() - 1) as f32;
    // All of them are one thing, so they stand where the layout wants it, also at the right.
    let (area, _) = ui.allocate_exact_size(vec2(whole, 24.0), Sense::hover());
    let mut x = area.left();
    for (i, key) in keys.into_iter().enumerate() {
        if i > 0 {
            ui.painter().text(pos2(x + GAP / 2.0, area.center().y), Align2::CENTER_CENTER, "+", regular(12.0), t.faint);
            x += GAP;
        }
        let rect = Rect::from_min_size(pos2(x, area.top()), vec2(width(&key), area.height()));
        x = rect.right();
        ui.painter().rect_filled(rect, 5, t.line);
        ui.painter().rect(rect.with_max_y(rect.bottom() - 2.5), 5, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
        put(ui.painter(), rect.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, key);
    }
}
