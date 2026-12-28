//! The texts for the search field of the stash that the player keeps: a click copies one, and a form changes it.
//!
//! Nobody remembers what such a text finds, so below its name it is told in words. The text itself is in the hint.
//!
//! The game keeps the keyboard while they are only copied. The form needs it, so it is like the settings: it stays until the
//! player saves or cancels.

use super::footer::{one_line, problem, said, Line};
use super::theme::{example_ink, needs_system_fonts, regular, semibold, theme};
use super::widgets::{button, elided, follow_keyboard, icon, icon_button, link, note, pieces, put, stroke, Icon, Tone, ROUND};
use super::{place, Action, SIDE};
use app::State;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, Frame, Key, Layout, Margin, Rect, RichText, ScrollArea, Sense, StrokeKind, TextEdit, Ui,
};
use settings::{terms, SavedRegex, LONGEST_REGEX};
use std::time::Instant;

const ROW_HEIGHT: f32 = 56.0;
const EDIT_WIDTH: f32 = 40.0;
/// Room for the word at the end of a row, so that nothing moves when it changes.
const COPIED_WIDTH: f32 = 66.0;
/// Most players make their regexes here.
const MAKER: &str = "https://poe2.re";

#[derive(Default)]
pub(super) struct RegexPage {
    form: Option<Form>,
    /// The text copied last, and when that was said. It is marked for as long as this message is there: later there may be
    /// something else on the clipboard.
    copied: Option<(String, Instant)>,
}

struct Form {
    /// Which one of the list is being changed. A new one has no place there yet.
    at: Option<usize>,
    draft: SavedRegex,
    /// What to do while there is no text yet.
    hint: &'static str,
    /// Where the first frame puts the cursor.
    begins_in: Option<Field>,
    /// Whether a field had the focus in the previous frame: egui takes it away on Escape before the page is drawn.
    had_focus: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Text,
    Name,
}

impl RegexPage {
    pub(super) fn edit(&mut self, state: &State, at: usize) {
        let draft = state.settings.regexes.get(at).cloned().unwrap_or_default();
        self.form = Some(Form { at: Some(at), draft, hint: "", begins_in: Some(Field::Text), had_focus: false });
    }

    /// Opens the form with this text, and only the name is left to write. Without a text there is room to paste one, and a
    /// hint what to do.
    pub(super) fn add(&mut self, pasted: Result<SavedRegex, &'static str>) {
        let (draft, hint, begins_in) = match pasted {
            Ok(regex) => (regex, "", Field::Name),
            Err(hint) => (SavedRegex::default(), hint, Field::Text),
        };
        self.form = Some(Form { at: None, draft, hint, begins_in: Some(begins_in), had_focus: false });
    }

    pub(super) fn mark_copied(&mut self, text: String, said: Instant) {
        self.copied = Some((text, said));
    }

    fn copied<'a>(&'a self, state: &State) -> Option<&'a str> {
        let (text, said) = self.copied.as_ref()?;
        state.notice.as_ref().is_some_and(|notice| notice.at == *said).then_some(text)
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
    pub(super) fn show(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 9));
        let bottom = egui::Panel::bottom("regex").frame(chrome).show_separator_line(false);
        let page = egui::CentralPanel::default().frame(Frame::new().fill(t.background));
        let title = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).font(semibold(20.0)).color(t.text));
        if let Some(form) = &mut self.form {
            let line = bottom.show(ui, |ui| form.footer(ui, state, actions)).inner;
            page.show(ui, |ui| {
                Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 12, bottom: 8 }).show(ui, |ui| {
                    title(ui, if form.at.is_some() { "Change the regex" } else { "New regex" });
                    form.fields(ui, actions);
                });
            });
            return line;
        }
        let line = bottom.show(ui, |ui| footer(ui, state, actions)).inner;
        page.show(ui, |ui| {
            if state.settings.regexes.is_empty() {
                empty(ui, actions);
                return;
            }
            ui.add_space(10.0);
            let copied = self.copied(state);
            ScrollArea::vertical().id_salt("regexes").auto_shrink([false; 2]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for (at, regex) in state.settings.regexes.iter().enumerate() {
                    // One out of sight has no pencil. With an id of its own every other one still keeps the keyboard.
                    ui.push_id(at, |ui| row(ui, at, regex, copied == Some(&regex.text), actions));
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
        let example = |text: &str| RichText::new(text).color(example_ink(t));
        label(ui, "Regex");
        let field = TextEdit::multiline(&mut self.draft.text)
            .desired_rows(5)
            .desired_width(f32::INFINITY)
            .hint_text(example("\"!mage p|imum p\" \"tier 1[56]\""))
            .margin(Margin::symmetric(8, 6))
            .return_key(None); // the field of the game has one line, so Enter saves
        let text = ScrollArea::vertical().id_salt("text").max_height(220.0).show(ui, |ui| ui.add(field)).inner;
        self.meaning(ui);
        label(ui, "Name, if you want one");
        let field = TextEdit::singleline(&mut self.draft.name)
            .desired_width(f32::INFINITY)
            .hint_text(example("Safe waystones"))
            .margin(Margin::symmetric(8, 6));
        let name = ui.add(field);
        match self.begins_in.take() {
            Some(Field::Text) => text.request_focus(),
            Some(Field::Name) => name.request_focus(),
            None => {}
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

    /// What the text finds, on a line that is always there.
    fn meaning(&self, ui: &mut Ui) {
        let t = theme();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
        let Some(regex) = self.kept() else { return };
        let words =
            in_words(&regex.text, t.dim, t.text).unwrap_or_else(|| vec![("Check the quotes, the brackets and the | signs".into(), t.dim)]);
        put(ui.painter(), rect.left_center() + vec2(2.0, 0.0), Align2::LEFT_CENTER, line(ui, &words, 12.5, rect.width() - 4.0));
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
                if !fits {
                    note(ui, "The game takes only the beginning of it", t.bad);
                } else if let Some(warning) = state.notice.as_ref().filter(|notice| notice.is_warning) {
                    Line::of(warning.text.clone(), t.warn).show(ui, state);
                } else if kept.is_none() {
                    note(ui, self.hint, t.text);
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
            line.show_with_link(ui, state, actions);
        } else if !state.settings.regexes.is_empty() {
            note(ui, "Click one to copy it", t.dim);
        }
    });
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        let is_first = state.settings.regexes.is_empty();
        if button(ui, Some(Icon::Paste), if is_first { "Paste a regex" } else { "Paste a new one" }, Tone::Accent, true).clicked() {
            actions.push(Action::PasteRegex);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // An empty page has this link where the regex is needed.
            if !is_first {
                open_maker(ui, "Make one on poe2.re", actions);
            }
        });
    });
    line
}

fn open_maker(ui: &mut Ui, text: &str, actions: &mut Vec<Action>) {
    if link(ui, text).on_hover_text("Opens it in the browser").clicked() {
        actions.push(Action::Open(MAKER.into()));
    }
}

/// What to do here, for somebody who has not saved anything yet.
fn empty(ui: &mut Ui, actions: &mut Vec<Action>) {
    let t = theme();
    let steps = [
        ("Copy a regex", "from poe2.re, a video or a friend"),
        ("Paste it here and name it", "it stays, also after a restart"),
        ("Click it when you need it", "then Ctrl+V in the search field of the stash"),
    ];
    Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 14, bottom: 0 }).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(RichText::new("Your searches for the stash, one click away").font(semibold(16.0)).color(t.text));
        ui.add_space(4.0);
        for (at, (what, more)) in steps.into_iter().enumerate() {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 76.0), Sense::hover());
            let p = ui.painter();
            p.rect(rect, ROUND, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
            let middle = pos2(rect.left() + 26.0, rect.center().y);
            p.circle_filled(middle, 12.0, t.selected);
            p.text(middle, Align2::CENTER_CENTER, at + 1, semibold(14.0), t.accent);
            let left = rect.left() + 51.0;
            p.text(pos2(left, rect.center().y - 1.0), Align2::LEFT_BOTTOM, what, semibold(14.5), t.text);
            p.text(pos2(left, rect.center().y + 2.0), Align2::LEFT_TOP, more, regular(13.0), t.dim);
            if at == 0 {
                let there = Rect::from_min_max(pos2(rect.right() - 110.0, rect.top()), pos2(rect.right() - 12.0, rect.bottom()));
                place(ui, there.min, there.size(), Layout::right_to_left(Align::Center), |ui| {
                    open_maker(ui, "Open poe2.re", actions);
                });
            }
        }
    });
}

/// What a text finds, in pieces of two colours: the first one is for the words between those of the text. `None` when that is not certain.
fn in_words(text: &str, ink: Color32, bright: Color32) -> Option<Vec<(String, Color32)>> {
    let mut words = Vec::new();
    for term in terms(text)? {
        let gap = if words.is_empty() { "" } else { "  ·  " };
        words.push((format!("{gap}{} ", if term.is_without { "without" } else { "with" }), ink));
        for (at, one) in term.any_of.into_iter().enumerate() {
            if at > 0 {
                words.push((" or ".into(), ink));
            }
            words.push((one.into(), bright));
        }
    }
    Some(words)
}

fn line(ui: &Ui, words: &[(String, Color32)], size: f32, width: f32) -> std::sync::Arc<egui::Galley> {
    let words: Vec<_> = words.iter().map(|(text, color)| (text.as_str(), *color)).collect();
    pieces(ui.painter(), regular(size), &words, width)
}

fn row(ui: &mut Ui, at: usize, regex: &SavedRegex, is_copied: bool, actions: &mut Vec<Action>) {
    let t = theme();
    let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    follow_keyboard(&response);
    if !ui.is_rect_visible(full) {
        return;
    }
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    let p = ui.painter();
    p.rect_filled(rect, ROUND, if response.hovered() || is_copied { t.hover } else { t.surface });
    if response.has_focus() {
        p.rect_stroke(rect, ROUND, stroke(1.0, t.accent.gamma_multiply(0.8)), StrokeKind::Inside);
    }
    let edit = rect.right() - EDIT_WIDTH;
    let (word, ink) = match (is_copied, response.hovered()) {
        (true, _) => ("Copied", t.good),
        (_, true) => ("Copy", t.accent),
        _ => ("Copy", t.dim),
    };
    let word = p.text(pos2(edit - 8.0, rect.center().y), Align2::RIGHT_CENTER, word, regular(13.0), ink);
    if is_copied {
        icon(p, Icon::Check, pos2(word.left() - 10.0, word.center().y), 5.0, ink);
    }
    let left = rect.left() + 13.0;
    let width = edit - 8.0 - COPIED_WIDTH - 8.0 - left;
    let raw = |ink| vec![(regex.text.clone(), ink)];
    if regex.name.is_empty() {
        let words = in_words(&regex.text, t.dim, t.text).unwrap_or_else(|| raw(t.text));
        put(p, pos2(left, rect.center().y), Align2::LEFT_CENTER, line(ui, &words, 14.0, width));
    } else {
        put(p, pos2(left, rect.top() + 9.0), Align2::LEFT_TOP, elided(p, &regex.name, semibold(14.5), t.text, width));
        let words = in_words(&regex.text, t.faint, t.dim).unwrap_or_else(|| raw(t.dim));
        put(p, pos2(left, rect.bottom() - 9.0), Align2::LEFT_BOTTOM, line(ui, &words, 13.0, width));
    }
    if response.on_hover_text(&regex.text).clicked() {
        actions.push(Action::CopyRegex(regex.text.clone()));
    }
    let size = vec2(EDIT_WIDTH, ROW_HEIGHT);
    let is_edited = place(ui, pos2(edit, rect.top()), size, Layout::left_to_right(Align::Center), |ui| {
        ui.add_space((EDIT_WIDTH - 28.0) / 2.0);
        icon_button(ui, Icon::Edit, vec2(28.0, 28.0), "Change or delete it").clicked()
    });
    if is_edited {
        actions.push(Action::EditRegex(at));
    }
}
