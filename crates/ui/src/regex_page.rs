//! The texts for the search field of the stash that the player keeps: a click copies one, and a form changes it.
//!
//! The game keeps the keyboard while they are only copied. The form needs it, so it is like the settings: it stays until the
//! player saves or cancels.

use super::footer::{one_line, problem, said};
use super::theme::{needs_system_fonts, regular, semibold, theme};
use super::widgets::{button, elided, icon, icon_button, note, put, stroke, Icon, Tone, ROUND};
use super::{place, Action, SIDE};
use app::State;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Frame, Key, Layout, Margin, Rect, RichText, ScrollArea, Sense, StrokeKind, TextEdit, Ui,
};
use settings::{SavedRegex, LONGEST_REGEX};

const ROW_HEIGHT: f32 = 50.0;
const EDIT_WIDTH: f32 = 34.0;

#[derive(Default)]
pub(super) struct RegexPage {
    form: Option<Form>,
}

struct Form {
    /// Which one of the list is being changed. A new one has no place there yet.
    at: Option<usize>,
    draft: SavedRegex,
    /// The first frame puts the cursor into the field.
    is_new: bool,
    /// Whether a field had the focus in the previous frame: egui takes it away on Escape before the page is drawn.
    had_focus: bool,
}

impl RegexPage {
    pub(super) fn edit(&mut self, state: &State, at: Option<usize>) {
        let draft = at.and_then(|at| state.settings.regexes.get(at)).cloned().unwrap_or_default();
        self.form = Some(Form { at, draft, is_new: true, had_focus: false });
    }

    pub(super) fn close_form(&mut self) {
        self.form = None;
    }

    pub(super) fn has_form(&self) -> bool {
        self.form.is_some()
    }

    /// Whether something here is written in letters our own font does not have.
    pub(super) fn needs_system_fonts(&self, state: &State) -> bool {
        let all = state.settings.regexes.iter().chain(self.form.as_ref().map(|form| &form.draft));
        all.into_iter().any(|regex| needs_system_fonts(&regex.name) || needs_system_fonts(&regex.text))
    }

    /// Returns the place of the line with the messages.
    pub(super) fn show(&mut self, context: &egui::Context, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 9));
        let bottom = egui::TopBottomPanel::bottom("regex").frame(chrome).show_separator_line(false);
        let page = egui::CentralPanel::default().frame(Frame::new().fill(t.background));
        let title = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).font(semibold(20.0)).color(t.text));
        if let Some(form) = &mut self.form {
            let line = bottom.show(context, |ui| form.footer(ui, state, actions)).inner;
            page.show(context, |ui| {
                Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 12, bottom: 8 }).show(ui, |ui| {
                    title(ui, if form.at.is_some() { "Change the regex" } else { "New regex" });
                    form.fields(ui, actions);
                });
            });
            return line;
        }
        if context.input(|i| i.key_pressed(Key::Escape)) {
            actions.push(Action::CloseRegexes);
        }
        let line = bottom.show(context, |ui| footer(ui, state, actions)).inner;
        page.show(context, |ui| {
            Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 12, bottom: 8 }).show(ui, |ui| title(ui, "Stash regex"));
            if state.settings.regexes.is_empty() {
                empty(ui);
                return;
            }
            ScrollArea::vertical().id_salt("regexes").auto_shrink([false; 2]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for (at, regex) in state.settings.regexes.iter().enumerate() {
                    row(ui, at, regex, actions);
                }
                ui.add_space(4.0);
            });
        });
        line
    }
}

impl Form {
    fn fields(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = theme();
        let label = |ui: &mut Ui, text: &str| {
            ui.add_space(8.0);
            ui.label(RichText::new(text).size(14.0).color(t.text));
        };
        let example = |text: &str| RichText::new(text).color(t.faint.gamma_multiply(0.7));
        label(ui, "Regex");
        let field = TextEdit::multiline(&mut self.draft.text)
            .desired_rows(5)
            .desired_width(f32::INFINITY)
            .hint_text(example("\"!mage p|imum p\" \"tier 1[56]\""))
            .margin(Margin::symmetric(8, 6))
            .return_key(None); // the field of the game has one line, so Enter saves
        let text = ScrollArea::vertical().id_salt("text").max_height(220.0).show(ui, |ui| ui.add(field)).inner;
        label(ui, "Name, if you want one");
        let field = TextEdit::singleline(&mut self.draft.name)
            .desired_width(f32::INFINITY)
            .hint_text(example("Safe waystones"))
            .margin(Margin::symmetric(8, 6));
        let name = ui.add(field);
        if std::mem::take(&mut self.is_new) {
            text.request_focus();
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if enter && (text.has_focus() || name.lost_focus()) {
            self.save(actions);
        }
        // Escape first leaves the field, and only then the form.
        if escape && !self.had_focus {
            actions.push(Action::CloseRegexForm);
        }
        self.had_focus = text.has_focus() || name.has_focus();
    }

    fn kept(&self) -> Option<SavedRegex> {
        SavedRegex::new(&self.draft.name, &self.draft.text)
    }

    fn save(&self, actions: &mut Vec<Action>) {
        actions.extend(self.kept().map(|regex| Action::KeepRegex(self.at, regex)));
    }

    fn footer(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let kept = self.kept();
        let length = kept.as_ref().map_or(0, |regex| regex.text.chars().count());
        let fits = length <= LONGEST_REGEX;
        let line = one_line(ui, Layout::right_to_left(Align::Center), |ui| {
            note(ui, format!("{length} of {LONGEST_REGEX}"), if fits { t.dim } else { t.bad });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some(line) = said(state) {
                    line.show(ui, state);
                } else if !fits {
                    note(ui, "The game takes only the beginning of it", t.bad);
                }
            });
        });
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if button(ui, Some(Icon::Check), "Save", Tone::Accent, kept.is_some()).clicked() {
                self.save(actions);
            }
            if button(ui, None, "Cancel", Tone::Plain, true).clicked() {
                actions.push(Action::CloseRegexForm);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(at) = self.at {
                    if button(ui, Some(Icon::Trash), "Delete", Tone::Danger, true).clicked() {
                        actions.push(Action::ForgetRegex(at));
                    }
                }
            });
        });
        line
    }
}

fn footer(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
    let t = theme();
    let line = one_line(ui, Layout::left_to_right(Align::Center), |ui| {
        if let Some(line) = said(state).or_else(|| problem(state)) {
            line.show(ui, state);
        } else if !state.settings.regexes.is_empty() {
            note(ui, "Click one to copy it", t.dim);
        }
    });
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        if button(ui, Some(Icon::Plus), "New", Tone::Accent, true).clicked() {
            actions.push(Action::EditRegex(None));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, None, "Back to the list", Tone::Plain, true).clicked() {
                actions.push(Action::CloseRegexes);
            }
        });
    });
    line
}

fn empty(ui: &mut Ui) {
    let t = theme();
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.5 - 60.0).max(12.0));
        ui.label(RichText::new("Nothing saved yet").font(semibold(17.0)).color(t.text));
        ui.add_space(2.0);
        ui.set_max_width(340.0);
        note(ui, "Press New and paste a text for the search field of the stash. From then on one click here copies it.", t.dim);
    });
}

fn row(ui: &mut Ui, at: usize, regex: &SavedRegex, actions: &mut Vec<Action>) {
    let t = theme();
    let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(full) {
        return;
    }
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    let p = ui.painter();
    p.rect_filled(rect, ROUND, if response.hovered() { t.hover } else { t.surface });
    if response.has_focus() {
        p.rect_stroke(rect, ROUND, stroke(1.0, t.accent.gamma_multiply(0.8)), StrokeKind::Inside);
    }
    let edit = rect.right() - EDIT_WIDTH - 4.0;
    icon(p, Icon::Copy, pos2(rect.left() + 18.0, rect.center().y), 5.5, if response.hovered() { t.accent } else { t.dim });
    let left = rect.left() + 38.0;
    let title = elided(p, regex.title(), semibold(14.5), t.text, edit - left - 6.0);
    if regex.name.is_empty() {
        put(p, pos2(left, rect.center().y), Align2::LEFT_CENTER, title);
    } else {
        put(p, pos2(left, rect.top() + 7.0), Align2::LEFT_TOP, title);
        let text = elided(p, &regex.text, regular(12.5), t.dim, edit - left - 6.0);
        put(p, pos2(left, rect.bottom() - 8.0), Align2::LEFT_BOTTOM, text);
    }
    if response.on_hover_text(&regex.text).clicked() {
        actions.push(Action::CopyRegex(regex.text.clone()));
    }
    let size = vec2(EDIT_WIDTH, ROW_HEIGHT);
    let is_edited = place(ui, pos2(edit, rect.top()), size, Layout::left_to_right(Align::Center), |ui| {
        icon_button(ui, Icon::Edit, vec2(28.0, 28.0), "Change or delete it").clicked()
    });
    if is_edited {
        actions.push(Action::EditRegex(Some(at)));
    }
}
