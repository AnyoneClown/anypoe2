//! What the tabs are made of: the titles of the sections, and fields and switches with their hints.

use crate::theme::{example_ink, semibold, theme};
use crate::widgets::{follow_keyboard, note, stroke, toggle};
use eframe::egui::{self, vec2, Align, Layout, Margin, Response, RichText, Sense, Ui};

pub(crate) fn section(ui: &mut Ui, title: &str) {
    let t = theme();
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(semibold(13.5)).color(t.accent));
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().hline(rect.x_range(), rect.center().y, stroke(1.0, t.line));
    });
}

pub(super) fn field(ui: &mut Ui, label: &str, hint: &str) {
    let t = theme();
    ui.add_space(10.0);
    ui.label(RichText::new(label).size(14.0).color(t.text));
    if !hint.is_empty() {
        ui.add_space(-3.0);
        note(ui, hint, t.faint);
    }
}

/// A title with an on/off switch at the end of the line. A click on the title works too.
pub(crate) fn switch(ui: &mut Ui, label: &str, hint: &str, on: &mut bool) {
    let t = theme();
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let text = ui.allocate_ui_with_layout(vec2(ui.available_width() - 48.0, 20.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(label).size(14.0).color(t.text));
            if !hint.is_empty() {
                ui.add_space(-3.0);
                note(ui, hint, t.faint);
            }
        });
        // Only the switch itself is a stop of the keyboard.
        if text.response.interact(Sense::CLICK).clicked() {
            *on = !*on;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| toggle(ui, on));
    });
}

pub(super) fn text_field(ui: &mut Ui, text: &mut String, example: &str) -> Response {
    let field = egui::TextEdit::singleline(text)
        .desired_width(260.0)
        .hint_text(RichText::new(example).color(example_ink(theme())))
        .margin(Margin::symmetric(8, 6));
    let response = ui.add(field);
    follow_keyboard(&response);
    response
}

pub(super) fn percent(value: i32) -> String {
    format!("{value}%")
}
