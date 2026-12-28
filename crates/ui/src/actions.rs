//! Everything the panel can be asked to do, and how it is done.

use super::title_bar::Page;
use super::{tabs, App, Guarded, SettingsPage, NOTICE_TIME, SAME_PLACE};
use app::{count, State, Trouble, Update};
use eframe::egui;
use item::{Limits, Measure};
use net::Source;
use settings::{SavedRegex, Settings};
use std::path::PathBuf;
use std::time::Duration;
use update::Release;

/// Two clicks on the cross, on `Remove all` or on the bin of a proxy closer to each other than this, in seconds, are one
/// hasty click.
pub(super) const HASTY: f64 = 0.6;

/// Drawing only reads the state and collects these. They are carried out afterwards.
pub(super) enum Action {
    /// Shows the details of this item: of a ware when the shop is open, otherwise of one in the list.
    Pick(u64),
    ClosePopup,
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
    /// This one and the next ask first.
    RemoveProxies(Vec<String>),
    RemoveAllProxies,
    UseOwnConnection(bool),
    CheckProxies,
    Open(String),
    CopyNote(String),
    /// Load the newer version.
    Update,
    /// It is here: start its setup and close the program.
    Install(Release, PathBuf),
    /// Open the page of this tab, as it was left.
    Show(Page),
    /// Show the details of the map that was entered at this moment, or close them.
    PickMap(i64),
    /// Show the time in the map over the game, or hide it.
    SwitchClock,
    /// Look at what the player has for sale.
    CheckShop,
    CopyRegex(String),
    /// Opens the form for the one at this place.
    EditRegex(usize),
    /// Opens the form for the one on the clipboard, or an empty one.
    PasteRegex,
    /// Puts it at this place, or after the others.
    KeepRegex(Option<usize>, SavedRegex),
    ForgetRegex(usize),
    CloseRegexForm,
    /// The player has read this.
    Dismiss(Trouble),
    /// This listing, gone at this check, was not sold.
    ForgetSale(String, i64),
    /// Where they were left.
    OpenSettings,
    /// Opens the settings where the account is written.
    EnterAccount,
    /// Shows the panel as it would look with these settings.
    Preview(Box<Settings>),
    CloseSettings {
        save: bool,
    },
    HidePanel,
    CloseProgram,
    BeginDrag,
    Drag,
    EndDrag,
}

/// What is lost when `list.json` cannot be saved, if there is anything.
pub(super) fn at_stake(state: &State) -> Option<String> {
    if !state.entries.is_empty() {
        return Some(count(&state.entries));
    }
    if !state.shop.wares.is_empty() || !state.shop.sales.is_empty() {
        return Some("the data of your shop".into());
    }
    // The maps themselves are read from the log of the game again.
    (!state.maps.looks.is_empty()).then(|| "the experience you looked at".into())
}

/// What a line on the Proxies tab is called in a question. Passwords are never shown.
fn name(source: Source) -> String {
    match source {
        Source::List(_) => format!("the list from {}", source.name()),
        Source::Proxy(_) => source.name(),
    }
}

impl App {
    pub(super) fn apply(&mut self, context: &egui::Context, action: Action) {
        // After these the next click at the same place does something else.
        match action {
            Action::Pick(_)
            | Action::ClosePopup
            | Action::CloseDetails
            | Action::Remove(_)
            | Action::Search(..)
            | Action::RemoveProxies(_)
            | Action::RemoveAllProxies
            | Action::ToggleWarning(_)
            | Action::ToggleModifier(..)
            | Action::ForgetModifier(_)
            | Action::Show(_)
            | Action::PickMap(_)
            | Action::EditRegex(_)
            | Action::PasteRegex
            | Action::KeepRegex(..)
            | Action::ForgetRegex(_)
            | Action::CloseRegexForm
            | Action::ForgetSale(..)
            | Action::Dismiss(_)
            | Action::CloseProgram => self.guard_second_click(context, SAME_PLACE),
            // The panel may get another size and place, and with them another point of it under the mouse.
            Action::CloseSettings { save: true } => self.guard_second_click(context, f32::INFINITY),
            Action::CloseSettings { save: false } => self.guard_second_click(context, SAME_PLACE),
            _ => {}
        }
        // Window calls and slow ones first: none of them may run while the state is locked.
        match action {
            Action::HidePanel => return self.desktop().hide(),
            Action::CloseProgram => {
                if self.may_close(context) {
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                return;
            }
            Action::Update => self.shared.load_update(),
            Action::Install(release, setup) => {
                self.shared.lock().update = Update::None; // once is enough
                let why = if self.shared.save_settings().is_err() {
                    "the settings cannot be saved"
                } else if self.shared.save_list().is_err() && at_stake(&self.shared.lock()).is_some() {
                    "the list cannot be saved"
                } else if self.desktop().start_setup(&setup) {
                    return context.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    "the setup could not be started"
                };
                self.shared.lock().update = Update::Failed(release, why.into());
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
                let mut state = self.shared.lock();
                if done {
                    state.tell(format!("Copied {text}"))
                } else {
                    state.notify("The clipboard is busy, try again")
                }
            }
            Action::CopyRegex(text) => {
                let done = self.desktop().copy(&text);
                let mut state = self.shared.lock();
                if done {
                    state.tell("Now click the search field of the stash and press Ctrl+V");
                    if let Some(notice) = &state.notice {
                        self.regexes.mark_copied(text, notice.at);
                    }
                } else {
                    state.notify("The clipboard is busy, try again")
                }
            }
            Action::Paste => {
                let text = self.desktop().copied(Duration::from_millis(100));
                let mut state = self.shared.lock();
                match text {
                    None => state.notify("The clipboard is busy, try again"),
                    Some(text) => match state.take(&text).map(|added| added.id) {
                        None => state.notify("There is nothing on the clipboard that can be priced"),
                        // Its popup asks what a similar one must have.
                        Some(id) if state.has_popup(id) => state.open_popup(id, false),
                        Some(_) => {}
                    },
                }
            }
            Action::OpenSettings => {
                self.open_settings(self.settings_tab);
                self.desktop().set_editing(true);
            }
            Action::EnterAccount => {
                self.settings_tab = 0;
                self.apply(context, Action::OpenSettings);
                if let Some(page) = &mut self.settings {
                    page.wants_account = true;
                }
                return;
            }
            Action::Preview(settings) => self.desktop().apply_settings(&settings),
            Action::CloseSettings { save } => {
                self.settings_tab = self.settings.as_ref().map_or(self.settings_tab, SettingsPage::tab);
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
                let item = self.shared.lock().find(id).map(|entry| entry.item.clone());
                if let Some(item) = item {
                    self.change_settings(|s| s.toggle_modifier(&item, measure));
                }
            }
            Action::ForgetModifier(measure) => self.change_settings(|s| s.forget_modifier(measure)),
            Action::Show(page) => {
                self.page = page;
                let unseen = tabs::unseen(&self.shared.lock().settings, page);
                if let Some(id) = unseen {
                    self.change_settings(|s| s.seen_pages.extend([id.to_string()]));
                }
            }
            Action::EditRegex(at) => {
                self.edit_regex(at);
                self.desktop().set_editing(true);
            }
            Action::PasteRegex => {
                let text = self.desktop().copied(Duration::from_millis(100));
                let is_kept = |new: &SavedRegex| self.shared.lock().settings.regexes.iter().any(|old| old.text == new.text);
                let pasted = match text.as_deref().map(SavedRegex::pasted) {
                    None => Err("The clipboard is busy, press Ctrl+V here"),
                    Some(None) => Err("Copy a regex first, then press Ctrl+V here"),
                    // The one that was copied on this page is usually still there.
                    Some(Some(regex)) if is_kept(&regex) => Err("It is saved already. Copy another one, then press Ctrl+V"),
                    Some(Some(regex)) => Ok(regex),
                };
                self.regexes.add(pasted);
                self.desktop().set_editing(true);
            }
            Action::KeepRegex(at, regex) => {
                self.change_settings(|s| match at.and_then(|at| s.regexes.get_mut(at)) {
                    Some(old) => *old = regex,
                    None => s.regexes.push(regex),
                });
                self.close_regex_form();
            }
            Action::ForgetRegex(at) => {
                let mut gone = None;
                self.change_settings(|s| gone = (at < s.regexes.len()).then(|| s.regexes.remove(at)));
                if let Some(regex) = gone {
                    self.shared.lock().removed_regex(at, regex);
                }
                self.close_regex_form();
            }
            Action::CloseRegexForm => self.close_regex_form(),
            Action::PickMap(started) => self.maps.pick(started),
            Action::SwitchClock => self.change_settings(|s| s.clock = !s.clock),
            Action::CheckShop => self.shared.lock().check_shop(),
            Action::ForgetSale(id, at) => self.shared.lock().forget_sale(&id, at),
            Action::Arrange => self.shared.lock().arrange(),
            Action::AddProxies(new) => self.change_settings(|s| {
                let known = std::mem::take(&mut s.proxies);
                s.proxies = known.iter().cloned().chain(new.into_iter().filter(|p| !known.contains(p))).collect();
            }),
            Action::RemoveProxies(gone) => {
                let names: Vec<String> = gone.iter().filter_map(|line| Source::parse(line).ok()).map(name).collect();
                self.remove_proxies(context, gone, format!("Click again to remove {}", names.join(", ")));
            }
            Action::RemoveAllProxies => {
                let all = self.shared.lock().settings.proxies.clone();
                self.remove_proxies(context, all, "Click again to remove all the proxies and their passwords".into());
            }
            Action::UseOwnConnection(on) => self.change_settings(|s| s.own_connection = on),
            Action::CheckProxies => self.shared.lock().check_proxies(),
            Action::Pick(id) if self.page == Page::Shop => self.shop.pick(Some(id)),
            Action::Pick(id) => {
                let has_popup = {
                    let mut state = self.shared.lock();
                    let has_popup = state.has_popup(id);
                    if has_popup {
                        state.open_popup(id, false);
                    } else {
                        state.pick(id);
                    }
                    has_popup
                };
                if !has_popup {
                    self.shared.show_details(true);
                }
            }
            Action::ClosePopup => {
                let is_alone = self.shared.lock().close_popup();
                if is_alone {
                    self.desktop().hide();
                }
            }
            Action::CloseDetails if self.page == Page::Shop => self.shop.pick(None),
            Action::CloseDetails => self.shared.show_details(false),
            Action::Remove(id) => self.shared.lock().remove(id),
            Action::Search(id, custom) => {
                // Whoever only asks once more chooses nothing, and may have chosen otherwise on another one of the class since.
                let item = {
                    let state = self.shared.lock();
                    let entry = state.find(id).filter(|entry| entry.custom != custom && entry.item.gear().is_some());
                    entry.map(|entry| entry.item.clone())
                };
                if let Some((item, chosen)) = item.zip(custom.as_ref()) {
                    self.change_settings(|s| s.remember_choice(&item, chosen));
                }
                self.shared.lock().search_again(id, custom);
            }
            Action::Reprice => self.shared.lock().reprice(),
            Action::Clear => self.shared.lock().clear(),
            Action::Dismiss(trouble) => {
                self.shared.lock().troubles.remove(&trouble);
                if trouble == Trouble::LeagueOver {
                    self.shared.lock().settings.league_message.clear();
                    self.shared.save_settings_later(); // or it would be there again after the next start
                }
            }
            Action::Undo => {
                let regex = {
                    let mut state = self.shared.lock();
                    state.undo();
                    state.take_regex()
                };
                if let Some((at, regex)) = regex {
                    self.change_settings(|s| {
                        // It may have been pasted again in the meantime.
                        if s.regexes.iter().all(|old| old.text != regex.text) {
                            s.regexes.insert(at.min(s.regexes.len()), regex);
                        }
                    });
                }
            }
        }
        self.shared.changed();
    }

    /// Nothing brings a login or a link back, so the first click only asks, and the second one on the same line removes it.
    fn remove_proxies(&mut self, context: &egui::Context, gone: Vec<String>, question: String) {
        let now = context.input(|i| i.time);
        let asked = self.removal_asked.as_ref().filter(|(_, about)| *about == gone).map(|(at, _)| now - at);
        match asked.filter(|time| *time < NOTICE_TIME.as_secs_f64()) {
            Some(time) if time < HASTY => {} // it is still the first click
            Some(_) => {
                self.removal_asked = None;
                self.change_settings(|s| {
                    s.proxies.retain(|p| !gone.contains(p));
                    s.own_connection |= s.proxies.is_empty();
                });
                self.shared.lock().notice = None; // it has been answered
            }
            None => {
                self.removal_asked = Some((now, gone));
                self.shared.lock().notify(question);
            }
        }
    }

    /// Saves everything, and returns whether the program may close now. When something would be lost, the player is asked
    /// first, and closes it once more.
    pub(super) fn may_close(&mut self, context: &egui::Context) -> bool {
        if self.knows_loss {
            return true;
        }
        let (has_settings, has_list) = (self.shared.save_settings().is_ok(), self.shared.save_list().is_ok());
        let now = context.input(|i| i.time);
        let mut state = self.shared.lock();
        let question = match at_stake(&state).filter(|_| !has_list) {
            Some(what) if has_settings => format!("The list cannot be saved. Close again to lose {what}"),
            Some(what) => format!("Nothing can be saved. Close again to lose {what}"),
            None if has_settings => return true, // usually nothing gets lost, so there is nothing to ask
            None => "The settings cannot be saved. Close again to lose the changes".into(),
        };
        match self.close_asked.map(|at| now - at).filter(|time| *time < NOTICE_TIME.as_secs_f64()) {
            Some(time) if time < HASTY => false, // a double click is not an answer to what has only just been written
            Some(_) => {
                self.knows_loss = true;
                true
            }
            None => {
                self.close_asked = Some(now);
                state.notify(question);
                drop(state);
                self.shared.changed();
                false
            }
        }
    }

    /// The game gets the keyboard back.
    fn close_regex_form(&mut self) {
        self.regexes.close_form();
        self.desktop().set_editing(false);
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
