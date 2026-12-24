//! The line on top: the league, the rate of the Divine Orb, and the buttons of the window.

use super::theme::{regular, semibold, theme};
use super::widgets::{elided, icon_button, logo, put, Icon};
use super::{orbs, Action, TITLE_HEIGHT};
use app::State;
use eframe::egui::{pos2, vec2, Align, Align2, Layout, Rect, Sense, Ui, UiBuilder};

/// What is below the title.
#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    List,
    Shop,
    Regexes,
    /// One of them is being written, and the settings would take its place.
    RegexForm,
    Maps,
    Settings,
}

pub fn title_bar(ui: &mut Ui, state: &State, page: Page, actions: &mut Vec<Action>) {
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
        // The league needs the rest.
        let size = vec2(29.0, TITLE_HEIGHT);
        let hint = match page {
            Page::Settings => "Close the settings without saving",
            Page::RegexForm => "Close the form without saving",
            Page::Shop | Page::Regexes | Page::Maps => "Back to the list",
            Page::List => "Close the program",
        };
        if icon_button(ui, Icon::Close, size, hint).clicked() {
            actions.push(match page {
                Page::Settings => Action::CloseSettings { save: false },
                Page::Shop => Action::CloseShop,
                Page::Regexes => Action::CloseRegexes,
                Page::RegexForm => Action::CloseRegexForm,
                Page::Maps => Action::CloseMaps,
                Page::List => Action::CloseProgram,
            });
        }
        let hint = format!("Minimize ({} brings the panel back)", state.settings.hotkey_toggle);
        if icon_button(ui, Icon::Minimize, size, &hint).clicked() {
            actions.push(Action::Minimize);
        }
        if !matches!(page, Page::Settings | Page::RegexForm) && icon_button(ui, Icon::Settings, size, "Settings").clicked() {
            actions.push(Action::OpenSettings);
        }
        let hint = "My maps: how long they take, and how the experience grows";
        if page == Page::List && icon_button(ui, Icon::Clock, size, hint).clicked() {
            actions.push(Action::OpenMaps);
        }
        if page == Page::List && icon_button(ui, Icon::Shop, size, "My shop: what I sell and what I have sold").clicked() {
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
        // Without the names of the currencies: the pictures tell them, and the league needs the room.
        let amount = |right: f32, number: &str, currency: &str| {
            const ORB: f32 = 19.0;
            orbs::orb(painter, pos2(right - ORB / 2.0, y), ORB, currency);
            painter.text(pos2(right - ORB - 3.0, y), Align2::RIGHT_CENTER, number, semibold(13.0), t.dim)
        };
        let end = amount(right - 10.0 - spare, &rate, "exalted");
        let equals = painter.text(pos2(end.left() - 6.0, y), Align2::RIGHT_CENTER, "=", regular(13.0), t.faint);
        let start = amount(equals.left() - 6.0, "1", "divine");
        let place = Rect::from_x_y_ranges(start.left()..=right - 10.0, start.y_range());
        right = start.left();
        ui.interact(place, ui.id().with("rate"), Sense::hover()).on_hover_text(format!(
            "1 Divine Orb is worth {rate} Exalted Orbs: what players paid for it on the currency exchange in the last full hour"
        ));
    }
    let painter = ui.painter();
    logo(painter, pos2(bar.left() + 20.0, y), 10.0);
    let league = if state.settings.league.is_empty() { "Waystone Pricer" } else { &state.settings.league };
    let galley = elided(painter, league, semibold(14.0), t.text, right - bar.left() - 46.0);
    let cut = galley.elided;
    let name = put(painter, pos2(bar.left() + 36.0, y), Align2::LEFT_CENTER, galley);
    if cut {
        ui.interact(name, ui.id().with("league"), Sense::hover()).on_hover_text(league);
    }
}
