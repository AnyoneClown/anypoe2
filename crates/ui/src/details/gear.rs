//! The popup of something to wear or to hold. It takes the whole panel, so that everything the item has is seen at once: the
//! player chooses what a similar one must have, and below it is what such ones cost.

use super::card::{about_search, card, card_buttons, is_fresh, state_line, strip, waiting, CARD};
use super::choice::{chips, lines, Choice, CHIP};
use super::listings::listings;
use super::{facts, with_dots, Details};
use crate::theme::{rarity_color, regular, semibold, theme};
use crate::widgets::{button, elided, gear_tile, link, pieces, price, put, Icon, Tone};
use crate::{footer, format, place, Action, SIDE};
use app::{Entry, State};
use eframe::egui::{self, pos2, vec2, Align, Align2, Frame, Layout, Margin, Rect, ScrollArea, Sense, Ui, Vec2};
use item::gear::{Gear, Own, Trait};
use item::{Item, Limits, Measure};
use pricing::{usual_limit, PriceResult};
use settings::Settings;
use trade::MOST_COUNTED;

/// Between the parts of the page.
const SPACE: f32 = 8.0;
/// The place of the picture. Most things are higher than they are wide.
const PICTURE: Vec2 = vec2(64.0, 82.0);
/// However many modifiers there are, the head of the table and four listings are in sight.
const TABLE: f32 = 120.0;

/// What the player has chosen on an item and not searched for yet.
pub(super) struct Draft {
    /// The conditions of the last search.
    searched: Limits,
    chosen: Limits,
    /// How much of its own values the usual limits asked for.
    similarity: i32,
}

impl Draft {
    /// With the usual limits of today, apart from those the player has moved.
    fn renewed(mut self, gear: &Gear, similarity: i32) -> Limits {
        if self.similarity != similarity {
            for (what, limit) in &mut self.chosen {
                let own = gear.own.iter().find(|own| own.what == Some(*what));
                if let Some(own) = own.filter(|own| *limit == usual_limit(*what, own.value, self.similarity)) {
                    *limit = usual_limit(*what, own.value, similarity);
                }
            }
        }
        self.chosen
    }
}

impl Details {
    /// Returns the place of the line with the messages.
    pub(crate) fn popup(&mut self, context: &egui::Context, entry: &Entry, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let Some(gear) = entry.item.gear() else { return Rect::NOTHING };
        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 7));
        let bottom = egui::TopBottomPanel::bottom("popup messages").frame(chrome).show_separator_line(false);
        let line = bottom.show(context, |ui| footer::messages(ui, state, "Esc or × closes this", actions)).inner;
        let page = Frame::new().fill(t.background).inner_margin(Margin { left: SIDE, right: SIDE, top: 8, bottom: 4 });
        egui::CentralPanel::default().frame(page).show(context, |ui| {
            // Every item keeps its own scroll position, and what is clicked on one says nothing about the next.
            ui.push_id(entry.id, |ui| self.show_gear(ui, entry, gear, state, actions));
        });
        line
    }

    fn show_gear(&mut self, ui: &mut Ui, entry: &Entry, gear: &Gear, state: &State, actions: &mut Vec<Action>) {
        let is_new = entry.needs_choice();
        let searched = entry.custom.clone().unwrap_or_default();
        let similarity = state.settings.similarity;
        // What the player has chosen on the last ones of its class is chosen here too.
        let start = if is_new { remembered(entry, &state.settings) } else { searched.clone() };
        let mut chosen = match self.choices.remove(&entry.id) {
            Some(draft) if draft.searched == searched => draft.renewed(gear, similarity),
            _ => start.clone(),
        };
        ui.spacing_mut().item_spacing.y = 0.0;
        let is_minor = |own: &&Own| own.what.and_then(Measure::of_gear).is_some_and(Trait::is_minor);
        let mut choice = Choice { searched: &searched, chosen: &mut chosen, similarity };
        header(ui, &entry.item, gear, |ui| chips(ui, gear.own.iter().filter(is_minor), &mut choice));
        ui.add_space(SPACE);
        ask(ui, entry, &searched, &mut chosen, actions);
        ui.add_space(SPACE);

        let mut choice = Choice { searched: &searched, chosen: &mut chosen, similarity };
        // All of them are there at once, unless the window is very low. Before a search there is no table that needs room.
        let table = if is_new { 0.0 } else { SPACE + TABLE };
        let most = (ui.available_height() - SPACE - CARD - table).max(TABLE / 2.0);
        ScrollArea::vertical().id_salt("modifiers").max_height(most).auto_shrink([false, true]).show(ui, |ui| {
            lines(ui, gear.own.iter().filter(|own| !is_minor(own)), &mut choice);
        });
        ui.add_space(SPACE);

        match &entry.result {
            Some(result) => {
                quoted(ui, entry, result, state, actions);
                ui.add_space(SPACE);
                listings(ui, entry, result, state);
            }
            None if is_new => {
                // It takes its place already, so nothing moves when the answer comes.
                let card = card(ui, CARD);
                let line = |y: f32| pos2(card.left() + 12.0, card.top() + y);
                ui.painter().text(line(25.0), Align2::LEFT_CENTER, "Not searched yet", semibold(17.0), theme().dim);
                let hint = if chosen.is_empty() {
                    "Choose what matters on yours, and see what similar ones cost"
                } else {
                    "Click Search to see what similar ones cost"
                };
                ui.painter().text(line(53.0), Align2::LEFT_CENTER, hint, regular(12.5), theme().dim);
            }
            None => waiting(ui, entry, false, actions),
        }
        // The player may have taken back everything that was chosen from the beginning.
        if chosen != start {
            self.choices.retain(|id, _| state.remembers(*id));
            self.choices.insert(entry.id, Draft { searched, chosen, similarity });
        }
    }
}

/// The picture of the item, and beside it its name, what is said about it, and what every item has.
fn header(ui: &mut Ui, item: &Item, gear: &Gear, add_chips: impl FnOnce(&mut Ui)) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), PICTURE.y), Sense::hover());
    gear_tile(ui.painter(), Rect::from_min_size(area.min, PICTURE), gear);
    let left = area.left() + PICTURE.x + 12.0;
    let width = area.right() - left;
    let name = elided(ui.painter(), &item.name, semibold(17.0), rarity_color(item.rarity), width);
    let parts = facts(item);
    let line = with_dots(&parts);
    let about = pieces(ui.painter(), regular(12.5), &line, width);
    for (galley, y, whole) in [(name, 12.0, item.name.clone()), (about, 35.0, line.iter().map(|(text, _)| *text).collect())] {
        let is_cut = galley.elided;
        let rect = put(ui.painter(), pos2(left, area.top() + y), Align2::LEFT_CENTER, galley);
        if is_cut {
            ui.interact(rect, ui.id().with(("header", y as i32)), Sense::hover()).on_hover_text(whole);
        }
    }
    let row = vec2(width, CHIP);
    place(ui, pos2(left, area.bottom() - CHIP), row, Layout::left_to_right(Align::Center), add_chips);
}

/// The question and the button that answers it. They stand on top, so they are at the same place for every item.
fn ask(ui: &mut Ui, entry: &Entry, searched: &Limits, chosen: &mut Limits, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(200.0, 28.0), Sense::hover());
        let text = "What must a similar one have?";
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, text, semibold(13.5), theme().text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let is_changed = chosen != searched;
            let is_useful = is_changed || entry.result.is_none() || entry.needs_search();
            let can_search = !chosen.is_empty() && is_useful && !entry.is_queued();
            let search = button(ui, Some(Icon::Search), "Search", Tone::Accent, can_search);
            let search = match () {
                _ if chosen.is_empty() => search.on_hover_text("Choose something below first"),
                _ if !is_useful => search.on_hover_text("Nothing has changed since the last search"),
                _ => search,
            };
            if search.clicked() {
                actions.push(Action::Search(entry.id, Some(chosen.clone())));
            }
            if is_changed {
                if link(ui, if searched.is_empty() { "Choose none" } else { "Reset" }).clicked() {
                    chosen.clone_from(searched);
                }
            } else if let Some(result) = &entry.result {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| about_search(ui, entry, result));
            }
        });
    });
}

/// The lines that are chosen from the beginning, with the usual limits.
fn remembered(entry: &Entry, settings: &Settings) -> Limits {
    let limit = |(what, value)| (what, usual_limit(what, value, settings.similarity));
    let mut chosen: Limits = settings.remembered(&entry.item).into_iter().map(limit).collect();
    chosen.sort_unstable();
    chosen
}

/// What the cheapest one costs, and how many there are. This is no price for the item itself: only the player knows how
/// much the rest of it is worth.
fn quoted(ui: &mut Ui, entry: &Entry, result: &PriceResult, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let (estimate, rates) = (&result.estimate, state.rates.as_ref());
    let card = card(ui, CARD);
    let (left, right) = (card.left() + 12.0, card.right() - 12.0);
    let line = card.top() + 25.0;
    match &estimate.price {
        Some(cheapest) => {
            let ink = if is_fresh(entry) { t.text } else { t.faint };
            let from = ui.painter().text(pos2(left, line + 2.0), Align2::LEFT_CENTER, "from", regular(14.0), t.dim);
            let place = pos2(from.right() + 7.0, line);
            let main = price(ui.painter(), place, Align2::LEFT_CENTER, 26.0, &cheapest.text(), &cheapest.currency, ink);
            if !matches!(cheapest.currency.as_str(), "exalted" | "divine") {
                let same = format!("≈ {}", format::value(cheapest.ex, rates));
                ui.painter().text(pos2(main.right() + 10.0, line + 2.0), Align2::LEFT_CENTER, same, regular(13.5), t.faint);
            }
        }
        None => {
            ui.painter().text(pos2(left, line), Align2::LEFT_CENTER, "No similar listings", semibold(17.0), t.dim);
        }
    }
    card_buttons(ui, card, |ui| {
        if button(ui, Some(Icon::Open), "Trade", Tone::Plain, true).on_hover_text("Open this search on the trade site").clicked() {
            actions.push(Action::Open(result.url.clone()));
        }
    });
    let count = result.total.map_or(String::new(), |total| match total {
        MOST_COUNTED.. => format!("More than {MOST_COUNTED} listed"),
        total => format!("{total} listed"),
    });
    let shown = estimate.comparables.len().min(state.settings.sample as usize);
    let several = estimate.price.iter().filter(|_| shown > 1);
    let facts: Vec<String> = several.map(|price| format!("the first {shown} ask {}", format::range_of(price, rates))).collect();
    let why = "What the sellers ask for items with everything you have chosen. The rest of yours may be better or worse.";
    state_line(ui, (left, right), card.top() + 53.0, entry, (None, &count, why), &facts, actions);
    strip(ui, Rect::from_min_max(pos2(left, card.bottom() - 21.0), pos2(right, card.bottom() - 7.0)), result, state);
}
