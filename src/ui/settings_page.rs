//! The settings. A copy is edited, and it takes effect only after Save; the theme and the opacity
//! are shown right away.

use super::proxies::Proxies;
use super::theme::{regular, semibold, theme, THEMES};
use super::widgets::{button, choice, icon, key_caps, link, note, segmented, slider, stroke, toggle, Icon, Tone, ROUND};
use super::{Action, SIDE};
use crate::app::{is_private_league, State};
use crate::hotkey::{key_code, Hotkey};
use crate::item::table;
use crate::item::{Measure, PROPS};
use crate::settings::*;
use eframe::egui::{self, pos2, vec2, Align, Align2, Event, Frame, Key, Layout, Margin, Rect, RichText, ScrollArea, Sense, StrokeKind, Ui};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Search,
    Pricing,
    Panel,
    Hotkeys,
    Proxies,
}

const TABS: [(Tab, &str); 5] =
    [(Tab::Search, "Search"), (Tab::Pricing, "Pricing"), (Tab::Panel, "Panel"), (Tab::Hotkeys, "Hotkeys"), (Tab::Proxies, "Proxies")];

/// The hotkeys in the order they are shown: title, hint, whether it may be empty.
const HOTKEYS: [(&str, &str, bool); 4] = [
    ("Add an item", "Prices the waystone or the tablet under the cursor", false),
    ("Show or hide the panel", "Together with the prices over the items", false),
    ("Open the search on trade", "For the item selected in the list", true),
    ("Clear the list", "It can be undone for a few seconds", true),
];

/// The key of the game itself, which comes after the hotkeys and has no modifiers.
const INVENTORY_KEY: usize = HOTKEYS.len();

pub struct SettingsPage {
    pub draft: Settings,
    /// The settings when the page was opened.
    opened: Settings,
    tab: Tab,
    private_league: bool,
    proxies: Proxies,
    /// The hotkey that is being pressed right now, and why the last attempt did not fit.
    capture: Option<usize>,
    refused: Option<(usize, &'static str)>,
    /// Whether a field had the focus in the previous frame: egui takes it away on Escape before the
    /// page is drawn.
    had_focus: bool,
    was_reset: bool,
}

impl SettingsPage {
    pub fn new(state: &State, tab: usize) -> Self {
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
            was_reset: false,
        }
    }

    pub(super) fn show(&mut self, context: &egui::Context, state: &State, actions: &mut Vec<Action>) {
        let t = theme();
        let before = (self.draft.theme, self.draft.opacity);
        if self.draft.league == self.opened.league && self.draft.league != state.settings.league {
            // The league was detected while the page was open.
            self.draft.league = state.settings.league.clone();
            self.opened.league = state.settings.league.clone();
        }
        if self.opened.side != state.settings.side {
            // The panel was dragged while the page was open.
            if self.draft.side == self.opened.side {
                self.draft.side = state.settings.side;
            }
            self.opened.side = state.settings.side;
        }
        // Escape first closes an open list or stops the capture, and only then the page.
        let escape = context.input(|i| i.key_pressed(Key::Escape));
        let busy = self.capture.is_some() || egui::Popup::is_any_open(context) || self.had_focus;
        if escape && !busy {
            actions.push(Action::CloseSettings { save: false });
        }

        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 9));
        egui::TopBottomPanel::bottom("save").frame(chrome).show_separator_line(false).show(context, |ui| {
            if let Some(notice) = &state.notice {
                note(ui, &notice.text, t.warn);
            }
            let problem = self.problem();
            if let Some(problem) = problem {
                note(ui, problem, t.bad);
            }
            ui.horizontal(|ui| {
                if button(ui, Some(Icon::Check), "Save", Tone::Accent, problem.is_none()).clicked() {
                    actions.push(Action::CloseSettings { save: true });
                }
                if button(ui, None, "Cancel", Tone::Plain, true).clicked() {
                    actions.push(Action::CloseSettings { save: false });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if link(ui, "Reset to defaults")
                        .on_hover_text("Everything except the league, the account, the proxies and the modifiers you marked")
                        .clicked()
                    {
                        self.reset();
                    }
                });
            });
        });

        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(context, |ui| {
            Frame::new().inner_margin(Margin { left: 14, right: 14, top: 12, bottom: 4 }).show(ui, |ui| {
                ui.label(RichText::new("Settings").font(semibold(20.0)).color(t.text));
                ui.add_space(4.0);
                if let Some(tab) = segmented(ui, &TABS, self.tab, Some(ui.available_width())) {
                    self.tab = tab;
                    self.capture = None;
                }
            });
            ScrollArea::vertical().id_salt(self.tab as usize).auto_shrink([false; 2]).show(ui, |ui| {
                Frame::new().inner_margin(Margin { left: 14, right: 14, top: 4, bottom: 16 }).show(ui, |ui| match self.tab {
                    Tab::Search => self.search(ui, state, actions),
                    Tab::Pricing => self.pricing(ui),
                    Tab::Panel => self.panel(ui),
                    Tab::Hotkeys => self.hotkeys(ui),
                    Tab::Proxies => self.proxies.show(ui, state, actions),
                });
            });
        });

        self.had_focus = context.memory(|m| m.focused().is_some());
        if before != (self.draft.theme, self.draft.opacity) {
            let preview = Settings { opacity: self.draft.opacity, ..state.settings.clone() };
            actions.push(Action::Preview(Box::new(preview)));
            context.request_repaint();
        }
    }

    /// The draft together with everything that has changed outside this page since it was opened.
    pub(super) fn merged(&self, current: &Settings) -> Settings {
        let mut settings = Settings {
            compare_by: current.compare_by.clone(),
            warn_mods: current.warn_mods.clone(),
            ignored_mods: current.ignored_mods.clone(),
            proxies: current.proxies.clone(),
            own_connection: current.own_connection,
            sort: current.sort,
            free_position: current.free_position,
            ..self.draft.clone()
        };
        if self.was_reset {
            let default = Settings::default();
            (settings.compare_by, settings.sort) = (default.compare_by, default.sort);
        }
        if self.draft.league == self.opened.league || self.draft.league.trim().is_empty() {
            settings.league = current.league.clone();
        }
        if self.draft.side == self.opened.side {
            settings.side = current.side;
        }
        settings.league = settings.league.trim().to_string();
        settings.account = settings.account.trim().to_string();
        settings
    }

    fn reset(&mut self) {
        let old = std::mem::take(&mut self.draft);
        self.draft.league = old.league;
        self.draft.account = old.account;
        self.refused = None;
        self.capture = None;
        self.was_reset = true;
    }

    fn hotkey(&mut self, index: usize) -> &mut String {
        match index {
            0 => &mut self.draft.hotkey_add,
            1 => &mut self.draft.hotkey_toggle,
            2 => &mut self.draft.hotkey_trade,
            3 => &mut self.draft.hotkey_clear,
            _ => &mut self.draft.inventory_key,
        }
    }

    /// Why the settings cannot be saved.
    fn problem(&self) -> Option<&'static str> {
        let d = &self.draft;
        if self.private_league && !is_private_league(&d.league) {
            return Some("The name of a private league ends with its number, for example (PL12345)");
        }
        if self.proxies.has_unsaved() {
            return Some("Press Add on the Proxies tab, or clear the field there");
        }
        let keys: Vec<&String> =
            [&d.hotkey_add, &d.hotkey_toggle, &d.hotkey_trade, &d.hotkey_clear].into_iter().filter(|k| !k.is_empty()).collect();
        let repeated = keys.iter().enumerate().any(|(i, key)| keys[..i].contains(key));
        repeated.then_some("Two actions have the same hotkey")
    }

    // ---------- tabs ----------

    fn search(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
        let t = theme();
        let d = &mut self.draft;
        section(ui, "What to search");
        field(ui, "League", if state.leagues.is_empty() { "The list has not loaded yet" } else { "" });
        const PRIVATE: &str = "Private league…";
        let shown = match (self.private_league, d.league.is_empty()) {
            (true, _) => PRIVATE,
            (_, true) => "Detected automatically",
            _ => &d.league,
        };
        let shown = shown.to_string();
        egui::ComboBox::from_id_salt("league").width(260.0).selected_text(shown).show_ui(ui, |ui| {
            for league in &state.leagues {
                if ui.selectable_label(!self.private_league && d.league == *league, league).clicked() {
                    d.league = league.clone();
                    self.private_league = false;
                }
            }
            if ui.selectable_label(self.private_league, PRIVATE).clicked() {
                self.private_league = true;
            }
        });
        if self.private_league {
            text_field(ui, &mut d.league, "Friends (PL12345)");
            note(ui, "Exactly as it is written on the trade site", t.faint);
        }
        field(ui, "Listings to compare with", "Offline sellers often ask for prices that are long out of date");
        choice(ui, "status", &mut d.listing_status, 260.0);
        field(ui, "Listed within", "");
        choice(ui, "within", &mut d.listed_within, 260.0);
        field(ui, "Your account", "So that your own listings do not affect the price. May be left empty.");
        text_field(ui, &mut d.account, "Name#1234");

        section(ui, "What counts as similar");
        note(ui, "Yours is compared with items that are not worse in anything that counts.", t.faint);
        switch(
            ui,
            "Accept weaker ones when there are too few",
            "They are cheaper, so the price may then be marked as \u{201c}likely more\u{201d}",
            &mut d.widen_search,
        );
        if d.widen_search {
            let hint = "How much of every value they must have. If this is not enough, 15% and then 30% less, and a rare tablet may lack one and then two modifiers.";
            field(ui, "How weak they may be", hint);
            slider(ui, &mut d.similarity, SIMILARITY, 5, percent);
        }
        switch(ui, "Compare corrupted only with corrupted", "And clean items only with clean ones", &mut d.match_corrupted);
        switch(ui, "Compare 8 modifiers only with 8 modifiers", "For waystones", &mut d.match_eight_mods);
        switch(ui, "Compare the uses that are left", "For tablets: one that is almost used up costs less", &mut d.tablet_uses);

        section(ui, "Ignore small values");
        note(ui, "A property of a waystone below its limit hardly changes the price, so it is left out of the search.", t.faint);
        for prop in &PROPS {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(108.0, 24.0), Sense::hover());
                ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, prop.label, regular(13.5), t.text);
                let value = d.ignore_below.entry(prop.key.into()).or_insert(prop.notable);
                let most = if prop.notable > 50 { *IGNORE_BELOW.end() } else { IGNORE_BELOW.end() / 2 };
                slider(ui, value, *IGNORE_BELOW.start()..=most, 1, percent);
            });
        }

        let mut marked = |title: &str, hint: &str, lines: Vec<(&str, Action)>| {
            if lines.is_empty() {
                return;
            }
            section(ui, title);
            note(ui, hint, t.faint);
            for (text, remove) in lines {
                ui.add_space(6.0);
                ui.horizontal_top(|ui| {
                    if link(ui, "Remove").clicked() {
                        actions.push(remove);
                    }
                    ui.vertical(|ui| note(ui, text, t.text));
                });
            }
        };
        let warnings = state.settings.warn_mods.iter().map(|template| (template.as_str(), Action::ToggleWarning(template.clone())));
        marked(
            "Modifiers to warn about",
            "Marked on the Modifiers tab of a waystone. Removing one takes effect at once.",
            warnings.collect(),
        );
        let ignored = (0..table::stats().len()).map(Measure::Modifier).filter(|measure| !state.settings.compares(*measure));
        marked(
            "Modifiers of tablets left out of the search",
            "Marked on the Modifiers tab of a tablet. Removing one from here takes effect at once.",
            ignored.map(|measure| (measure.label(), Action::ToggleModifier(measure))).collect(),
        );
    }

    fn pricing(&mut self, ui: &mut Ui) {
        let d = &mut self.draft;
        section(ui, "Suggested price");
        field(ui, "Price for", "");
        if let Some(target) = segmented(ui, PriceTarget::ALL, d.price_target, Some(ui.available_width())) {
            d.price_target = target;
        }
        let what = match d.price_target {
            PriceTarget::Quick => "As cheap as the cheapest similar listing",
            PriceTarget::Balanced => "The middle of the cheapest similar listings",
            PriceTarget::Patient => "Closer to the most expensive of the cheapest listings",
        };
        note(ui, what, theme().faint);
        field(ui, "Currency", "Another one is used when the price would not be a whole number in this one");
        choice(ui, "currency", &mut d.price_currency, 260.0);
        field(ui, "Undercut", "Taken off the suggested price");
        slider(ui, &mut d.undercut, UNDERCUT, 1, |v| if v == 0 { "Off".into() } else { percent(v) });

        section(ui, "Which listings decide");
        field(ui, "Sellers to look at", "The cheapest ones, one listing each. More sellers take more requests.");
        slider(ui, &mut d.sample, SAMPLE, 1, |v| v.to_string());
        switch(ui, "Leave out suspiciously cheap listings", "One or two far below the rest are usually mistakes or bait", &mut d.skip_bait);
    }

    fn panel(&mut self, ui: &mut Ui) {
        let d = &mut self.draft;
        section(ui, "Look");
        ui.add_space(4.0);
        theme_cards(ui, &mut d.theme);
        field(ui, "Size", "Applied after saving");
        slider(ui, &mut d.scale, SCALE, 5, percent);
        field(ui, "Opacity", "");
        slider(ui, &mut d.opacity, OPACITY, 5, percent);
        switch(ui, "Compact list", "One line for each item", &mut d.compact);

        section(ui, "Place");
        field(
            ui,
            "Position over the game",
            "Dragging the panel by its title also puts it where you leave it. It moves up and down only when its height is below 100%.",
        );
        choice(ui, "side", &mut d.side, 260.0);
        field(ui, "Height", "Of the game window, but never too low for the details");
        slider(ui, &mut d.height, HEIGHT, 5, percent);

        section(ui, "Prices over the items");
        switch(
            ui,
            "Write prices over the items",
            "Everything you price in the inventory, in the stash or in your shop gets a frame with its price, so that you can list the items one after another.",
            &mut d.price_marks,
        );
        if d.price_marks {
            field(
                ui,
                "Tab with the waystones",
                "If there are no frames, or not over their items, it is another kind of tab or it is in a folder",
            );
            stash_tab(ui, StashTab::ALL, &mut d.stash_tab, &mut d.stash_folder);
            field(ui, "Tab with the tablets", "It may be the same one, unless that is the special tab for waystones");
            let usual: Vec<_> = StashTab::ALL.iter().copied().filter(|(tab, _)| *tab != StashTab::Waystones).collect();
            stash_tab(ui, &usual, &mut d.tablet_tab, &mut d.tablet_folder);
            switch(
                ui,
                "Listed items are in the shop",
                "Items that have a price already may lie in the window of the merchant. Turn this off if you sell from tabs of the stash.",
                &mut d.listed_in_shop,
            );
            field(ui, "Inventory key", "The same as in the game: the prices are hidden together with the inventory, also by Escape");
            self.hotkey_field(ui, INVENTORY_KEY, false);
        } else {
            self.capture = None; // the field is gone
        }

        let d = &mut self.draft;
        section(ui, "Showing and hiding");
        switch(
            ui,
            "Show when an item is added",
            "Otherwise it appears only by its hotkey or when something goes wrong",
            &mut d.open_on_add,
        );
        switch(ui, "Hide together with the game", "When you switch to another program", &mut d.hide_with_game);
        switch(ui, "Start minimized", "", &mut d.start_minimized);
        field(ui, "Hide after", "Unless the cursor is over the panel or prices are still being found");
        slider(ui, &mut d.auto_hide, AUTO_HIDE, 5, |v| if v == 0 { "Never".into() } else { format!("{v} s") });
    }

    fn hotkeys(&mut self, ui: &mut Ui) {
        let t = theme();
        section(ui, "In the game");
        note(ui, "Hotkeys only work while Path of Exile 2 is the active window.", t.faint);
        for (index, (title, hint, optional)) in HOTKEYS.into_iter().enumerate() {
            field(ui, title, hint);
            self.hotkey_field(ui, index, optional);
        }
        ui.add_space(10.0);
        note(ui, "If the first hotkey has Alt or Shift, press it briefly and release all its keys before pressing it again.", t.faint);

        section(ui, "Clipboard");
        switch(
            ui,
            "Put the previous text back",
            "An item is read through the clipboard. This returns the text that was there before; pictures and files are not kept.",
            &mut self.draft.restore_clipboard,
        );
    }

    fn hotkey_field(&mut self, ui: &mut Ui, index: usize, optional: bool) {
        let t = theme();
        let capturing = self.capture == Some(index);
        if capturing {
            self.listen(ui, index);
        }
        let text = self.hotkey(index).clone();
        ui.horizontal(|ui| {
            let (rect, response) = ui.allocate_exact_size(vec2(220.0, 34.0), Sense::click());
            let border = if capturing {
                t.accent
            } else if response.hovered() || response.has_focus() {
                t.faint
            } else {
                t.line
            };
            ui.painter().rect(rect, ROUND, t.inset, stroke(1.0, border), StrokeKind::Inside);
            super::place(ui, rect.min + vec2(8.0, 0.0), rect.size() - vec2(16.0, 0.0), Layout::left_to_right(Align::Center), |ui| {
                if capturing {
                    note(ui, "Press the keys…", t.accent);
                } else if text.is_empty() {
                    note(ui, "Not set", t.faint);
                } else {
                    key_caps(ui, &text);
                }
            });
            if response.on_hover_text("Click and press the new key").clicked() {
                self.capture = (!capturing).then_some(index);
                self.refused = None;
            }
            if optional && !text.is_empty() && !capturing && link(ui, "Remove").clicked() {
                self.hotkey(index).clear();
            }
        });
        if let Some((_, why)) = self.refused.filter(|(at, _)| *at == index) {
            note(ui, why, t.bad);
        }
    }

    /// Waits for a key other than Ctrl, Alt and Shift.
    fn listen(&mut self, ui: &Ui, index: usize) {
        let pressed = ui.input(|input| {
            let modifiers = input.modifiers;
            input.events.iter().find_map(|event| match event {
                Event::Key { key, pressed: true, modifiers, .. } => Some((key.name().to_string(), *modifiers)),
                // These three combinations arrive already translated.
                Event::Copy => Some(("C".into(), modifiers)),
                Event::Cut => Some(("X".into(), modifiers)),
                Event::Paste(_) => Some(("V".into(), modifiers)),
                _ => None,
            })
        });
        let Some((key, held)) = pressed else { return };
        if key == Key::Escape.name() {
            self.capture = None;
            return;
        }
        if index == INVENTORY_KEY {
            let key = key.to_uppercase();
            if key_code(&key).is_some() {
                self.draft.inventory_key = key;
                (self.capture, self.refused) = (None, None);
            } else {
                self.refused = Some((index, "Use a letter, a digit or F1–F24"));
            }
            return;
        }
        let modifiers = [(held.ctrl, "Ctrl+"), (held.alt, "Alt+"), (held.shift, "Shift+")];
        let text = modifiers.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect::<String>() + &key;
        match Hotkey::parse(&text) {
            Ok(hotkey) => {
                *self.hotkey(index) = hotkey.to_string();
                self.capture = None;
                self.refused = None;
            }
            Err(why) => self.refused = Some((index, why)),
        }
    }
}

fn percent(value: i32) -> String {
    format!("{value}%")
}

pub(super) fn section(ui: &mut Ui, title: &str) {
    let t = theme();
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(semibold(13.5)).color(t.accent));
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().hline(rect.x_range(), rect.center().y, stroke(1.0, t.line));
    });
}

fn field(ui: &mut Ui, label: &str, hint: &str) {
    let t = theme();
    ui.add_space(10.0);
    ui.label(RichText::new(label).size(14.0).color(t.text));
    if !hint.is_empty() {
        ui.add_space(-3.0);
        note(ui, hint, t.faint);
    }
}

/// A title with an on/off switch at the end of the line. A click on the title works too.
pub(super) fn switch(ui: &mut Ui, label: &str, hint: &str, on: &mut bool) {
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
        if text.response.interact(Sense::click()).clicked() {
            *on = !*on;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| toggle(ui, on));
    });
}

/// The kind of a tab in the stash, and whether it is in a folder.
fn stash_tab(ui: &mut Ui, kinds: &[(StashTab, &str)], tab: &mut StashTab, in_folder: &mut bool) {
    if let Some(kind) = segmented(ui, kinds, *tab, Some(ui.available_width())) {
        *tab = kind;
    }
    if *tab != StashTab::Off {
        switch(ui, "The tab is in a folder", "Then there are two rows of tabs above it", in_folder);
    }
}

fn text_field(ui: &mut Ui, text: &mut String, example: &str) {
    ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(244.0)
            .hint_text(RichText::new(example).color(theme().faint.gamma_multiply(0.7)))
            .margin(Margin::symmetric(8, 6)),
    );
}

/// Every theme is shown as a small picture of the panel in its own colours.
fn theme_cards(ui: &mut Ui, current: &mut ThemeName) {
    const GAP: f32 = 8.0;
    let count = THEMES.len() as f32;
    let width = (ui.available_width() - GAP * (count - 1.0)) / count;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for t in THEMES {
            let (rect, response) = ui.allocate_exact_size(vec2(width, 78.0), Sense::click());
            let on = *current == t.name;
            let p = ui.painter();
            let border = if on {
                t.accent
            } else if response.hovered() {
                t.faint
            } else {
                t.line
            };
            p.rect(rect, 7, t.background, stroke(if on { 2.0 } else { 1.0 }, border), StrokeKind::Inside);
            for (i, fill) in [t.selected, t.surface].into_iter().enumerate() {
                let row = Rect::from_min_size(rect.min + vec2(9.0, 10.0 + i as f32 * 19.0), vec2(width - 18.0, 15.0));
                p.rect_filled(row, 3, fill);
                p.rect_filled(Rect::from_min_size(row.min + vec2(6.0, 6.0), vec2(row.width() * 0.4, 3.0)), 1, t.dim);
                p.circle_filled(pos2(row.right() - 9.0, row.center().y), 3.5, if i == 0 { t.accent } else { t.good });
            }
            p.text(pos2(rect.left() + 10.0, rect.bottom() - 13.0), Align2::LEFT_CENTER, t.name.label(), semibold(13.0), t.text);
            if on {
                icon(p, Icon::Check, pos2(rect.right() - 15.0, rect.bottom() - 13.0), 5.0, t.accent);
            }
            if response.clicked() {
                *current = t.name;
            }
        }
    });
}
