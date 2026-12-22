//! Everything the panel can be asked to do, and how it is done.

use super::{App, NOTICE_TIME};
use crate::app::count;
use crate::item::{Group, Limits, Measure};
use crate::settings::{Settings, Side, Sort};
use crate::win;
use eframe::egui;
use std::time::{Duration, Instant};

/// Drawing only reads the state and collects these. They are carried out afterwards.
pub(super) enum Action {
    /// `None` closes the details.
    Select(Option<u64>),
    Remove(u64),
    /// Price the item again, with search limits chosen by hand or with the usual ones.
    Search(u64, Option<Limits>),
    Reprice,
    Clear,
    Undo,
    Paste,
    ToggleProperty(&'static str),
    ToggleWarning(String),
    /// Compare tablets by this modifier, or stop doing it.
    ToggleModifier(Measure),
    ShowGroup(Option<Group>),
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
    pub(super) fn apply(&mut self, context: &egui::Context, action: Action) {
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
                let what = count(&state.entries);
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
                    Some(text) if !state.add(&text) => state.notify("There is no waystone or tablet on the clipboard"),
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
            Action::ToggleModifier(measure) => self.change_settings(|s| s.toggle_modifier(measure)),
            Action::ShowGroup(group) => self.shared.lock().show_group(group),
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
    pub(super) fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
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
        if let Err(error) = self.shared.save_settings() {
            self.shared.lock().notify(format!("The settings could not be saved: {error}"));
        }
        win::settings_changed();
    }
}
