//! The settings. A copy is edited, and it takes effect only after Save; the theme and the opacity
//! are shown right away.
//!
//! Each tab is a method of the page and has its own file. Only the Proxies tab stands apart, in
//! `proxies.rs` beside this folder: what is changed there takes effect at once.

pub(super) mod controls;

// ---------- tabs ----------

mod hotkeys;
mod panel;
mod pricing;
mod search;

use super::footer::{self, one_line, said, Line};
use super::proxies::Proxies;
use super::theme::{semibold, theme};
use super::widgets::{button, link, note, segmented, Icon, Tone};
use super::{Action, SIDE};
use app::{is_private_league, State};
use eframe::egui::{self, Align, Frame, Key, Layout, Margin, Rect, RichText, ScrollArea, Ui};
use settings::{Command, Settings};
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Search,
    Pricing,
    Panel,
    Hotkeys,
    Proxies,
}

/// What a player needs to know about everything here.
const GUIDE: &str = "https://github.com/AnyoneClown/anypoe2/blob/main/docs/guide.md";

const TABS: [(Tab, &str); 5] =
    [(Tab::Search, "Search"), (Tab::Pricing, "Pricing"), (Tab::Panel, "Panel"), (Tab::Hotkeys, "Hotkeys"), (Tab::Proxies, "Proxies")];

/// Where something is over the game, if the player has put it somewhere.
type Place = Option<[i32; 2]>;

pub(super) struct SettingsPage {
    pub(super) draft: Settings,
    /// The settings when the page was opened.
    opened: Settings,
    tab: Tab,
    private_league: bool,
    proxies: Proxies,
    /// The hotkey that is being pressed right now, and why the last attempt did not fit.
    capture: Option<Command>,
    refused: Option<(Command, &'static str)>,
    /// Whether a field had the focus in the previous frame: egui takes it away on Escape before the
    /// page is drawn.
    had_focus: bool,
    /// The page was opened to write the account, so its field gets the cursor.
    pub(super) wants_account: bool,
    /// Where the panel was when everything was reset, and whether the clock of the map was over the game and where. They go
    /// back to their usual places, unless they have been moved since then.
    reset_from: Option<(Place, (bool, Place))>,
}

impl SettingsPage {
    pub(super) fn new(state: &State, tab: usize) -> Self {
        let settings = state.settings.clone();
        Self {
            private_league: is_private_league(&settings.league),
            draft: settings.clone(),
            opened: settings,
            tab: TABS[tab.min(TABS.len() - 1)].0,
            proxies: Proxies::default(),
            capture: None,
            refused: None,
            had_focus: false,
            wants_account: false,
            reset_from: None,
        }
    }

    /// The number of the tab that is open.
    pub(super) fn tab(&self) -> usize {
        TABS.iter().position(|(tab, _)| *tab == self.tab).unwrap_or_default()
    }

    /// Returns the place of the line with the messages.
    pub(super) fn show(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let before = (self.draft.theme, self.draft.opacity);
        if !self.private_league && self.draft.league == self.opened.league && self.draft.league != state.settings.league {
            // The league was detected while the page was open.
            self.draft.league = state.settings.league.clone();
            self.opened.league = state.settings.league.clone();
            // Otherwise a click on it would not be noticed.
            self.draft.league_is_stand_in = state.settings.league_is_stand_in;
            self.opened.league_is_stand_in = state.settings.league_is_stand_in;
        }
        // Escape first closes an open list or stops the capture, and only then the page.
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let busy = self.capture.is_some() || egui::Popup::is_any_open(ui.ctx()) || self.had_focus;
        if escape && !busy {
            actions.push(Action::CloseSettings { save: false });
        }

        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 9));
        let save = egui::Panel::bottom("save").frame(chrome).show_separator_line(false).show(ui, |ui| {
            let problem = self.problem();
            // As below the list, one line has the place for everything there is to say.
            let line = one_line(ui, Layout::left_to_right(Align::Center), |ui| {
                // What has just been said is gone in a moment, and the problem stays.
                if let Some(problem) = problem.as_ref().filter(|_| state.notice.is_none()) {
                    Line::of(problem.to_string(), t.bad).show(ui, state);
                } else if let Some(line) = said(state).or_else(|| footer::problem(state)) {
                    line.show_with_link(ui, state, actions);
                }
            });
            ui.horizontal(|ui| {
                if button(ui, Some(Icon::Check), "Save", Tone::Accent, problem.is_none()).clicked() {
                    actions.push(Action::CloseSettings { save: true });
                }
                if button(ui, None, "Cancel", Tone::Plain, true).clicked() {
                    actions.push(Action::CloseSettings { save: false });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if link(ui, "Reset to defaults")
                        .on_hover_text(
                            "Everything except the league, the account, the proxies, the modifiers you marked, what you look \
                             for on rare items and the regexes you saved. The panel goes back to its usual place too.",
                        )
                        .clicked()
                    {
                        self.reset(state);
                    }
                });
            });
            line
        });

        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(ui, |ui| {
            Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 12, bottom: 4 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Settings").font(semibold(20.0)).color(t.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if link(ui, "Guide").on_hover_text("Opens in the browser and explains everything here").clicked() {
                            actions.push(Action::Open(GUIDE.into()));
                        }
                        note(ui, concat!("Version ", env!("CARGO_PKG_VERSION")), t.faint);
                    });
                });
                ui.add_space(4.0);
                if let Some(tab) = segmented(ui, &TABS, self.tab, Some(ui.available_width())) {
                    self.tab = tab;
                    self.capture = None;
                }
            });
            ScrollArea::vertical().id_salt(("settings", self.tab as usize)).auto_shrink([false; 2]).show(ui, |ui| {
                Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 4, bottom: 16 }).show(ui, |ui| match self.tab {
                    Tab::Search => self.search(ui, state, actions),
                    Tab::Pricing => self.pricing(ui),
                    Tab::Panel => self.panel(ui),
                    Tab::Hotkeys => self.hotkeys(ui),
                    Tab::Proxies => self.proxies.show(ui, state, actions),
                });
            });
        });

        self.had_focus = ui.memory(|m| m.focused().is_some());
        if before != (self.draft.theme, self.draft.opacity) {
            let preview = Settings { opacity: self.draft.opacity, ..state.settings.clone() };
            actions.push(Action::Preview(Box::new(preview)));
            ui.request_repaint();
        }
        save.inner
    }

    /// The draft together with everything that has changed outside this page since it was opened.
    pub(super) fn merged(&self, current: &Settings) -> Settings {
        let mut settings = Settings {
            // Whoever clicks on that very league wants to stay there.
            league_is_stand_in: current.league_is_stand_in && self.draft.league_is_stand_in == self.opened.league_is_stand_in,
            league_message: current.league_message.clone(),
            compare_by: current.compare_by.clone(),
            warn_mods: current.warn_mods.clone(),
            ignored_mods: current.ignored_mods.clone(),
            wanted_mods: current.wanted_mods.clone(),
            proxies: current.proxies.clone(),
            own_connection: current.own_connection,
            free_position: current.free_position,
            details_open: current.details_open,
            regexes: current.regexes.clone(),
            choices: current.choices.clone(),
            seen_pages: current.seen_pages.clone(),
            clock: current.clock,
            clock_place: current.clock_place,
            ..self.draft.clone()
        };
        if let Some((place, clock)) = self.reset_from {
            settings.compare_by = Settings::default().compare_by;
            settings.free_position = current.free_position.filter(|now| Some(*now) != place);
            if (current.clock, current.clock_place) == clock {
                (settings.clock, settings.clock_place) = Default::default();
            }
        }
        if self.draft.league == self.opened.league || self.draft.league.trim().is_empty() {
            settings.league = current.league.clone();
        }
        settings.league = settings.league.trim().to_string();
        settings.account = settings.account.trim().to_string();
        settings
    }

    fn reset(&mut self, state: &State) {
        let old = std::mem::take(&mut self.draft);
        (self.draft.league, self.draft.league_is_stand_in) = (old.league, old.league_is_stand_in);
        self.draft.account = old.account;
        self.refused = None;
        self.capture = None;
        self.reset_from = Some((state.settings.free_position, (state.settings.clock, state.settings.clock_place)));
    }

    /// Why the settings cannot be saved.
    fn problem(&self) -> Option<Cow<'static, str>> {
        let d = &self.draft;
        if self.private_league && !is_private_league(&d.league) {
            return Some("The name of a private league ends with its number, for example (PL12345)".into());
        }
        if self.proxies.has_unsaved() {
            return Some("Press Add on the Proxies tab, or clear the field there".into());
        }
        let mut pairs =
            Command::ALL.iter().enumerate().flat_map(|(i, first)| Command::ALL[i + 1..].iter().map(move |second| (first, second)));
        let (first, second) = pairs.find(|(first, second)| !first.hotkey(d).is_empty() && first.hotkey(d) == second.hotkey(d))?;
        // The tab is long, so one of them may be out of sight.
        Some(format!("Same hotkey: “{}” and “{}”", first.words().0, second.words().0).into())
    }
}
