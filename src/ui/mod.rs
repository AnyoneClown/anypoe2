//! The panel: a list of waystones, the details of the selected one, and the settings.
//!
//! Drawing only reads the state and collects `Action`s; they are carried out afterwards, when the
//! state is no longer locked.

mod details;
mod format;
mod list;
mod orbs;
mod proxies;
mod settings_page;
mod stamps;
#[cfg(test)]
mod tests;
mod theme;
mod widgets;

pub use orbs::{pictures_version, set_pictures};
pub use stamps::{draw as draw_stamps, Picture};

use crate::app::{plural, Shared, State};
use crate::connection::Health;
use crate::parser::Values;
use crate::settings::{Choice, Settings, Side, Sort, ThemeName};
use crate::win;
use eframe::egui::{self, pos2, vec2, Align, Align2, Frame, Layout, Margin, Pos2, Rect, Sense, Ui, UiBuilder};
use settings_page::SettingsPage;
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::{regular, semibold, theme};
use widgets::{button, icon, icon_button, link, note, put, segmented, stroke, Icon, Tone};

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
    /// The stone that was selected in the previous frame, and whether it had a result.
    shown: Option<(u64, bool)>,
    has_system_fonts: bool,
    /// Closing the program loses the list, so it takes a second click soon after the first.
    close_asked: Option<Instant>,
}

enum Action {
    /// `None` closes the details.
    Select(Option<u64>),
    Remove(u64),
    /// Price the stone again, with search minimums chosen by hand or with the usual ones.
    Search(u64, Option<Values>),
    Reprice,
    Clear,
    Undo,
    Paste,
    ToggleProperty(&'static str),
    ToggleWarning(String),
    Sort(Sort),
    AddProxies(Vec<String>),
    RemoveProxy(String),
    UseOwnConnection(bool),
    CheckProxies,
    Open(String),
    CopyNote(String),
    OpenSettings,
    /// Shows the panel as it would look with these settings.
    Preview(Box<Settings>),
    CloseSettings {
        save: bool,
    },
    Minimize,
    CloseProgram,
    BeginDrag,
    Drag,
    EndDrag,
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

    /// Shows the modifiers of the selected stone. For the preview example.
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
            let mut texts = state.entries.iter().map(|e| e.stone.name.as_str()).chain([state.settings.league.as_str()]);
            if texts.any(theme::needs_system_fonts) {
                self.has_system_fonts = true;
                theme::install_fonts(context, theme::system_fonts());
            }
        }
    }

    fn apply(&mut self, context: &egui::Context, action: Action) {
        // Window calls and slow ones first: none of them may run while the state is locked.
        match action {
            Action::Minimize => return win::minimize_panel(),
            Action::CloseProgram => {
                let mut state = self.shared.lock();
                let sure = self.close_asked.is_some_and(|at| at.elapsed() < NOTICE_TIME);
                if state.entries.is_empty() || sure {
                    return context.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                self.close_asked = Some(Instant::now());
                let what = plural(state.entries.len(), "waystone");
                state.notify(format!("Click again to close the program and lose {what}"));
            }
            Action::BeginDrag => return win::begin_drag(),
            Action::Drag => {
                win::drag();
                return context.request_repaint();
            }
            Action::EndDrag => {
                let Some(position) = win::end_drag() else { return };
                let was_free = self.shared.lock().settings.side == Side::Free;
                self.change_settings(|s| (s.side, s.free_position) = (Side::Free, Some(position)));
                if !was_free {
                    self.shared.lock().notify("The panel will stay here. Its place can be changed in the settings.");
                }
            }
            Action::Open(url) => {
                if !win::open_url(&url) {
                    self.shared.lock().notify("Could not open the browser");
                }
            }
            Action::CopyNote(text) => {
                let done = win::write_clipboard(&text);
                self.shared.lock().notify(if done { format!("Copied {text}") } else { "The clipboard is busy, try again".into() });
            }
            Action::Paste => {
                let text = win::read_clipboard(Duration::from_millis(100));
                let mut state = self.shared.lock();
                match text {
                    None => state.notify("The clipboard is busy, try again"),
                    Some(text) if !state.add(&text) => state.notify("There is no waystone on the clipboard"),
                    Some(_) => {}
                }
            }
            Action::OpenSettings => {
                self.open_settings(0);
                win::set_editing(true);
            }
            Action::Preview(settings) => win::apply_settings(&settings),
            Action::CloseSettings { save } => {
                match self.settings.take().filter(|_| save) {
                    Some(page) => self.change_settings(|s| *s = page.merged(s)),
                    None => {
                        let settings = self.shared.lock().settings.clone();
                        win::apply_settings(&settings);
                    }
                }
                win::set_editing(false);
            }
            Action::ToggleProperty(key) => self.change_settings(|s| s.toggle(key)),
            Action::ToggleWarning(template) => self.change_settings(|s| {
                if !s.warn_mods.remove(&template) {
                    s.warn_mods.insert(template);
                }
            }),
            Action::Sort(sort) => self.change_settings(|s| s.sort = sort),
            Action::AddProxies(new) => self.change_settings(|s| {
                let known = std::mem::take(&mut s.proxies);
                s.proxies = known.iter().cloned().chain(new.into_iter().filter(|p| !known.contains(p))).collect();
            }),
            Action::RemoveProxy(proxy) => self.change_settings(|s| {
                s.proxies.retain(|p| *p != proxy);
                s.own_connection |= s.proxies.is_empty();
            }),
            Action::UseOwnConnection(on) => self.change_settings(|s| s.own_connection = on),
            Action::CheckProxies => self.shared.lock().check_proxies(),
            Action::Select(id) => self.shared.lock().selected = id,
            Action::Remove(id) => self.shared.lock().remove(id),
            Action::Search(id, custom) => self.shared.lock().search_again(id, custom),
            Action::Reprice => self.shared.lock().reprice(),
            Action::Clear => self.shared.lock().clear(),
            Action::Undo => self.shared.lock().undo(),
        }
        self.shared.changed();
    }

    /// Applies the settings everywhere and saves them. The pricing thread changes them too, when it
    /// detects the league, so they are read and replaced under one lock.
    fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let settings = {
            let mut state = self.shared.lock();
            let mut settings = state.settings.clone();
            change(&mut settings);
            state.apply_settings(settings.clone());
            settings
        };
        // The settings page may be showing another opacity right now.
        let opacity = self.settings.as_ref().map_or(settings.opacity, |page| page.draft.opacity);
        win::apply_settings(&Settings { opacity, ..settings.clone() });
        if let Err(error) = settings.save() {
            self.shared.lock().notify(format!("The settings could not be saved: {error}"));
        }
        win::settings_changed();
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
        // The row may move, or the details may cover it, when the stone gets its first result.
        let shown = state.selected().map(|e| (e.id, e.result.is_some()));
        let scroll_to = state.selected.filter(|_| self.shown != shown);
        self.shown = shown;
        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(context, |ui| {
            list::property_filter(ui, &state.settings, actions);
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

fn title_bar(ui: &mut Ui, state: &State, in_settings: bool, actions: &mut Vec<Action>) {
    let t = theme();
    let bar = ui.max_rect();
    let drag = ui.interact(bar, ui.id().with("drag"), Sense::drag());
    if drag.drag_started() {
        actions.push(Action::BeginDrag);
    } else if drag.dragged() {
        actions.push(Action::Drag);
    } else if drag.drag_stopped() {
        actions.push(Action::EndDrag);
    }

    let mut right = bar.right();
    ui.scope_builder(UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let size = vec2(34.0, TITLE_HEIGHT);
        let hint = if in_settings { "Close the settings without saving" } else { "Close the program" };
        if icon_button(ui, Icon::Close, size, hint).clicked() {
            actions.push(if in_settings { Action::CloseSettings { save: false } } else { Action::CloseProgram });
        }
        let hint = format!("Minimize ({} brings the panel back)", state.settings.hotkey_toggle);
        if icon_button(ui, Icon::Minimize, size, &hint).clicked() {
            actions.push(Action::Minimize);
        }
        if !in_settings && icon_button(ui, Icon::Settings, size, "Settings").clicked() {
            actions.push(Action::OpenSettings);
        }
        right = ui.min_rect().left();
    });

    let y = bar.center().y;
    let painter = ui.painter();
    if let Some(divine) = state.rates.as_ref().and_then(|r| r.get("divine")) {
        let end = widgets::price(painter, pos2(right - 10.0, y), Align2::RIGHT_CENTER, 13.0, &format!("{divine:.0}"), "exalted", t.dim);
        let equals = painter.text(pos2(end.left() - 6.0, y), Align2::RIGHT_CENTER, "=", regular(13.0), t.faint);
        let start = widgets::price(painter, pos2(equals.left() - 6.0, y), Align2::RIGHT_CENTER, 13.0, "1", "divine", t.dim);
        right = start.left();
        ui.interact(start.union(end), ui.id().with("rate"), Sense::hover())
            .on_hover_text("What players paid for a Divine Orb on the currency exchange in the last full hour");
    }
    let painter = ui.painter();
    widgets::logo(painter, pos2(bar.left() + 20.0, y), 10.0);
    let league = if state.settings.league.is_empty() { "Waystone Pricer" } else { &state.settings.league };
    let galley = widgets::elided(painter, league, semibold(14.0), t.text, right - bar.left() - 50.0);
    put(painter, pos2(bar.left() + 36.0, y), Align2::LEFT_CENTER, galley);
}

fn footer(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let queued = state.entries.iter().filter(|e| e.is_queued()).count();
    // A thin line along the top edge shows how much of the list is priced.
    if queued > 0 {
        let edge = ui.max_rect().expand2(vec2(SIDE as f32, 8.0));
        let done = (state.entries.len() - queued) as f32 / state.entries.len() as f32;
        let bar = Rect::from_min_size(edge.min, vec2(edge.width(), 2.0));
        ui.painter().rect_filled(bar, 0, t.line);
        ui.painter().rect_filled(bar.with_max_x(edge.left() + edge.width() * done.max(0.03)), 0, t.accent);
    }

    // The line keeps its height whatever is written on it, so the panel does not jump.
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 20.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(20.0);
        if let Some(notice) = &state.notice {
            if notice.undo {
                ui.scope(|ui| {
                    // Room for the button after a long name.
                    ui.set_max_width(ui.available_width() - 45.0);
                    ui.add(egui::Label::new(egui::RichText::new(&notice.text).size(12.5).color(t.text)).truncate());
                });
                if link(ui, "Undo").clicked() {
                    actions.push(Action::Undo);
                }
            } else {
                let text = egui::RichText::new(&notice.text).size(12.5).color(t.warn);
                ui.add(egui::Label::new(text).truncate()).on_hover_text(&notice.text);
            }
            return;
        }
        let waiting = state.waiting_until.and_then(|t| t.checked_duration_since(Instant::now())).map(|d| d.as_secs() + 1);
        let has = |health: fn(&Health) -> bool| state.network.routes.iter().any(|r| health(&r.health));
        let works = has(|h| *h == Health::Works);
        let limited = |until: Option<Instant>| until.is_some_and(|until| until > Instant::now());
        let free = state.network.routes.iter().any(|r| r.health == Health::Works && !limited(r.limited_until));
        let status = match waiting {
            // The queue looks every moment whether a check has ended, so there is nothing to count down.
            _ if queued > 0 && !free && has(|h| *h == Health::Checking) => format!("Checking the proxies, {queued} waiting"),
            Some(left) if queued > 0 && (state.trade_problem.is_some() || !works) => {
                format!("Next try in {}, {queued} waiting", format::countdown(left))
            }
            Some(left) if queued > 0 => format!("Trade limit: {} left, {queued} waiting", format::countdown(left)),
            _ if queued > 0 => format!("Pricing, {queued} left"),
            _ if state.entries.is_empty() => String::new(),
            _ => plural(state.entries.len(), "waystone"),
        };
        note(ui, status, t.dim).on_hover_ui(|ui| proxies::summary(ui, state));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (priced, total) = state.total();
            if priced > 0 {
                ui.label(
                    egui::RichText::new(format!("≈ {}", format::value(total, state.rates.as_ref()))).font(semibold(14.0)).color(t.accent),
                );
                note(ui, format!("{priced} priced"), t.dim);
            }
        });
    });
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some(sort) = segmented(ui, Sort::ALL, state.settings.sort, None) {
            actions.push(Action::Sort(sort));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let any = !state.entries.is_empty();
            if button(ui, Some(Icon::Trash), "Clear", Tone::Danger, any).clicked() {
                actions.push(Action::Clear);
            }
            if button(ui, Some(Icon::Paste), "Paste", Tone::Plain, true)
                .on_hover_text("Add a waystone copied in the game with Ctrl+C")
                .clicked()
            {
                actions.push(Action::Paste);
            }
            let settings = &state.settings;
            let outdated = state.entries.iter().any(|e| !e.is_queued() && e.is_outdated(settings));
            let count = state.entries.iter().filter(|e| e.needs_search(settings)).count();
            let (tone, hint) = match count {
                _ if outdated => (Tone::Accent, "The search conditions have changed since some prices were found"),
                0 if queued < state.entries.len() => (Tone::Plain, "All prices are less than 10 minutes old"),
                _ => (Tone::Plain, "Look again for prices that are old or were not found"),
            };
            let text = if count > 0 { format!("Reprice {count}") } else { "Reprice".into() };
            if button(ui, Some(Icon::Refresh), &text, tone, count > 0).on_hover_text(hint).clicked() {
                actions.push(Action::Reprice);
            }
        });
    });
}

/// Puts controls inside a card that is already painted, without moving what comes after it.
fn place<R>(ui: &mut Ui, min: Pos2, size: egui::Vec2, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(min, size)).layout(layout)))
}
