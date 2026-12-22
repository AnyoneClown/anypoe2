//! The list of waystones and tablets and what stands above it.

use super::theme::{rarity_color, regular, semibold, tablet_color, theme};
use super::widgets::{confidence_bars, elided, icon, key_caps, logo, note, pieces, price, put, stroke, tablet_tile, Icon, ROUND};
use super::{format, orbs, Action, SIDE};
use crate::app::{plural, Entry, State, Status};
use crate::item::{table, Group, Item, Kind, Measure, PROPS};
use crate::pricing::Confidence;
use crate::settings::Settings;
use eframe::egui::{
    pos2, vec2, Align, Align2, Color32, Frame, Layout, Margin, Pos2, Rect, Response, RichText, ScrollArea, Sense, StrokeKind, Ui, Vec2,
};
use std::collections::BTreeSet;

const ROW_HEIGHT: f32 = 54.0;
const COMPACT_HEIGHT: f32 = 32.0;

/// What there is in the list, by pictures. A click leaves only one kind in it.
pub fn group_filter(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let groups = state.groups();
    let chosen = state.group();
    let chips: Vec<(Option<Group>, usize)> =
        std::iter::once((None, state.entries.len())).chain(groups.into_iter().map(|(group, count)| (Some(group), count))).collect();
    Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 10, bottom: 0 }).show(ui, |ui| {
        const GAP: f32 = 4.0;
        let count = chips.len() as f32;
        let width = ((ui.available_width() - GAP * (count - 1.0)) / count).min(62.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        for (i, (group, count)) in chips.into_iter().enumerate() {
            let rect = Rect::from_min_size(row.min + vec2((width + GAP) * i as f32, 0.0), vec2(width, row.height()));
            let response = ui.interact(rect, ui.id().with(("group", group)), Sense::click());
            let on = group == chosen;
            let (fill, border, ink) = match (on, response.hovered()) {
                (true, _) => (t.selected, t.accent.gamma_multiply(0.75), t.text),
                (false, true) => (t.hover, t.line, t.text),
                (false, false) => (t.inset, t.line, t.dim),
            };
            let p = ui.painter();
            p.rect(rect, ROUND, fill, stroke(1.0, border), StrokeKind::Inside);
            let sign = pos2(rect.left() + rect.width() / 2.0 - 9.0, rect.center().y);
            let number = pos2(rect.left() + rect.width() / 2.0 + 14.0, rect.center().y);
            let hint = match group {
                None => {
                    p.text(sign, Align2::CENTER_CENTER, "All", regular(12.5), ink);
                    "Everything in the list".to_string()
                }
                Some(Group::Waystones) => {
                    logo(p, sign, 10.0);
                    plural(count, "waystone")
                }
                Some(Group::Tablets(base)) => {
                    // The pictures are dark and look alike when they are small.
                    let line =
                        Rect::from_min_max(pos2(rect.left() + 8.0, rect.bottom() - 4.0), pos2(rect.right() - 8.0, rect.bottom() - 2.0));
                    p.rect_filled(line, 1, tablet_color(base).gamma_multiply(if on { 1.0 } else { 0.65 }));
                    orbs::tablet(p, sign - vec2(0.0, 1.5), 27.0, base, base, 1.0);
                    plural(count, base)
                }
            };
            p.text(number, Align2::CENTER_CENTER, count.to_string(), semibold(13.0), ink);
            if response.on_hover_text(hint).clicked() {
                actions.push(Action::ShowGroup(group.filter(|_| !on)));
            }
        }
    });
}

/// Chips that turn the properties on and off for every search.
pub fn property_filter(ui: &mut Ui, settings: &Settings, actions: &mut Vec<Action>) {
    let t = theme();
    Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 10, bottom: 8 }).show(ui, |ui| {
        const GAP: f32 = 5.0;
        let width = ui.available_width();
        let font = || regular(12.0);
        let galleys: Vec<_> = PROPS.iter().map(|p| ui.painter().layout_no_wrap(p.label.into(), font(), Color32::PLACEHOLDER)).collect();
        let text: f32 = galleys.iter().map(|g| g.size().x).sum();
        let count = PROPS.len() as f32;
        // Exactly as wide as the list below.
        let padding = ((width - text - GAP * (count - 1.0)) / count / 2.0).max(4.0);
        let (row, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        let mut x = row.left();
        for (prop, galley) in PROPS.iter().zip(galleys) {
            let rect = Rect::from_min_size(pos2(x, row.top()), vec2(galley.size().x + padding * 2.0, row.height()));
            x = rect.right() + GAP;
            let response = ui.interact(rect, ui.id().with(prop.key), Sense::click());
            let on = settings.is_on(prop.key);
            let (fill, border, ink) = match (on, response.hovered()) {
                (true, _) => (t.selected, t.accent.gamma_multiply(0.75), t.text),
                (false, true) => (t.hover, t.line, t.text),
                (false, false) => (t.inset, t.line, t.faint),
            };
            ui.painter().rect(rect, ROUND, fill, stroke(1.0, border), StrokeKind::Inside);
            let pos = rect.center() - galley.size() / 2.0;
            ui.painter().galley_with_override_text_color(pos, galley, ink);
            let hint = format!(
                "Compare by {}: {}.\nIgnored on waystones that have less than {}% of it.",
                prop.label,
                if on { "on" } else { "off" },
                settings.notable(prop)
            );
            if response.on_hover_text(hint).clicked() {
                actions.push(Action::ToggleProperty(prop.key));
            }
        }
    });
}

pub fn empty(ui: &mut Ui, state: &State) {
    let t = theme();
    let height = ui.available_height();
    ui.vertical_centered(|ui| {
        ui.add_space((height * 0.5 - 170.0).max(12.0));
        let (rect, _) = ui.allocate_exact_size(vec2(420.0_f32.min(ui.available_width()), 100.0), Sense::hover());
        let p = ui.painter();
        for (r, alpha) in [(54.0, 0.05), (42.0, 0.07)] {
            p.circle_filled(rect.center(), r, t.accent.gamma_multiply(alpha));
        }
        logo(p, rect.center(), 34.0);
        // Everything the program knows: a waystone, and the tablets going away on both sides of it.
        for (i, tablet) in table::types().iter().enumerate() {
            let step = (i / 2) as f32;
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let center = rect.center() + vec2(side * (70.0 + step * (41.0 - step * 2.0)), step * 3.0);
            orbs::tablet(p, center, 44.0 - step * 6.0, tablet.name(), tablet.name(), 1.0 - step * 0.2);
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Nothing to price yet").font(semibold(20.0)).color(t.text));
        ui.add_space(2.0);
        note(ui, "One press adds one waystone or one tablet.", t.dim);
        ui.add_space(18.0);
        for (hotkey, what) in
            [(&state.settings.hotkey_add, "price the item under the cursor"), (&state.settings.hotkey_toggle, "show or hide this panel")]
        {
            ui.allocate_ui_with_layout(vec2(380.0, 30.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(vec2(380.0, 30.0));
                ui.allocate_ui_with_layout(vec2(140.0, 30.0), Layout::right_to_left(Align::Center), |ui| {
                    ui.set_min_width(140.0);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        // The keys end where the descriptions begin.
                        let width = hotkey.split('+').map(|k| (k.trim().len() as f32 * 7.5 + 14.0).max(24.0) + 17.0).sum::<f32>() - 17.0;
                        ui.add_space((ui.available_width() - width).max(0.0));
                        key_caps(ui, hotkey);
                    });
                });
                ui.add_space(4.0);
                ui.label(RichText::new(what).size(13.5).color(t.dim));
            });
        }
        ui.add_space(20.0);
        let (color, text) =
            if state.game_found { (t.good, "Path of Exile 2 is running") } else { (t.faint, "Waiting for Path of Exile 2") };
        let galley = ui.painter().layout_no_wrap(text.into(), regular(12.5), t.dim);
        let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(16.0, 4.0), Sense::hover());
        ui.painter().circle_filled(rect.left_center() + vec2(4.0, 0.0), 3.5, color);
        put(ui.painter(), rect.right_center(), Align2::RIGHT_CENTER, galley);
    });
}

pub fn list(ui: &mut Ui, state: &State, scroll_to: Option<u64>, actions: &mut Vec<Action>) {
    ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = if state.settings.compact { 2.0 } else { 4.0 };
        for entry in state.shown() {
            // The id belongs to the item, not to the place: the list may change under the mouse.
            let response = ui.push_id(entry.id, |ui| row(ui, entry, state)).inner;
            if scroll_to == Some(entry.id) {
                response.scroll_to_me(None);
            }
            if response.clicked() {
                let selected = state.selected == Some(entry.id);
                actions.push(Action::Select((!selected).then_some(entry.id)));
            }
            if response.middle_clicked() {
                actions.push(Action::Remove(entry.id));
            }
        }
        ui.add_space(4.0);
    });
}

fn row(ui: &mut Ui, entry: &Entry, state: &State) -> Response {
    let t = theme();
    let compact = state.settings.compact;
    let height = if compact { COMPACT_HEIGHT } else { ROW_HEIGHT };
    let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if !ui.is_rect_visible(full) {
        return response;
    }
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    let selected = state.selected == Some(entry.id);
    let fill = if selected {
        t.selected
    } else if response.hovered() {
        t.hover
    } else {
        t.surface
    };
    let p = ui.painter();
    p.rect_filled(rect, ROUND, fill);
    if selected || response.has_focus() {
        p.rect_stroke(rect, ROUND, stroke(1.0, t.accent.gamma_multiply(0.8)), StrokeKind::Inside);
    }
    let item = &entry.item;
    let rarity = rarity_color(item.rarity);
    let bar = Rect::from_min_size(rect.min + vec2(5.0, 7.0), vec2(3.0, rect.height() - 14.0));
    p.rect_filled(bar, 1, rarity.gamma_multiply(0.85));

    let badge = Rect::from_center_size(pos2(rect.left() + 33.0, rect.center().y), vec2(36.0, 22.0));
    match &item.kind {
        Kind::Waystone(stone) => {
            p.rect_filled(badge, 4, t.inset);
            p.text(badge.center(), Align2::CENTER_CENTER, format!("T{}", stone.tier), semibold(13.0), t.text);
        }
        Kind::Tablet(tablet) => {
            tablet_tile(p, Rect::from_center_size(badge.center(), Vec2::splat(if compact { 28.0 } else { 40.0 })), tablet)
        }
    }

    let right = rect.right() - 12.0;
    let (price_left, below_left) = price_column(ui, entry, state, rect.with_max_x(right), compact);

    let left = badge.right() + 10.0;
    let mut right = price_left - 12.0;
    let dangers = dangers(item, &state.settings.warn_mods);
    if !dangers.is_empty() {
        let center = if compact { pos2(right - 5.0, rect.center().y) } else { pos2(left + 5.0, rect.bottom() - 16.5) };
        icon(ui.painter(), Icon::Warning, center, 5.5, t.bad);
        // Senses only hovering, so clicks still go to the row.
        ui.interact(Rect::from_center_size(center, vec2(18.0, 18.0)), response.id.with("dangers"), Sense::hover()).on_hover_ui(|ui| {
            for line in &dangers {
                note(ui, *line, t.bad);
            }
        });
        if compact {
            right -= 18.0;
        }
    }
    let p = ui.painter();
    let name = elided(p, item.title(), semibold(14.5), rarity, right - left);
    if compact {
        let name = put(p, pos2(left, rect.center().y), Align2::LEFT_CENTER, name);
        // Many tablets have the same name, unlike waystones.
        if item.tablet().is_some() {
            stats(ui, item, pos2(name.right() + 10.0, name.bottom() - 1.0), right - name.right() - 10.0);
        }
        return response;
    }
    put(p, pos2(left, rect.top() + 8.0), Align2::LEFT_TOP, name);
    let indent = if dangers.is_empty() { 0.0 } else { 15.0 };
    stats(ui, item, pos2(left + indent, rect.bottom() - 9.0), below_left - 12.0 - left - indent);
    response
}

/// Returns the left edges of the upper and the lower line.
fn price_column(ui: &Ui, entry: &Entry, state: &State, area: Rect, compact: bool) -> (f32, f32) {
    let t = theme();
    let p = ui.painter();
    let (right, middle) = (area.right(), area.center().y);
    let say = |text: &str, color: Color32| {
        let left = p.text(pos2(right, middle), Align2::RIGHT_CENTER, text, regular(13.0), color).left();
        (left, left)
    };
    let priced = entry.result.as_ref().and_then(|r| Some((r, r.estimate.price.as_ref()?)));
    let Some((result, suggested)) = priced else {
        return match &entry.status {
            Status::Pending => say("Queued", t.faint),
            Status::Working => say("Searching…", t.dim),
            Status::Failed(_) => say("Failed", t.bad),
            Status::Done => say("No similar listings", t.dim),
        };
    };
    // An outdated price is dimmed until it is found again.
    let fresh = entry.status == Status::Done && !entry.is_outdated();
    let ink = if fresh { t.text } else { t.faint };
    let y = if compact { middle } else { area.top() + 19.0 };
    // One line has no place for the words "Likely more".
    let sign = if compact && result.estimate.from_weaker { "~" } else { "" };
    let amount = format!("{sign}{}", suggested.amount);
    let main = price(p, pos2(right, y), Align2::RIGHT_CENTER, 17.0, &amount, &suggested.currency, ink);
    confidence_bars(
        p,
        pos2(main.left() - 21.0, main.center().y + 5.0),
        10.0,
        if fresh { result.estimate.confidence } else { Confidence::None },
    );
    let left = main.left() - 21.0;
    if compact {
        return (left, left);
    }
    let (text, color) = match &entry.status {
        Status::Failed(_) => ("Could not refresh".into(), t.bad),
        Status::Pending | Status::Working => ("Updating…".into(), t.dim),
        Status::Done if !fresh => ("Outdated".into(), t.warn),
        // This is the price of weaker ones.
        Status::Done if result.estimate.from_weaker => ("Likely more".into(), t.warn),
        Status::Done => (format::range(suggested.low, suggested.high, state.rates.as_ref()), t.faint),
    };
    let below = p.text(pos2(right, area.bottom() - 9.0), Align2::RIGHT_BOTTOM, text, regular(12.0), color);
    (left, below.left())
}

fn stats(ui: &Ui, item: &Item, left_bottom: Pos2, width: f32) {
    let t = theme();
    let p = ui.painter();
    let values: Vec<(String, String)> = item
        .measures()
        .into_iter()
        .filter_map(|(measure, value)| match measure {
            Measure::Property(_) if value == 0 => None,
            Measure::Property(_) => Some((format!("{} ", measure.code()), format!("{value}  "))),
            Measure::Uses => Some((String::new(), format!("{}  ", plural(value.max(0) as usize, "use")))),
            Measure::Modifier(_) if measure.is_flag() => Some((format!("{}  ", measure.label()), String::new())),
            Measure::Modifier(_) => Some((format!("{} ", measure.label()), format!("{}  ", format::measure(measure, value)))),
        })
        .collect();
    let mut parts: Vec<(&str, Color32)> = Vec::new();
    if item.unidentified {
        parts.push(("Unidentified  ", t.warn));
    }
    for (label, value) in &values {
        parts.push((label, t.faint));
        parts.push((value, t.dim));
    }
    if item.corrupted {
        parts.push(("Corrupted", t.bad));
    }
    if parts.is_empty() {
        parts.push(("No bonuses", t.faint));
    }
    put(p, left_bottom, Align2::LEFT_BOTTOM, pieces(p, regular(12.0), &parts, width));
}

/// The modifiers of the item that the player wants to be warned about.
fn dangers<'a>(item: &'a Item, warn_mods: &BTreeSet<String>) -> Vec<&'a str> {
    item.mod_lines.iter().filter(|m| warn_mods.contains(&m.template)).map(|m| m.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stone(name: &str, tier: i32) -> String {
        format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier {tier})\n--------\nPack Size: +20%\n--------\n{{ Prefix Modifier }}\nMonsters are {tier}% Armoured\n")
    }

    #[test]
    fn a_warning_covers_every_roll_of_the_modifier() {
        let mut state = State::default();
        state.add(&stone("A", 14));
        let warn = BTreeSet::from(["Monsters are #% Armoured".to_string()]);
        assert_eq!(dangers(&state.entries[0].item, &warn), ["Monsters are 14% Armoured"]);
        assert!(dangers(&state.entries[0].item, &BTreeSet::new()).is_empty());
    }
}
