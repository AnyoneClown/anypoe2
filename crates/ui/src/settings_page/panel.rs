//! The Panel tab: how the panel looks, and the prices over the items in the game.

use super::controls::{field, percent, section, switch};
use super::hotkeys::KeyField;
use super::SettingsPage;
use crate::theme::{semibold, THEMES};
use crate::widgets::{focus_ring, icon, segmented, slider, stroke, Icon};
use eframe::egui::{pos2, vec2, Align2, Rect, Sense, StrokeKind, Ui};
use settings::{Choice, StashTab, ThemeName, OPACITY, SCALE};

impl SettingsPage {
    pub(super) fn panel(&mut self, ui: &mut Ui) {
        let d = &mut self.draft;
        section(ui, "Look");
        ui.add_space(4.0);
        theme_cards(ui, &mut d.theme);
        field(ui, "Size", "Applied after saving");
        slider(ui, &mut d.scale, SCALE, 5, percent);
        field(ui, "Opacity", "");
        slider(ui, &mut d.opacity, OPACITY, 5, percent);
        switch(ui, "Compact list", "One line for each item", &mut d.compact);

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
            self.key_field(ui, KeyField::Inventory);
        } else {
            self.capture = None; // the field is gone
        }
    }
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
            focus_ring(ui, rect, &response);
            if response.clicked() {
                *current = t.name;
            }
        }
    });
}
