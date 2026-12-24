//! The line on top: the league, the rate of the Divine Orb, and the buttons of the window.

use super::theme::{regular, semibold, theme};
use super::widgets::{elided, icon_button, logo, price, put, Icon};
use super::{Action, TITLE_HEIGHT};
use app::State;
use eframe::egui::{pos2, vec2, Align, Align2, Layout, Sense, Ui, UiBuilder};

pub fn title_bar(ui: &mut Ui, state: &State, in_settings: bool, in_shop: bool, actions: &mut Vec<Action>) {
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
        let hint = match (in_settings, in_shop) {
            (true, _) => "Close the settings without saving",
            (_, true) => "Back to the list",
            _ => "Close the program",
        };
        if icon_button(ui, Icon::Close, size, hint).clicked() {
            actions.push(match (in_settings, in_shop) {
                (true, _) => Action::CloseSettings { save: false },
                (_, true) => Action::CloseShop,
                _ => Action::CloseProgram,
            });
        }
        let hint = format!("Minimize ({} brings the panel back)", state.settings.hotkey_toggle);
        if icon_button(ui, Icon::Minimize, size, &hint).clicked() {
            actions.push(Action::Minimize);
        }
        if !in_settings && icon_button(ui, Icon::Settings, size, "Settings").clicked() {
            actions.push(Action::OpenSettings);
        }
        if !in_settings && !in_shop && icon_button(ui, Icon::Shop, size, "My shop: what I sell and what I have sold").clicked() {
            actions.push(Action::OpenShop);
        }
        right = ui.min_rect().left();
    });

    let y = bar.center().y;
    let painter = ui.painter();
    if let Some(divine) = state.rates.as_ref().and_then(|r| r.get("divine")) {
        let rate = format!("{divine:.0}");
        // The number of the next hour may be narrower or wider, and it must not move what is before it.
        let width = |text: &str| painter.layout_no_wrap(text.into(), semibold(13.0), t.dim).size().x;
        let spare = (width("000") - width(&rate)).max(0.0);
        let end = price(painter, pos2(right - 10.0 - spare, y), Align2::RIGHT_CENTER, 13.0, &rate, "exalted", t.dim);
        let equals = painter.text(pos2(end.left() - 6.0, y), Align2::RIGHT_CENTER, "=", regular(13.0), t.faint);
        let start = price(painter, pos2(equals.left() - 6.0, y), Align2::RIGHT_CENTER, 13.0, "1", "divine", t.dim);
        right = start.left();
        ui.interact(start.union(end), ui.id().with("rate"), Sense::hover())
            .on_hover_text("What players paid for a Divine Orb on the currency exchange in the last full hour");
    }
    let painter = ui.painter();
    logo(painter, pos2(bar.left() + 20.0, y), 10.0);
    let league = if state.settings.league.is_empty() { "Waystone Pricer" } else { &state.settings.league };
    let galley = elided(painter, league, semibold(14.0), t.text, right - bar.left() - 50.0);
    put(painter, pos2(bar.left() + 36.0, y), Align2::LEFT_CENTER, galley);
}
