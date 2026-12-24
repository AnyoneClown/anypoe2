//! Everything the panel can be asked to do, and how it is done.

use super::{App, Guarded, NOTICE_TIME, SAME_PLACE};
use app::{count, Update};
use eframe::egui;
use item::{Limits, Measure};
use settings::Settings;
use std::path::PathBuf;
use std::time::Duration;

/// Two clicks on the cross closer to each other than this, in seconds, are one hasty click.
const HASTY: f64 = 0.6;

/// Drawing only reads the state and collects these. They are carried out afterwards.
pub(super) enum Action {
    /// Shows the details of this item.
    Pick(u64),
    CloseDetails,
    Remove(u64),
    /// Price the item again, with search limits chosen by hand or with the usual ones.
    Search(u64, Option<Limits>),
    Reprice,
    Clear,
    Undo,
    Paste,
    ToggleProperty(&'static str),
    ToggleWarning(String),
    /// Compare tablets by this modifier of the item, or stop doing it.
    ToggleModifier(u64, Measure),
    /// Compare tablets by this modifier only where it matters, as usual.
    ForgetModifier(Measure),
    Arrange,
    AddProxies(Vec<String>),
    RemoveProxies(Vec<String>),
    UseOwnConnection(bool),
    CheckProxies,
    Open(String),
    CopyNote(String),
    /// Load the newer version.
    Update,
    /// It is here: start its setup and close the program.
    Install(PathBuf),
    OpenShop,
    CloseShop,
    /// Look at what the player has for sale.
    CheckShop,
    /// This listing, gone at this check, was not sold.
    ForgetSale(String, i64),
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
        // After these the next click at the same place does something else.
        match action {
            Action::Pick(_)
            | Action::CloseDetails
            | Action::Remove(_)
            | Action::RemoveProxies(_)
            | Action::ToggleWarning(_)
            | Action::ToggleModifier(..)
            | Action::ForgetModifier(_)
            | Action::OpenShop
            | Action::CloseShop
            | Action::ForgetSale(..) => self.guard_second_click(context, SAME_PLACE),
            // The panel may get another size and place, and with them another point of it under the mouse.
            Action::CloseSettings { save: true } => self.guard_second_click(context, f32::INFINITY),
            Action::CloseSettings { save: false } => self.guard_second_click(context, SAME_PLACE),
            _ => {}
        }
        // Window calls and slow ones first: none of them may run while the state is locked.
        match action {
            Action::Minimize => return self.desktop().minimize(),
            Action::CloseProgram => {
                // Usually nothing gets lost, so there is nothing to ask.
                let is_saved = self.shared.save_list().is_ok();
                let now = context.input(|i| i.time);
                let mut state = self.shared.lock();
                let asked = self.close_asked.map(|at| now - at).filter(|time| *time < NOTICE_TIME.as_secs_f64());
                if is_saved || state.entries.is_empty() || asked.is_some_and(|time| time >= HASTY) {
                    return context.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if asked.is_some() {
                    return; // a double click is not an answer to what has only just been written
                }
                self.close_asked = Some(now);
                let what = count(&state.entries);
                state.notify(format!("The list cannot be saved. Click again to lose {what}"));
            }
            Action::Update => self.shared.load_update(),
            Action::Install(setup) => {
                self.shared.lock().update = Update::None; // once is enough
                let _ = (self.shared.save_settings(), self.shared.save_list());
                if self.desktop().start_setup(&setup) {
                    return context.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                self.shared.lock().notify("The setup of the new version could not be started");
            }
            Action::BeginDrag => return self.desktop().begin_drag(),
            Action::Drag => {
                // A window that has been hidden does not hear of the release.
                return if self.desktop().drag() { context.request_repaint() } else { context.stop_dragging() };
            }
            Action::EndDrag => {
                let Some(place) = self.desktop().end_drag() else { return };
                self.change_settings(|s| s.free_position = place);
            }
            Action::Open(url) => {
                if !self.desktop().open_url(&url) {
                    self.shared.lock().notify("Could not open the browser");
                }
            }
            Action::CopyNote(text) => {
                let done = self.desktop().copy(&text);
                self.shared.lock().notify(if done { format!("Copied {text}") } else { "The clipboard is busy, try again".into() });
            }
            Action::Paste => {
                let text = self.desktop().copied(Duration::from_millis(100));
                let mut state = self.shared.lock();
                match text {
                    None => state.notify("The clipboard is busy, try again"),
                    Some(text) if !state.add(&text) => state.notify("There is nothing on the clipboard that can be priced"),
                    Some(_) => {}
                }
            }
            Action::OpenSettings => {
                self.open_settings(0);
                self.desktop().set_editing(true);
            }
            Action::Preview(settings) => self.desktop().apply_settings(&settings),
            Action::CloseSettings { save } => {
                match self.settings.take().filter(|_| save) {
                    Some(page) => self.change_settings(|s| *s = page.merged(s)),
                    None => {
                        let settings = self.shared.lock().settings.clone();
                        self.desktop().apply_settings(&settings);
                    }
                }
                self.desktop().set_editing(false);
            }
            Action::ToggleProperty(key) => self.change_settings(|s| s.toggle(key)),
            Action::ToggleWarning(template) => self.change_settings(|s| {
                if !s.warn_mods.remove(&template) {
                    s.warn_mods.insert(template);
                }
            }),
            Action::ToggleModifier(id, measure) => {
                let item = self.shared.lock().entries.iter().find(|entry| entry.id == id).map(|entry| entry.item.clone());
                if let Some(item) = item {
                    self.change_settings(|s| s.toggle_modifier(&item, measure));
                }
            }
            Action::ForgetModifier(measure) => self.change_settings(|s| s.forget_modifier(measure)),
            Action::OpenShop => self.open_shop(false),
            Action::CloseShop => self.shop = None,
            Action::CheckShop => self.shared.lock().check_shop(),
            Action::ForgetSale(id, at) => self.shared.lock().forget_sale(&id, at),
            Action::Arrange => self.shared.lock().arrange(),
            Action::AddProxies(new) => self.change_settings(|s| {
                let known = std::mem::take(&mut s.proxies);
                s.proxies = known.iter().cloned().chain(new.into_iter().filter(|p| !known.contains(p))).collect();
            }),
            Action::RemoveProxies(gone) => self.change_settings(|s| {
                s.proxies.retain(|p| !gone.contains(p));
                s.own_connection |= s.proxies.is_empty();
            }),
            Action::UseOwnConnection(on) => self.change_settings(|s| s.own_connection = on),
            Action::CheckProxies => self.shared.lock().check_proxies(),
            Action::Pick(id) => {
                self.shared.lock().pick(id);
                self.shared.show_details(true);
            }
            Action::CloseDetails => self.shared.show_details(false),
            Action::Remove(id) => self.shared.lock().remove(id),
            Action::Search(id, custom) => self.shared.lock().search_again(id, custom),
            Action::Reprice => self.shared.lock().reprice(),
            Action::Clear => self.shared.lock().clear(),
            Action::Undo => self.shared.lock().undo(),
        }
        self.shared.changed();
    }

    /// This click changes what the next one does if it is no farther away than that, and a double click
    /// must not do both.
    pub(super) fn guard_second_click(&mut self, context: &egui::Context, reach: f32) {
        let place = context.input(|i| i.pointer.interact_pos().filter(|_| i.pointer.any_click()));
        self.guarded = place.map(|place| Guarded { place, reach, since: None });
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
        self.desktop().apply_settings(&Settings { opacity, ..settings.clone() });
        self.shared.save_settings_later();
        self.desktop().settings_changed();
    }
}
