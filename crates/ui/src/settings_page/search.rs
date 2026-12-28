//! The Search tab: what to search for, what counts as similar, and the modifiers that were marked.

use super::controls::{field, percent, section, switch, text_field};
use super::SettingsPage;
use crate::theme::{regular, theme};
use crate::widgets::{choice, follow_keyboard, link, note, slider};
use crate::Action;
use app::{is_private_league, State};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{self, vec2, Align2, Key, Response, Sense, Ui};
use item::table;
use item::{Measure, PROPS};
use settings::{IGNORE_BELOW, SIMILARITY};
use std::collections::BTreeSet;

impl SettingsPage {
    pub(super) fn search(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
        let t = theme();
        let d = &mut self.draft;
        section(ui, "What to search");
        field(ui, "League", "");
        const PRIVATE: &str = "Private league…";
        let shown = match (self.private_league, d.league.is_empty()) {
            (true, _) => PRIVATE,
            (_, true) => "Detected automatically",
            _ => &d.league,
        };
        let shown = shown.to_string();
        let list = egui::ComboBox::from_id_salt("league").width(260.0).selected_text(shown).show_ui(ui, |ui| {
            for league in &state.leagues {
                if ui.selectable_label(!self.private_league && d.league == *league, league).clicked() {
                    (d.league, d.league_is_stand_in) = (league.clone(), false);
                    self.private_league = false;
                }
            }
            if state.leagues.is_empty() {
                note(ui, "The list has not loaded yet", t.faint);
            }
            if ui.selectable_label(self.private_league, PRIVATE).clicked() {
                self.private_league = true;
                // The name of a public one would only be in the way, and hide the example.
                if !is_private_league(&d.league) {
                    d.league.clear();
                }
            }
        });
        follow_keyboard(&list.response);
        let mut fields = Vec::new();
        if self.private_league {
            fields.push(text_field(ui, &mut d.league, "Friends (PL12345)"));
            note(ui, "Exactly as it is written on the trade site", t.faint);
        }
        field(ui, "Listings to compare with", "Offline sellers often ask for prices that are long out of date");
        choice(ui, "status", &mut d.listing_status, 260.0);
        field(ui, "Listed within", "");
        choice(ui, "within", &mut d.listed_within, 260.0);
        field(ui, "Your account", "So that your own listings do not affect the price, and for the check of your shop. May be left empty.");
        let account = text_field(ui, &mut d.account, "Name#1234");
        if std::mem::take(&mut self.wants_account) {
            account.request_focus();
            account.scroll_to_me_animation(None, ScrollAnimation::none());
        }
        fields.push(account);

        section(ui, "What counts as similar");
        note(ui, "Yours is compared with items that are not worse in anything that counts.", t.faint);
        switch(
            ui,
            "Accept weaker ones when there are too few",
            "They are cheaper, so the price may then be marked as \u{201c}likely more\u{201d}",
            &mut d.widen_search,
        );
        let hint = if d.widen_search {
            "If too few have this much, 15% and then 30% less is enough. A tablet may first lack the modifiers that only add to its price. The limits on a rare or unique item begin here too."
        } else {
            "The limits on a rare or unique item begin here."
        };
        field(ui, "How much of every value they need", hint);
        slider(ui, &mut d.similarity, SIMILARITY, 5, percent);
        switch(
            ui,
            "Compare corrupted only with corrupted",
            "And clean items only with clean ones. On a rare or unique item you choose it in its popup",
            &mut d.match_corrupted,
        );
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
        let of_tablets = |marked: &BTreeSet<u32>| -> Vec<(&str, Action)> {
            let ids = marked.iter().filter_map(|id| table::stats().iter().position(|stat| stat.ids.contains(id)));
            ids.map(Measure::Modifier).map(|measure| (measure.label(), Action::ForgetModifier(measure))).collect()
        };
        marked(
            "Modifiers of tablets left out of the search",
            "Marked on the Modifiers tab of a tablet. Removing one from here takes effect at once.",
            of_tablets(&state.settings.ignored_mods),
        );
        marked(
            "Modifiers of tablets added to the search",
            "Marked there too, although hardly anybody pays for them. Removing one takes effect at once.",
            of_tablets(&state.settings.wanted_mods),
        );

        // Enter saves, as it does in the form of a regex. If that is not possible yet, the player goes on writing.
        let is_done = |field: &&Response| field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if let Some(field) = fields.iter().find(is_done) {
            match self.problem() {
                None => actions.push(Action::CloseSettings { save: true }),
                Some(_) => field.request_focus(),
            }
        }
    }
}
