//! The selected item: the suggested price, what it was compared with, and its modifiers.
//!
//! Here are the name on top, the two tabs, and the limits while they are being edited. Every part below
//! the name has its own file.

mod card;
mod gear;
mod listings;
mod modifiers;
mod offers;
mod rows;
mod stack;
mod tiles;

use super::theme::{rarity_color, regular, semibold, theme};
use super::widgets::{button, elided, good_tile, icon_button, link, note, pieces, put, segmented_with, tablet_tile, Icon, Tone};
use super::{place, Action, SIDE};
use app::{plural, Entry, State};
use card::{about_search, summary, waiting};
use eframe::egui::{pos2, vec2, Align, Align2, Color32, Layout, Rect, ScrollArea, Sense, Ui, Vec2};
use item::{Item, Kind, Limits, Rarity};
use listings::{listings, HEAD, ROW};
use modifiers::modifiers;
use pricing::PriceResult;
use std::collections::BTreeMap;
use tiles::{places, tiles_height, Tile};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Tab {
    #[default]
    Listings,
    Modifiers,
}

#[derive(Default)]
pub(super) struct Details {
    pub(super) tab: Tab,
    /// Search limits being edited, and what they started from: the item and its conditions.
    draft: Option<(u64, Limits, Limits)>,
    /// The same for every rare item. To choose is the work of the player, so it stays when they look at another one.
    choices: BTreeMap<u64, gear::Draft>,
    view: gear::View,
    /// Somebody is typing a number into the popup, so the panel needs the keyboard.
    pub(super) typing: bool,
}

/// The name of the item and what is said about it, or the picture of a tablet beside them.
const HEADER: f32 = 46.0;
/// The line with the two tabs.
const TABS: f32 = 28.0;
/// With room for fewer listings than this, the limits and the tabs scroll together with them.
const LEAST_ROWS: f32 = 3.0;

impl Details {
    /// The same for every item, with a price or without, so that nothing moves when the price comes.
    pub(super) fn height(window: f32) -> f32 {
        ((window - crate::tabs::HEIGHT) * 0.55).clamp(250.0, 470.0).round()
    }

    pub(super) fn show(&mut self, ui: &mut Ui, entry: &Entry, state: &State, actions: &mut Vec<Action>) {
        let is_for_sale = state.is_for_sale(entry.id);
        header(ui, entry, is_for_sale, actions);
        let Some(result) = &entry.result else { return waiting(ui, entry, is_for_sale, actions) };
        if let Some((_, stack)) = &result.stack {
            return stack::exchanged(ui, entry, result, stack, state, actions);
        }
        summary(ui, entry, result, state, actions);

        // The name and the price stay where they are. Below them only the table scrolls, but a low panel has hardly any room
        // for it, and there all of it scrolls together.
        let (room, gap) = (ui.available_height(), ui.spacing().item_spacing.y);
        let above_tabs = tiles_height(&entry.item).map_or(0.0, |tiles| tiles + gap);
        if room >= above_tabs + TABS + gap + HEAD + LEAST_ROWS * ROW {
            return self.compared(ui, entry, result, state, false, actions);
        }
        let inside = ui.available_rect_before_wrap();
        // Up to the edge of the panel, or the bar would lie on the tiles and take their clicks.
        place(ui, inside.min, inside.size() + vec2(SIDE as f32, 0.0), Layout::top_down(Align::Min), |ui| {
            let area = ScrollArea::vertical().id_salt(("details", entry.id)).auto_shrink([false; 2]).min_scrolled_height(0.0);
            area.show(ui, |ui| {
                ui.set_max_width(inside.width());
                // However little there is on the other tab, the tabs stay under the mouse.
                ui.set_min_height(above_tabs + room);
                self.compared(ui, entry, result, state, true, actions);
            });
        });
    }

    /// The limits, and what the item was compared with. `scrolls`: with everything in it, so nothing has to by itself.
    fn compared(&mut self, ui: &mut Ui, entry: &Entry, result: &PriceResult, state: &State, scrolls: bool, actions: &mut Vec<Action>) {
        let changed = self.limits(ui, entry, result);
        ui.horizontal(|ui| {
            let found = result.estimate.comparables.len();
            let (listings, modifiers) = (format!("Listings {found}"), format!("Modifiers {}", entry.item.mod_lines.len()));
            let options = [(Tab::Listings, listings.as_str()), (Tab::Modifiers, modifiers.as_str())];
            // The next answer may bring more or fewer of them, and no digit is wider than a 4.
            if let Some(tab) = segmented_with(ui, &options, self.tab, None, "Listings 444") {
                self.tab = tab;
            }
            // This place is always here, so changing a limit moves nothing.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let is_changed = changed.is_some();
                if let Some(limits) = changed {
                    if button(ui, Some(Icon::Refresh), "Search again", Tone::Accent, !entry.is_queued()).clicked() {
                        actions.push(Action::Search(entry.id, Some(limits)));
                    }
                    if link(ui, "Reset").clicked() {
                        self.draft = None;
                    }
                } else if entry.custom.is_some()
                    && link(ui, "Automatic limits").on_hover_text("Search with the usual limits again").clicked()
                {
                    actions.push(Action::Search(entry.id, None));
                }
                // The note begins at the same place whatever is on the right.
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| match self.tab {
                    _ if is_changed && result.spec.missing > 0 => {
                        let hint = "Now some of them may be missing. In a search with your own limits all of these are needed, \
                                    so turn off those that are not.";
                        note(ui, "All needed", theme().warn).on_hover_text(hint);
                    }
                    Tab::Listings if !is_changed => about_search(ui, entry, result),
                    _ => {}
                });
            });
        });
        match self.tab {
            Tab::Listings => listings(ui, entry, result, state, scrolls),
            Tab::Modifiers => modifiers(ui, entry, &state.settings, scrolls, actions),
        }
    }

    /// Tiles with everything that matters: what the item has, and what a listing must have to be
    /// compared with it. Returns the limits if they are no longer those of the search.
    fn limits(&mut self, ui: &mut Ui, entry: &Entry, result: &PriceResult) -> Option<Limits> {
        let item = &entry.item;
        let current = &result.spec.limits;
        let mut limits = match self.draft.take() {
            Some((id, started, draft)) if id == entry.id && started == *current => draft,
            _ => current.clone(),
        };
        let measures = item.measures();
        if let Some(height) = tiles_height(item) {
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            for ((measure, own), rect) in measures.iter().zip(places(area, &measures)) {
                let now = limits.iter().position(|(m, _)| m == measure);
                let was = current.iter().find(|(m, _)| m == measure).map(|(_, limit)| *limit);
                let missing = if result.spec.extras.contains(measure) { result.spec.missing } else { 0 };
                let tile = Tile { item, measure: *measure, own: *own, limit: now.map(|i| limits[i].1), was, missing };
                match (tile.show(ui, rect), now) {
                    (Some(limit), Some(i)) => limits[i].1 = limit,
                    (Some(limit), None) => limits.push((*measure, limit)),
                    (None, Some(i)) => drop(limits.remove(i)),
                    (None, None) => {}
                }
            }
            limits.sort_unstable();
        }

        if limits == *current {
            return None;
        }
        self.draft = Some((entry.id, current.clone(), limits.clone()));
        Some(limits)
    }
}

fn header(ui: &mut Ui, entry: &Entry, is_for_sale: bool, actions: &mut Vec<Action>) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
    let mut left = area.left();
    let tile = Rect::from_min_size(area.min, Vec2::splat(HEADER));
    match &entry.item.kind {
        Kind::Waystone(_) | Kind::Gear(_) => {}
        Kind::Tablet(tablet) => tablet_tile(ui.painter(), tile, tablet),
        Kind::Good(_) | Kind::Piece(_) => good_tile(ui.painter(), tile, &entry.item),
    }
    if entry.item.waystone().is_none() && entry.item.gear().is_none() {
        left += HEADER + 10.0;
    }
    place(ui, pos2(left, area.top()), vec2(area.right() - left, HEADER), Layout::top_down(Align::Min), |ui| {
        title(ui, entry, is_for_sale, actions)
    });
}

/// The same as pieces of one line.
fn with_dots(parts: &[(String, Color32)]) -> Vec<(&str, Color32)> {
    let mut line = Vec::new();
    for (text, color) in parts {
        if !line.is_empty() {
            line.push(("  ·  ", theme().faint));
        }
        line.push((text.as_str(), *color));
    }
    line
}

/// What is said about an item below its name.
fn facts(item: &Item) -> Vec<(String, Color32)> {
    let t = theme();
    let mut parts = Vec::new();
    match &item.kind {
        Kind::Waystone(stone) => parts.push((format!("Tier {}", stone.tier), t.dim)),
        Kind::Tablet(tablet) if !item.name.contains(tablet.title) => parts.push((tablet.title.into(), t.dim)),
        Kind::Tablet(_) => {}
        Kind::Gear(gear) if item.name != gear.base => parts.push((gear.base.clone(), t.dim)),
        Kind::Gear(_) => {}
        // The card below tells it together with the price.
        Kind::Good(_) => {}
        Kind::Piece(_) => parts.push(("Sold only on the trade site".into(), t.dim)),
    }
    if let Some(mods) = item.mods {
        parts.push((plural(mods as usize, "modifier"), t.dim));
    }
    if let Some(revives) = item.waystone().and_then(|stone| stone.revives) {
        parts.push((plural(revives.max(0) as usize, "revive"), t.dim));
    }
    if item.corrupted {
        parts.push(("Corrupted".into(), t.bad));
    }
    if item.unidentified {
        parts.push(("Unidentified".into(), t.warn));
    } else if item.rarity == Rarity::Unique && item.tablet().is_some_and(|tablet| tablet.unique.is_none()) {
        parts.push(("Compared with other unique ones".into(), t.warn));
    }
    if let Some(note) = &item.note {
        parts.push((format!("Listed for {}", note.trim_start_matches("~b/o ").trim_start_matches("~price ")), t.dim));
    }
    parts
}

fn title(ui: &mut Ui, entry: &Entry, is_for_sale: bool, actions: &mut Vec<Action>) {
    let item = &entry.item;
    let parts = facts(item);
    if parts.is_empty() {
        ui.add_space(10.0); // the name alone stands in the middle of the picture
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let buttons = if is_for_sale { 28.0 } else { 56.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - buttons, 24.0), Sense::hover());
        let name = elided(ui.painter(), &item.name, semibold(16.0), rarity_color(item.rarity), rect.width() - 8.0);
        let cut = name.elided;
        put(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, name);
        if cut {
            ui.interact(rect, ui.scope_id().with("name"), Sense::hover()).on_hover_text(&item.name);
        }
        // What is for sale leaves the shop only in the game.
        if !is_for_sale && icon_button(ui, Icon::Trash, vec2(26.0, 24.0), "Remove from the list (or middle-click its row)").clicked() {
            actions.push(Action::Remove(entry.id));
        }
        if icon_button(ui, Icon::Hide, vec2(26.0, 24.0), "Close the details (or click the row again)").clicked() {
            actions.push(Action::CloseDetails);
        }
    });
    if parts.is_empty() {
        return;
    }
    let line = with_dots(&parts);
    // One line whatever is said, or the price below would move.
    let galley = pieces(ui.painter(), regular(12.5), &line, ui.available_width());
    let cut = galley.elided;
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    put(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, galley);
    if cut {
        response.on_hover_text(line.iter().map(|(text, _)| *text).collect::<String>());
    }
}
