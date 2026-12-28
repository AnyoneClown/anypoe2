//! What the popup of a rare item is made of: fields for numbers, flat buttons and small switches, as they are in the price
//! check of Exiled Exchange 2.

use super::{follow_keyboard, icon, stroke, Icon};
use crate::theme::{regular, theme};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Direction, Event, Frame, Id, Key, Layout, Margin, Modifiers, Rect, Response,
    Sense, StrokeKind, TextEdit, Ui, UiBuilder, Vec2,
};
use item::gear::digits;

/// How high a button, a chip and a field are.
pub(crate) const FLAT: f32 = 22.0;
/// The corners of all of them.
const CORNER: u8 = 4;

/// A field for a number in hundredths, which may be empty.
pub(crate) struct NumberField<'a> {
    pub id: Id,
    pub rect: Rect,
    pub value: &'a mut Option<i32>,
    /// What an empty one is filled with when somebody clicks into it.
    pub usual: Option<i32>,
    /// How far one notch of the wheel goes.
    pub step: i32,
    pub hint: &'static str,
    /// Where it has no neighbour.
    pub corners: CornerRadius,
    /// `None`: it is a part of something that is filled already.
    pub fill: Option<Color32>,
}

/// What has happened to a field in this frame.
#[derive(Clone, Copy, Default)]
pub(crate) struct Typed {
    pub has_focus: bool,
    /// Somebody wants to change it, so whatever it belongs to counts from now on.
    pub is_touched: bool,
    pub is_left: bool,
    pub is_entered: bool,
}

fn is_of_number(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '.' | ',' | '-')
}

/// A number as people type it: `12`, `4.93`, `-5` and `4,93`.
fn typed(text: &str) -> Option<i32> {
    let number: f64 = text.trim().replace(',', ".").parse().ok()?;
    (number.abs() < 1e6).then(|| (number * 100.0).round() as i32)
}

impl NumberField<'_> {
    pub(crate) fn show(self, ui: &mut Ui) -> Typed {
        let t = theme();
        let Self { id, rect, value, usual, step, hint, corners, fill } = self;
        let written = |value: Option<i32>| value.map(digits).unwrap_or_default();
        let had_focus = ui.memory(|memory| memory.has_focus(id));
        // While somebody types, the text is theirs: "4." is on its way to "4.5".
        let kept: Option<String> = ui.data(|data| data.get_temp(id)).filter(|_| had_focus);
        let mut text = kept.unwrap_or_else(|| written(*value));
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, corners, fill);
        }
        let before = text.clone();
        if had_focus {
            ui.input_mut(|input| {
                input.events.retain_mut(|event| match event {
                    Event::Text(text) | Event::Paste(text) => {
                        text.retain(is_of_number);
                        !text.is_empty()
                    }
                    _ => true,
                })
            });
        }
        let edit = TextEdit::singleline(&mut text)
            .id(id)
            .font(regular(14.0))
            .text_color(t.text)
            .hint_text(eframe::egui::RichText::new(hint).font(regular(13.0)).color(t.faint))
            .align(Align2::CENTER_CENTER)
            .margin(Margin::symmetric(2, 0))
            .clip_text(true)
            .frame(Frame::NONE);
        // Not `put`, which would have what comes next begin right below the field.
        let place = UiBuilder::new().max_rect(rect).layout(Layout::centered_and_justified(Direction::TopDown));
        let response = ui.new_child(place).add(edit);
        follow_keyboard(&response);
        // The response says no while the game is in front, and then nobody would ask for the keyboard.
        let has_focus = |ui: &Ui| ui.memory(|memory| memory.has_focus(id));
        let mut result = Typed { has_focus: has_focus(ui), is_left: response.lost_focus(), ..Typed::default() };
        let select_all = |ui: &Ui, text: &str| {
            let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()))));
            state.store(ui.ctx(), id);
        };
        if text != before {
            text.retain(is_of_number);
            *value = typed(&text);
            result.is_touched = true;
        }
        if response.gained_focus() && !had_focus {
            // An empty one gets what is usual on its side.
            if value.is_none() {
                *value = usual;
            }
            text = written(*value);
            select_all(ui, &text);
            result.is_touched = true;
        }
        if response.secondary_clicked() {
            *value = None;
            text.clear();
            response.request_focus();
            result.has_focus = true;
            result.is_touched = true;
        }
        if result.has_focus {
            let steps = steps(ui, response.hovered());
            if steps != 0 {
                *value = Some(value.unwrap_or(0) + steps * step);
                text = written(*value);
                select_all(ui, &text);
                result.is_touched = true;
            }
        }
        result.is_entered = result.is_left && ui.input(|input| input.key_pressed(Key::Enter));
        ui.data_mut(|data| data.insert_temp(id, text));
        let border = if result.has_focus { t.accent } else { t.line };
        if fill.is_some() || result.has_focus {
            ui.painter().rect_stroke(rect, corners, stroke(1.0, border), StrokeKind::Inside);
        }
        result
    }
}

/// How many steps up the wheel and the arrows have gone. Nothing else gets them then.
fn steps(ui: &Ui, is_hovered: bool) -> i32 {
    ui.input_mut(|input| {
        let arrows = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as i32
            - input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as i32;
        if !is_hovered {
            return arrows;
        }
        let notch = |event: &Event| match event {
            Event::MouseWheel { delta, .. } if delta.y != 0.0 => Some(delta.y.signum() as i32),
            _ => None,
        };
        let notches: i32 = input.events.iter().filter_map(notch).sum();
        input.smooth_scroll_delta = Vec2::ZERO;
        arrows + notches
    })
}

/// A button without a frame: filled, with a word and maybe an icon behind it.
pub(crate) fn flat(ui: &mut Ui, rect: Rect, text: &str, kind: Option<Icon>, is_enabled: bool) -> Response {
    let t = theme();
    let sense = if is_enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, ui.scope_id().with(("flat", text, rect.left() as i32)), sense);
    let is_over = is_enabled && response.hovered();
    let fade = |color: Color32| if is_enabled { color } else { color.gamma_multiply(0.45) };
    ui.painter().rect_filled(rect, CORNER, fade(if is_over { t.line } else { t.hover }));
    let ink = fade(if is_over { t.text } else { t.dim });
    let galley = ui.painter().layout_no_wrap(text.into(), regular(14.0), ink);
    let room = if kind.is_some() { 16.0 } else { 0.0 };
    let left = rect.center().x - (galley.size().x + room) / 2.0;
    let end = left + galley.size().x;
    ui.painter().galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, ink);
    if let Some(kind) = kind {
        icon(ui.painter(), kind, pos2(end + 11.0, rect.center().y), 4.5, ink);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, CORNER, stroke(1.0, t.accent), StrokeKind::Inside);
    }
    if is_enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// How wide such a button has to be.
pub(crate) fn flat_width(ui: &Ui, text: &str, has_icon: bool) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.into(), regular(14.0), Color32::PLACEHOLDER);
    galley.size().x + if has_icon { 34.0 } else { 18.0 }
}

/// A word with a small switch before it. `left`: where it begins, or with `is_right` where it ends.
pub(crate) fn small_switch(ui: &mut Ui, at: eframe::egui::Pos2, is_right: bool, text: &str, on: &mut bool, hint: &str) -> Rect {
    let t = theme();
    let galley = ui.painter().layout_no_wrap(text.into(), regular(14.0), Color32::PLACEHOLDER);
    const TRACK: Vec2 = vec2(18.0, 11.0);
    let size = vec2(TRACK.x + 5.0 + galley.size().x, FLAT);
    let rect = if is_right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }.anchor_size(at, size);
    let response = ui.interact(rect, ui.scope_id().with(("switch", text)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *on = !*on;
    }
    let ink = if *on || response.hovered() { t.text } else { t.dim };
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - TRACK.y / 2.0), TRACK);
    let color = if *on { t.accent } else { t.faint };
    ui.painter().rect(track, 6, if *on { color } else { Color32::TRANSPARENT }, stroke(1.3, color), StrokeKind::Inside);
    let x = if *on { track.right() - 5.5 } else { track.left() + 5.5 };
    ui.painter().circle_filled(pos2(x, track.center().y), 2.7, if *on { t.on_accent } else { color });
    let place = pos2(track.right() + 5.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley_with_override_text_color(place, galley, ink);
    response.on_hover_text(hint);
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_they_are_typed() {
        for (text, number) in [("12", Some(1_200)), ("4.93", Some(493)), ("4,5", Some(450)), ("-5", Some(-500)), (" 7 ", Some(700))] {
            assert_eq!(typed(text), number, "{text}");
        }
        for text in ["", "-", ".", "1.2.3", "99999999999"] {
            assert_eq!(typed(text), None, "{text}");
        }
        assert_eq!(typed("4."), Some(400), "the rest is on its way");
    }
}
