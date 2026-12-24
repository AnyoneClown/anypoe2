//! The Pricing tab: how the listings found become the suggested price.

use super::controls::{field, percent, section, switch};
use super::SettingsPage;
use crate::theme::theme;
use crate::widgets::{choice, note, segmented, slider};
use eframe::egui::Ui;
use settings::{Choice, PriceTarget, SAMPLE, UNDERCUT};

impl SettingsPage {
    pub(super) fn pricing(&mut self, ui: &mut Ui) {
        let d = &mut self.draft;
        section(ui, "Suggested price");
        field(ui, "Price for", "");
        if let Some(target) = segmented(ui, PriceTarget::ALL, d.price_target, Some(ui.available_width())) {
            d.price_target = target;
        }
        let what = match d.price_target {
            PriceTarget::Quick => "As cheap as the cheapest similar listing, or a little cheaper",
            PriceTarget::Balanced => "The middle of the cheapest listings, or just below unsold ones",
            PriceTarget::Patient => "Close to the dearest of the cheapest, or just below unsold ones",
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
}
