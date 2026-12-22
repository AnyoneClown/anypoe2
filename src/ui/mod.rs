//! The panel: a list of waystones and tablets, the details of the selected one, and the settings.
//!
//! Drawing only reads the state and collects `Action`s; they are carried out afterwards, when the
//! state is no longer locked. Each part of the panel has its own file.

mod actions;
mod details;
mod footer;
mod format;
mod list;
mod orbs;
mod proxies;
mod settings_page;
mod stamps;
#[cfg(test)]
mod tests;
mod theme;
mod title_bar;
mod widgets;

pub use stamps::{draw as draw_stamps, Picture, StampPainter};

use crate::app::{Shared, State};
use crate::item::Group;
use crate::settings::ThemeName;
use actions::Action;
use eframe::egui::{self, vec2, Frame, Layout, Margin, Pos2, Rect, Sense, Ui, UiBuilder};
use footer::footer;
use settings_page::SettingsPage;
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::theme;
use title_bar::title_bar;
use widgets::{icon, note, stroke, Icon};

const NOTICE_TIME: Duration = Duration::from_secs(6);
/// Long enough to notice that the wrong button was pressed.
const UNDO_TIME: Duration = Duration::from_secs(12);
const TITLE_HEIGHT: f32 = 34.0;
/// Space on both sides of the panel.
const SIDE: i8 = 10;

pub struct App {
    shared: Arc<Shared>,
    settings: Option<SettingsPage>,
    details: details::Details,
    /// The theme and the scale applied last.
    look: Option<(ThemeName, i32)>,
    /// The item that was selected in the previous frame, and whether it had a result.
    shown: Option<(u64, bool)>,
    has_system_fonts: bool,
    /// Closing the program loses the list, so it takes a second click soon after the first.
    close_asked: Option<Instant>,
}

impl App {
    pub fn new(shared: Arc<Shared>, context: &egui::Context) -> Self {
        theme::install_fonts(context, Vec::new());
        // The size is a setting here, and Ctrl+Plus would change it without saving.
        context.options_mut(|o| o.zoom_with_keyboard = false);
        shared.attach(context);
        Self { shared, settings: None, details: Default::default(), look: None, shown: None, has_system_fonts: false, close_asked: None }
    }

    /// Opens the settings on the tab with this number. For the preview example.
    pub fn open_settings(&mut self, tab: usize) {
        let state = self.shared.lock();
        self.settings = Some(SettingsPage::new(&state, tab));
    }

    /// Shows the modifiers of the selected item. For the preview example.
    pub fn open_modifiers(&mut self) {
        self.details.tab = details::Tab::Modifiers;
    }

    fn follow_settings(&mut self, context: &egui::Context, state: &State) {
        let name = self.settings.as_ref().map_or(state.settings.theme, |page| page.draft.theme);
        let look = (name, state.settings.scale);
        if self.look != Some(look) {
            self.look = Some(look);
            theme::apply(context, name);
            context.set_zoom_factor(look.1 as f32 / 100.0);
        }
        if !self.has_system_fonts {
            let names = state.entries.iter().flat_map(|e| [e.item.name.as_str(), e.item.title()]);
            let mut texts = names.chain([state.settings.league.as_str()]);
            if texts.any(theme::needs_system_fonts) {
                self.has_system_fonts = true;
                theme::install_fonts(context, theme::system_fonts());
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _: &mut eframe::Frame) {
        self.frame(context);
    }

    /// The colour of whatever is not painted, for example for a moment while the panel is resized.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        theme().background.to_normalized_gamma_f32()
    }
}

impl App {
    fn frame(&mut self, context: &egui::Context) {
        let mut actions = Vec::new();
        let shared = self.shared.clone();
        {
            let mut state = shared.lock();
            self.follow_settings(context, &state);
            expire_notice(context, &mut state);
            self.draw(context, &state, &mut actions);
            schedule_repaint(context, &state, self.settings.is_some());
        }
        for action in actions {
            self.apply(context, action);
        }
    }

    fn draw(&mut self, context: &egui::Context, state: &State, actions: &mut Vec<Action>) {
        let t = theme();
        let chrome = Frame::new().fill(t.chrome);
        egui::TopBottomPanel::top("title").frame(chrome).exact_height(TITLE_HEIGHT).show_separator_line(false).show(context, |ui| {
            title_bar(ui, state, self.settings.is_some(), actions);
        });
        let problems = [state.hotkey_problem.as_deref(), state.network.problem(), state.trade_problem.as_deref()];
        let problems: Vec<&str> = problems.into_iter().flatten().collect();
        if !problems.is_empty() {
            let frame = Frame::new().fill(t.background.lerp_to_gamma(t.warn, 0.16)).inner_margin(Margin::symmetric(SIDE, 7));
            egui::TopBottomPanel::top("problems").frame(frame).show_separator_line(false).show(context, |ui| {
                for text in problems {
                    ui.horizontal_top(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
                        icon(ui.painter(), Icon::Warning, rect.center(), 6.0, t.warn);
                        ui.vertical(|ui| note(ui, text, t.text));
                    });
                }
            });
        }
        if let Some(page) = &mut self.settings {
            page.show(context, state, actions);
            return;
        }

        let frame = chrome.inner_margin(Margin { left: SIDE, right: SIDE, top: 8, bottom: 9 });
        egui::TopBottomPanel::bottom("footer").frame(frame).show_separator_line(false).show(context, |ui| footer(ui, state, actions));

        if let Some(entry) = state.selected() {
            let height = details::Details::height(entry, context.content_rect().height());
            let frame = Frame::new().fill(t.background).inner_margin(Margin { left: SIDE, right: SIDE, top: 8, bottom: 8 });
            egui::TopBottomPanel::bottom("details").frame(frame).exact_height(height).show_separator_line(false).show(context, |ui| {
                let edge = ui.max_rect().expand2(vec2(SIDE as f32, 8.0));
                ui.painter().hline(edge.x_range(), edge.top(), stroke(1.0, t.line));
                self.details.show(ui, entry, state, actions);
            });
        }
        // The row may move, or the details may cover it, when the item gets its first result.
        let shown = state.selected().map(|e| (e.id, e.result.is_some()));
        let scroll_to = state.selected.filter(|_| self.shown != shown);
        self.shown = shown;
        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(context, |ui| {
            let groups = state.groups();
            if groups.len() > 1 {
                list::group_filter(ui, state, actions);
            }
            let has_stones = groups.is_empty() || groups.contains_key(&Group::Waystones);
            if has_stones && !matches!(state.group(), Some(Group::Tablets(_))) {
                list::property_filter(ui, &state.settings, actions);
            } else {
                ui.add_space(if groups.len() > 1 { 8.0 } else { 10.0 });
            }
            if state.entries.is_empty() {
                list::empty(ui, state);
            } else {
                list::list(ui, state, scroll_to, actions);
            }
        });
    }
}

/// Notices leave on time even when nothing else redraws the panel.
fn expire_notice(context: &egui::Context, state: &mut State) {
    let Some(notice) = &state.notice else { return };
    let time = if notice.undo { UNDO_TIME } else { NOTICE_TIME };
    match time.checked_sub(notice.at.elapsed()) {
        Some(left) if !left.is_zero() => context.request_repaint_after(left + Duration::from_millis(20)),
        _ => state.dismiss_notice(),
    }
}

fn schedule_repaint(context: &egui::Context, state: &State, in_settings: bool) {
    let ahead = |until: Option<Instant>| until.is_some_and(|until| until > Instant::now());
    // The Proxies tab and the hint of the footer count down too.
    if in_settings || ahead(state.waiting_until) || state.network.routes.iter().any(|r| ahead(r.limited_until)) {
        context.request_repaint_after(Duration::from_secs(1));
    } else if !state.entries.is_empty() {
        context.request_repaint_after(Duration::from_secs(60)); // the ages of prices and listings
    }
}

/// Puts controls inside a card that is already painted, without moving what comes after it.
fn place<R>(ui: &mut Ui, min: Pos2, size: egui::Vec2, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(min, size)).layout(layout)))
}
