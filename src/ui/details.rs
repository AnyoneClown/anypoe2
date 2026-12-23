//! The selected item: the suggested price, what it was compared with, and its modifiers.

use super::theme::{rarity_color, regular, semibold, theme};
use super::widgets::{
    button, confidence_bars, elided, icon, icon_button, link, note, pieces, pips, price, put, segmented, stroke, tablet_tile, Icon, Tone,
    ROUND,
};
use super::{format, place, Action};
use crate::app::{plural, Entry, State, Status};
use crate::item::{Item, Kind, Limits, Measure, Rarity, Role, PROPS};
use crate::pricing::{Comparable, Confidence, Estimate, PriceResult, QuerySpec};
use crate::settings::Settings;
use crate::trade::unix_now;
use eframe::egui::{
    pos2, vec2, Align, Align2, Color32, Label, Layout, Painter, Pos2, Rect, RichText, ScrollArea, Sense, StrokeKind, Ui, Vec2,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tab {
    #[default]
    Listings,
    Modifiers,
}

#[derive(Default)]
pub struct Details {
    pub tab: Tab,
    /// Search limits being edited, and what they started from: the item and its conditions.
    draft: Option<(u64, Limits, Limits)>,
}

/// The name of the item and what is said about it, or the picture of a tablet beside them.
const HEADER: f32 = 46.0;
/// The tiles with the limits.
const TILE: f32 = 46.0;
const GAP: f32 = 5.0;
/// How many lines the tiles take. The modifiers of a tablet stand in pairs.
fn tile_rows(item: &Item) -> usize {
    if !item.has_own_modifiers() {
        return 1;
    }
    item.measures().iter().filter(|(measure, _)| measure.is_modifier()).count().div_ceil(2).max(1)
}

impl Details {
    /// The same for every item, with a price or without, so that nothing moves when the price comes.
    pub fn height(window: f32) -> f32 {
        (window * 0.55).clamp(250.0, 470.0)
    }

    pub(super) fn show(&mut self, ui: &mut Ui, entry: &Entry, state: &State, actions: &mut Vec<Action>) {
        header(ui, entry, actions);
        let Some(result) = &entry.result else { return waiting(ui, entry, actions) };
        summary(ui, entry, result, state, actions);
        let changed = self.limits(ui, entry, result);

        ui.horizontal(|ui| {
            let found = result.estimate.comparables.len();
            let (listings, modifiers) = (format!("Listings {found}"), format!("Modifiers {}", entry.item.mod_lines.len()));
            let options = [(Tab::Listings, listings.as_str()), (Tab::Modifiers, modifiers.as_str())];
            if let Some(tab) = segmented(ui, &options, self.tab, None) {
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
            Tab::Listings => listings(ui, entry, result, state),
            Tab::Modifiers => modifiers(ui, entry, &state.settings, actions),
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
        if !measures.is_empty() {
            let rows = tile_rows(item) as f32;
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), TILE * rows + GAP * (rows - 1.0)), Sense::hover());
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

/// What the listings have in common, or what is wrong with them.
fn about_search(ui: &mut Ui, entry: &Entry, result: &PriceResult) {
    let t = theme();
    let (spec, skipped) = (&result.spec, result.estimate.unknown_currency);
    let (mods, needed) = result.mods();
    if needed < mods {
        let weaker = "Too few tablets have all the modifiers that matter, so this one may be worth more. \
                      Those the price comes from are never missing.";
        note(ui, format!("With {needed} of {mods} modifiers"), t.warn).on_hover_text(weaker);
    }
    if skipped > 0 {
        let hint = format!("There is no exchange rate for the currency of {} yet", plural(skipped, "listing"));
        note(ui, format!("{skipped} skipped"), t.warn).on_hover_text(hint);
    }
    let only = conditions(spec);
    if needed >= mods && skipped == 0 && !only.is_empty() {
        let mut hint = format!("Other {}s are not compared.", entry.item.noun());
        if let Some(switches) = switches(spec) {
            hint += &format!("\n{switches}");
        }
        let text = RichText::new(format!("Only {}", only.join(", "))).size(12.5).color(t.faint);
        ui.add(Label::new(text).truncate().show_tooltip_when_elided(false)).on_hover_text(hint);
    }
}

/// Where the tile of each value is. Those of a waystone are in one line; the modifiers of a tablet have
/// long names, so they are in two columns beside the uses.
fn places(area: Rect, measures: &[(Measure, i32)]) -> Vec<Rect> {
    if measures.iter().all(|(measure, _)| matches!(measure, Measure::Property(_))) || measures.len() == 1 {
        let count = measures.len() as f32;
        let width = (area.width() - GAP * (count - 1.0)) / count;
        let left = |i: usize| area.left() + (width + GAP) * i as f32;
        return (0..measures.len()).map(|i| Rect::from_min_size(pos2(left(i), area.top()), vec2(width, area.height()))).collect();
    }
    let mut places = Vec::new();
    let mut rest = area;
    if measures[0].0 == Measure::Uses {
        let uses = area.with_max_x(area.left() + 82.0);
        places.push(uses);
        rest.min.x = uses.right() + GAP;
    }
    let mods = measures.len() - places.len();
    let width = (rest.width() - GAP) / 2.0;
    for i in 0..mods {
        let min = rest.min + vec2((width + GAP) * (i % 2) as f32, (TILE + GAP) * (i / 2) as f32);
        // The last one takes the whole line when it is alone in it.
        let alone = i + 1 == mods && i % 2 == 0;
        places.push(Rect::from_min_size(min, vec2(if alone { rest.width() } else { width }, TILE)));
    }
    places
}

/// One value of the item and the limit for it.
struct Tile<'a> {
    item: &'a Item,
    measure: Measure,
    own: i32,
    limit: Option<i32>,
    /// The limit of the search that has found this price.
    was: Option<i32>,
    /// How many modifiers the listings may lack, if this may be one of them.
    missing: usize,
}

impl Tile<'_> {
    /// Returns the limit as it is after the click, if there was any.
    fn show(&self, ui: &mut Ui, rect: Rect) -> Option<i32> {
        let t = theme();
        let Self { measure, own, limit, .. } = *self;
        // Only a waystone shows what it does not have.
        let has = own != 0 || !matches!(measure, Measure::Property(_));
        let response = ui.interact(rect, ui.id().with(("limit", measure)), if has { Sense::click() } else { Sense::hover() });
        let changed = limit != self.was;
        let border = if changed {
            t.accent
        } else if response.hovered() && has {
            t.faint
        } else {
            t.line
        };
        let p = ui.painter();
        p.rect(rect, ROUND, if limit.is_some() { t.surface } else { t.inset }, stroke(1.0, border), StrokeKind::Inside);
        let value = if has { format::measure(measure, own) } else { "–".into() };
        let ink = if has { t.text } else { t.faint };
        if measure == Measure::Uses && rect.height() > TILE {
            // The uses beside the modifiers of a tablet.
            let shift = (rect.height() - TILE * 2.0 - GAP) / 2.0;
            let line = |y: f32| pos2(rect.center().x, rect.top() + shift + y);
            p.text(line(14.0), Align2::CENTER_CENTER, measure.label(), regular(11.5), t.faint);
            p.text(line(36.0), Align2::CENTER_CENTER, value, semibold(22.0), ink);
            pips(p, line(53.0), own, 10);
        } else {
            let top = rect.top() + 14.0;
            let value = p.text(pos2(rect.right() - 8.0, top), Align2::RIGHT_CENTER, value, semibold(13.5), ink);
            let label = if matches!(measure, Measure::Property(_)) { measure.code() } else { measure.label() };
            let label = elided(p, label, regular(11.5), t.faint, value.left() - 6.0 - rect.left() - 8.0);
            put(p, pos2(rect.left() + 8.0, top), Align2::LEFT_CENTER, label);
        }

        let middle = pos2(rect.center().x, rect.bottom() - 14.0);
        let sign = if measure.lower_is_better() { "≤" } else { "≥" };
        let (text, ink) = match limit {
            Some(_) if measure.is_flag() => ("required".into(), if changed { t.accent } else { t.dim }),
            Some(limit) => (format!("{sign} {}", format::measure(measure, limit)), if changed { t.accent } else { t.dim }),
            None => ("any".into(), if changed { t.accent } else { t.faint }),
        };
        p.text(middle, Align2::CENTER_CENTER, text, regular(12.5), ink);
        let noun = self.item.noun();
        if !has {
            response.on_hover_text(format!("This {noun} has no {}", measure.label()));
            return limit;
        }
        // Clicks on the ends of the lower half move the limit, clicks anywhere else switch it.
        let end = |x: f32| Rect::from_center_size(pos2(x, middle.y), vec2(24.0, 22.0));
        let (less, more) = (end(rect.left() + 13.0), end(rect.right() - 13.0));
        let pointer = response.hover_pos();
        let is_over = |r: Rect| pointer.is_some_and(|pos| r.contains(pos));
        let has_ends = limit.is_some() && !measure.is_flag();
        if has_ends {
            for (area, kind) in [(less, Icon::Minus), (more, Icon::Plus)] {
                icon(p, kind, area.center(), 4.0, if is_over(area) { t.text } else { t.faint });
            }
        }
        let next = match limit {
            _ if !response.clicked() => limit,
            Some(limit) if has_ends && is_over(less) => Some(self.moved(limit, -1)),
            Some(limit) if has_ends && is_over(more) => Some(self.moved(limit, 1)),
            Some(_) => None,
            None => Some(self.moved(own, 0)),
        };
        response.on_hover_ui(|ui| {
            let name = match measure {
                Measure::Modifier(stat) => {
                    let lines = self.item.mod_lines.iter().filter(|line| line.stat.is_some_and(|(s, _)| s == stat));
                    lines.map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n")
                }
                _ if measure == Measure::Uses => format!("This tablet can be used for {}", plural(own.max(0) as usize, "more map")),
                _ => format!("{}: this {noun} has {own}%", measure.label()),
            };
            note(ui, name, t.text);
            let compared = match limit {
                Some(_) if measure.is_flag() => format!("Compared with {noun}s that have it."),
                Some(limit) => {
                    let most = if measure.lower_is_better() { "at most" } else { "at least" };
                    // The tiles of the waystones have no place for the sign.
                    let percent = if matches!(measure, Measure::Property(_)) { "%" } else { "" };
                    format!("Compared with {noun}s that have {most} {}{percent}.", format::measure(measure, limit))
                }
                None => format!("Compared with {noun}s that have any value of it or none."),
            };
            note(ui, compared, t.dim);
            let role = self.item.role(measure);
            if limit.is_none() && role == Role::Idle {
                note(ui, format!("Hardly anybody pays for it on {}s of this type.", self.item.noun()), t.dim);
            }
            if self.missing > 0 && limit.is_some() && measure.stat().is_some() {
                note(ui, format!("They may lack {} of the modifiers.", self.missing), t.dim);
            }
            note(ui, format!("Click to turn the limit {}.", if limit.is_some() { "off" } else { "on" }), t.dim);
        });
        next
    }

    /// The limit some steps away, but still one that means something.
    fn moved(&self, limit: i32, steps: i32) -> i32 {
        let step = match self.measure {
            Measure::Property(i) => PROPS[i].step,
            _ if self.own.abs() > 60 => 5,
            _ if self.own.abs() > 15 => 2,
            _ => 1,
        };
        let limit = limit + steps * step;
        match self.measure {
            Measure::Uses => limit.clamp(1, self.own.max(10)),
            _ if self.own < 0 => limit.min(-1),
            _ => limit.max(1),
        }
    }
}

fn header(ui: &mut Ui, entry: &Entry, actions: &mut Vec<Action>) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
    let mut left = area.left();
    if let Some(tablet) = entry.item.tablet() {
        tablet_tile(ui.painter(), Rect::from_min_size(area.min, Vec2::splat(HEADER)), tablet);
        left += HEADER + 10.0;
    }
    place(ui, pos2(left, area.top()), vec2(area.right() - left, HEADER), Layout::top_down(Align::Min), |ui| title(ui, entry, actions));
}

fn title(ui: &mut Ui, entry: &Entry, actions: &mut Vec<Action>) {
    let t = theme();
    let item = &entry.item;
    let mut parts = Vec::new();
    match &item.kind {
        Kind::Waystone(stone) => parts.push((format!("Tier {}", stone.tier), t.dim)),
        Kind::Tablet(tablet) if !item.name.contains(tablet.title) => parts.push((tablet.title.into(), t.dim)),
        Kind::Tablet(_) => {}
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
    if parts.is_empty() {
        ui.add_space(10.0); // the name alone stands in the middle of the picture
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 56.0, 24.0), Sense::hover());
        let name = elided(ui.painter(), &item.name, semibold(16.0), rarity_color(item.rarity), rect.width() - 8.0);
        let cut = name.elided;
        put(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, name);
        if cut {
            ui.interact(rect, ui.id().with("name"), Sense::hover()).on_hover_text(&item.name);
        }
        if icon_button(ui, Icon::Trash, vec2(26.0, 24.0), "Remove from the list (or middle-click its row)").clicked() {
            actions.push(Action::Remove(entry.id));
        }
        if icon_button(ui, Icon::Hide, vec2(26.0, 24.0), "Close the details (or click the row again)").clicked() {
            actions.push(Action::CloseDetails);
        }
    });
    if parts.is_empty() {
        return;
    }
    let mut line: Vec<(&str, Color32)> = Vec::new();
    for (text, color) in &parts {
        if !line.is_empty() {
            line.push(("  ·  ", t.faint));
        }
        line.push((text, *color));
    }
    // One line whatever is said, or the price below would move.
    let galley = pieces(ui.painter(), regular(12.5), &line, ui.available_width());
    let cut = galley.elided;
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    put(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, galley);
    if cut {
        response.on_hover_text(line.iter().map(|(text, _)| *text).collect::<String>());
    }
}

/// What the listings have in common besides the limits in the tiles.
fn conditions(spec: &QuerySpec) -> Vec<&'static str> {
    let corrupted = spec.corrupted.map(|yes| if yes { "corrupted" } else { "not corrupted" });
    let others = [(spec.target.eight_mods, "8+ modifiers"), (spec.identified == Some(false), "unidentified")];
    others.into_iter().filter(|(on, _)| *on).map(|(_, text)| text).chain(corrupted).collect()
}

/// Where one of these conditions can be turned off, if the settings have a switch for it.
fn switches(spec: &QuerySpec) -> Option<&'static str> {
    let on = spec.target.eight_mods || spec.corrupted.is_some();
    let waystone = spec.target.tier.is_some();
    on.then_some(if waystone {
        "The switches for 8 modifiers and corrupted items are in the settings, on the Search tab."
    } else {
        "The switch for corrupted items is in the settings, on the Search tab."
    })
}

/// Where the price is, or is going to be.
fn card(ui: &mut Ui) -> Rect {
    let t = theme();
    let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), 88.0), Sense::hover());
    ui.painter().rect(card, 7, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
    card
}

/// The buttons at the right end of the first line of the card.
fn card_buttons(ui: &mut Ui, card: Rect, add: impl FnOnce(&mut Ui)) {
    place(ui, pos2(card.right() - 232.0, card.top() + 11.0), vec2(220.0, 28.0), Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        add(ui);
    });
}

/// Nothing has been found yet. It is said in the place of the price.
fn waiting(ui: &mut Ui, entry: &Entry, actions: &mut Vec<Action>) {
    let t = theme();
    let card = card(ui);
    let (state, color, more) = match &entry.status {
        Status::Failed(why) => ("Could not be priced", t.bad, why.as_str()),
        Status::Working => ("Searching…", t.dim, "The listings of similar items are on their way"),
        _ => ("Queued", t.dim, "The newest item is priced first"),
    };
    let left = card.left() + 12.0;
    ui.painter().text(pos2(left, card.top() + 25.0), Align2::LEFT_CENTER, state, semibold(17.0), color);
    let line = Rect::from_min_max(pos2(left, card.top() + 43.0), pos2(card.right() - 12.0, card.top() + 63.0));
    let text = elided(ui.painter(), more, regular(12.5), t.dim, line.width());
    let cut = text.elided;
    put(ui.painter(), line.left_center(), Align2::LEFT_CENTER, text);
    if cut {
        ui.interact(line, ui.id().with("why"), Sense::hover()).on_hover_text(more);
    }
    if matches!(entry.status, Status::Failed(_)) {
        card_buttons(ui, card, |ui| {
            if button(ui, Some(Icon::Refresh), "Try again", Tone::Plain, true).clicked() {
                actions.push(Action::Search(entry.id, entry.custom.clone()));
            }
        });
    }
}

/// The suggested price and how much it can be trusted.
fn summary(ui: &mut Ui, entry: &Entry, result: &PriceResult, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let estimate = &result.estimate;
    let rates = state.rates.as_ref();
    let card = card(ui);
    let (left, right) = (card.left() + 12.0, card.right() - 12.0);
    let fresh = entry.status == Status::Done && !entry.is_outdated();

    // Left: the price and what it is worth in the main currency.
    let line = card.top() + 25.0;
    match &estimate.price {
        Some(suggested) => {
            let ink = if fresh { t.text } else { t.faint };
            let main =
                price(ui.painter(), pos2(left, line), Align2::LEFT_CENTER, 26.0, &suggested.amount.to_string(), &suggested.currency, ink);
            let same = format::value(suggested.ex, rates);
            if !matches!(suggested.currency.as_str(), "exalted" | "divine") || !same.starts_with(&format!("{} ", suggested.amount)) {
                ui.painter().text(pos2(main.right() + 10.0, line + 2.0), Align2::LEFT_CENTER, format!("≈ {same}"), regular(13.5), t.faint);
            }
        }
        None => drop(ui.painter().text(pos2(left, line), Align2::LEFT_CENTER, "No similar listings", semibold(17.0), t.dim)),
    }

    // Right: what can be done with it.
    card_buttons(ui, card, |ui| {
        if button(ui, Some(Icon::Open), "Trade", Tone::Plain, true).on_hover_text("Open this search on the trade site").clicked() {
            actions.push(Action::Open(result.url.clone()));
        }
        if let Some(suggested) = &estimate.price {
            let hint = format!("Copy {} to paste into the price note of the item", suggested.note());
            if button(ui, Some(Icon::Copy), "Note", Tone::Plain, true).on_hover_text(hint).clicked() {
                actions.push(Action::CopyNote(suggested.note()));
            }
        }
    });

    let line = card.top() + 53.0;
    let (confidence, why) = describe(estimate, entry.item.noun());
    confidence_bars(ui.painter(), pos2(left, line + 5.0), 10.0, estimate.confidence);
    let label =
        ui.painter().text(pos2(left + 20.0, line), Align2::LEFT_CENTER, confidence, regular(12.5), t.confidence(estimate.confidence));
    ui.interact(label.expand(4.0), ui.id().with("confidence"), Sense::hover()).on_hover_text(why);
    let mut facts = Vec::new();
    if let Some(suggested) = &estimate.price {
        let used = estimate.comparables.iter().filter(|c| !c.outlier).count().min(state.settings.sample as usize);
        let all_weaker = estimate.comparables.iter().filter(|c| !c.outlier).take(used).all(|c| c.weaker);
        let who = if all_weaker { "weaker:".to_string() } else { format!("{} at", plural(used, "seller")) };
        facts.push(format!("{who} {}", format::range(suggested.low, suggested.high, rates)));
        if let Some(ex) = estimate.cheapest_equal.filter(|_| estimate.from_weaker) {
            facts.push(format!("equal: from {}", format::value(ex, rates)));
        }
    }
    if let Some(total) = result.total {
        facts.push(format!("{total}{} listed", if total >= 10_000 { "+" } else { "" }));
    }
    let facts = elided(ui.painter(), &format!("·  {}", facts.join("  ·  ")), regular(12.5), t.dim, right - label.right() - 70.0);
    put(ui.painter(), pos2(label.right() + 7.0, line), Align2::LEFT_CENTER, facts);
    let (state_text, color) = match &entry.status {
        Status::Failed(_) => ("not refreshed".into(), t.bad),
        Status::Pending | Status::Working => ("updating…".into(), t.dim),
        Status::Done if !fresh => ("outdated".into(), t.warn),
        Status::Done => (entry.priced_at.map(|at| format::ago(at.elapsed().as_secs() as i64)).unwrap_or_default(), t.faint),
    };
    let state_text = ui.painter().text(pos2(right, line), Align2::RIGHT_CENTER, state_text, regular(12.0), color);
    if entry.needs_search() {
        let why = match &entry.status {
            Status::Failed(message) => message.as_str(),
            _ if !fresh => "The search conditions have changed since this price was found",
            _ => "This price is old",
        };
        let again = ui.interact(state_text.expand(4.0), ui.id().with("again"), Sense::click());
        if again.on_hover_text(format!("{why}.\nClick to search again.")).clicked() {
            actions.push(Action::Search(entry.id, entry.custom.clone()));
        }
    }

    strip(ui, Rect::from_min_max(pos2(left, card.bottom() - 21.0), pos2(right, card.bottom() - 7.0)), result, state);
}

fn describe(estimate: &Estimate, noun: &str) -> (&'static str, String) {
    match estimate.confidence {
        Confidence::Medium | Confidence::Low if estimate.from_weaker => {
            let why = "so yours is probably worth more: look at the listings.";
            ("Likely more", format!("This is the price of {noun}s weaker than yours, {why}"))
        }
        Confidence::High => ("Reliable", format!("Several sellers ask about the same for {noun}s that are not worse")),
        Confidence::Medium => ("Approximate", format!("The sellers ask rather different prices, or some of their {noun}s are weaker")),
        Confidence::Low => ("Rough guess", format!("There are few such {noun}s, or their prices are far apart")),
        Confidence::None => ("No price", "Nobody is selling anything similar. Loosen the limits below or in the settings.".into()),
    }
}

/// All the listings on one line from cheap to expensive: it shows at a glance whether the sellers agree.
fn strip(ui: &Ui, area: Rect, result: &PriceResult, state: &State) {
    let t = theme();
    let all = &result.estimate.comparables;
    let (Some(first), Some(last)) = (all.first(), all.last()) else { return };
    let y = area.center().y;
    let p = ui.painter();
    p.hline(area.x_range(), y, stroke(1.0, t.line));
    // Prices differ by times rather than by amounts, so the scale is logarithmic.
    let (low, high) = (first.ex.ln(), last.ex.ln());
    let x = |ex: f64| {
        let part = if high - low > 1e-6 { ((ex.ln() - low) / (high - low)).clamp(0.0, 1.0) } else { 0.5 };
        area.left() + 5.0 + part as f32 * (area.width() - 10.0)
    };
    let sample = state.settings.sample as usize;
    let mut used = 0;
    for c in all {
        let center = pos2(x(c.ex), y);
        if c.outlier {
            p.circle_stroke(center, 3.0, stroke(1.2, t.bad));
        } else if used < sample {
            used += 1;
            p.circle_filled(center, 4.0, t.accent);
        } else {
            p.circle_filled(center, 3.0, t.faint.gamma_multiply(0.6));
        }
    }
    if let Some(suggested) = &result.estimate.price {
        p.vline(x(suggested.ex), area.y_range(), stroke(2.0, t.text));
    }
    ui.interact(area, ui.id().with("strip"), Sense::hover()).on_hover_ui(|ui| {
        note(ui, "Listings from the cheapest to the most expensive", t.text);
        note(ui, "Bright dots set the price; the vertical line is the suggestion.", t.dim);
        if all.iter().any(|c| c.outlier) {
            note(ui, "Red rings are suspiciously cheap and are left out.", t.dim);
        }
    });
}

/// Where the columns begin; the last one is aligned to the right edge.
const COLUMNS: [f32; 5] = [158.0, 196.0, 234.0, 272.0, 310.0];

fn listings(ui: &mut Ui, entry: &Entry, result: &PriceResult, state: &State) {
    let t = theme();
    let all = &result.estimate.comparables;
    if all.is_empty() {
        ui.add_space(6.0);
        // A low panel has no room for all of it.
        ScrollArea::vertical().id_salt(("nothing", entry.id)).min_scrolled_height(0.0).show(ui, |ui| {
            let text = if result.estimate.unknown_currency > 0 {
                "All the listings found are priced in currencies without a known exchange rate."
            } else {
                "Nobody is selling anything similar right now. Loosen a limit above or turn it off, and search again."
            };
            note(ui, text, t.dim);
            if let Some(switches) = switches(&result.spec) {
                let only = conditions(&result.spec).join(", ");
                note(ui, format!("Only these {}s were searched for: {only}.", entry.item.noun()), t.dim);
                note(ui, switches, t.dim);
            }
        });
        return;
    }
    let width = ui.available_width();
    let (head, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    let y = head.center().y;
    ui.painter().text(pos2(head.left() + 8.0, y), Align2::LEFT_CENTER, "Price", regular(11.5), t.faint);
    ui.painter().text(pos2(head.right() - 12.0, y), Align2::RIGHT_CENTER, "Listed", regular(11.5), t.faint);
    let measures = entry.item.measures();
    for ((measure, _), x) in measures.iter().zip(COLUMNS) {
        let label = ui.painter().text(pos2(head.left() + x, y), Align2::LEFT_CENTER, measure.code(), regular(11.5), t.faint);
        ui.interact(label.expand(4.0), ui.id().with(("head", measure)), Sense::hover()).on_hover_text(measure.label());
    }
    ui.painter().hline(head.x_range(), head.bottom(), stroke(1.0, t.line));

    // Set here, because `show_rows` counts with it. Every item keeps its own scroll position.
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical().id_salt(("listings", entry.id)).auto_shrink([false; 2]).show_rows(ui, 24.0, all.len(), |ui, rows| {
        for i in rows {
            listing(ui, i, &all[i], &measures, state);
        }
    });
}

fn listing(ui: &mut Ui, index: usize, c: &Comparable, own: &[(Measure, i32)], state: &State) {
    let t = theme();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let p = ui.painter();
    if response.hovered() {
        p.rect_filled(rect, 3, t.hover);
    } else if index % 2 == 1 {
        p.rect_filled(rect, 3, t.surface.gamma_multiply(0.6));
    }
    let l = &c.listing;
    let y = rect.center().y;
    let ink = if c.outlier { t.faint } else { t.text };
    // What does not fit into the column must not run over the next one.
    let cell = p.with_clip_rect(rect.with_max_x(rect.left() + COLUMNS[0] - 6.0).intersect(p.clip_rect()));
    let drawn = price(&cell, pos2(rect.left() + 8.0, y), Align2::LEFT_CENTER, 14.0, &format::number(l.amount), &l.currency, ink);
    if c.outlier {
        cell.hline(drawn.x_range(), y, stroke(1.0, t.bad));
    } else if !matches!(l.currency.as_str(), "exalted" | "divine") {
        cell.text(pos2(drawn.right() + 7.0, y), Align2::LEFT_CENTER, format::value(c.ex, state.rates.as_ref()), regular(11.5), t.faint);
    }
    for ((measure, own), x) in own.iter().zip(COLUMNS) {
        let value = l.value(*measure).filter(|value| *value != 0 || !matches!(measure, Measure::Property(_)));
        // Whatever is not worse than in the item being priced stands out.
        let ink = match value {
            Some(value) if !c.outlier && measure.is_within(value, *own) => t.text,
            Some(_) if !c.outlier => t.dim,
            _ => t.faint,
        };
        let place = pos2(rect.left() + x, y);
        match value {
            Some(_) if measure.is_flag() => icon(p, Icon::Check, place + vec2(5.0, 0.0), 4.5, ink),
            Some(value) => drop(p.text(place, Align2::LEFT_CENTER, value.to_string().replace('-', "−"), regular(12.5), ink)),
            None => drop(p.text(place, Align2::LEFT_CENTER, "–", regular(12.5), ink)),
        }
    }
    let age = l.indexed.map(|at| format::ago(unix_now() - at)).unwrap_or_default();
    let age = p.text(pos2(rect.right() - 12.0, y), Align2::RIGHT_CENTER, age, regular(12.0), t.dim);
    let (kind, how) = if l.instant { (Icon::Instant, "Instant buyout") } else { (Icon::Person, "Sold in person") };
    icon(p, kind, pos2(age.left() - 10.0, y), 4.5, t.faint);

    response.on_hover_ui(|ui| {
        ui.label(RichText::new(&l.seller).font(semibold(13.5)).color(t.text));
        let worth = format::value(c.ex, state.rates.as_ref());
        note(ui, format!("{} {}, worth {worth}", format::number(l.amount), format::currency_names(&l.currency).1), t.dim);
        note(ui, if l.corrupted { format!("{how} · Corrupted") } else { how.to_string() }, t.dim);
        if c.outlier {
            note(ui, "Suspiciously cheap, so it does not affect the price", t.bad);
        }
        // The columns have no room for the names, and a listing may have modifiers this tablet lacks.
        for (measure, value) in l.values.iter().filter(|(measure, _)| !matches!(measure, Measure::Property(_))) {
            let known = own.iter().any(|(own, _)| own == measure);
            let value = if measure.is_flag() { String::new() } else { format!("  {}", format::measure(*measure, *value)) };
            note(ui, format!("{}{value}", measure.label()), if known { t.text } else { t.dim });
        }
    });
}

fn modifiers(ui: &mut Ui, entry: &Entry, settings: &Settings, actions: &mut Vec<Action>) {
    let t = theme();
    // They take part in the search, so a click leaves one out of it. The others can only be warned about.
    let compared = entry.item.has_own_modifiers();
    let noun = entry.item.noun();
    let lines = &entry.item.mod_lines;
    if lines.is_empty() {
        ui.add_space(6.0);
        note(ui, format!("The game copied no modifiers of this {noun}."), t.dim);
        return;
    }
    let hint = if compared {
        format!("Click a modifier to leave it out of the search for every {noun}, or to add it.")
    } else {
        format!("Click a modifier to be warned about it on every {noun}.")
    };
    note(ui, hint, t.faint);
    ScrollArea::vertical().id_salt(("modifiers", entry.id)).auto_shrink([false; 2]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, line) in lines.iter().enumerate() {
            let measure = line.stat.map(|(stat, _)| Measure::Modifier(stat));
            // What trade does not know can only be read.
            let unknown = compared && measure.is_none();
            let left_out = measure.is_some_and(|measure| !settings.compares(&entry.item, measure));
            let marked = !compared && settings.warn_mods.contains(&line.template);
            let ink = if marked {
                t.bad
            } else if unknown || left_out {
                t.faint
            } else {
                t.text
            };
            let status = if unknown {
                "not on trade"
            } else if left_out {
                "left out"
            } else {
                ""
            };
            let width = ui.available_width();
            let p = ui.painter();
            let status = p.layout_no_wrap(status.into(), regular(11.5), t.faint);
            let galley = p.layout(line.text.clone(), regular(13.0), ink, width - 38.0 - status.size().x);
            let (_, rect) = ui.allocate_space(vec2(width, galley.size().y + 9.0));
            let sense = if unknown { Sense::hover() } else { Sense::click() };
            let response = ui.interact(rect, ui.id().with(("modifier", entry.id, i)), sense);
            let hovered = response.hovered() && !unknown;
            let fill = match (marked, hovered) {
                (true, _) => t.bad.gamma_multiply(0.14),
                (false, true) => t.hover,
                (false, false) => Color32::TRANSPARENT,
            };
            let p = ui.painter();
            p.rect_filled(rect, ROUND, fill);
            sign(p, pos2(rect.left() + 14.0, rect.center().y), compared, marked || left_out, hovered);
            p.galley(rect.min + vec2(28.0, 4.5), galley, ink);
            put(p, pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, status);
            if response.clicked() {
                actions.push(match measure {
                    Some(measure) => Action::ToggleModifier(entry.id, measure),
                    None => Action::ToggleWarning(line.template.clone()),
                });
            }
        }
    });
}

/// What stands before a modifier: a dot, or what a click does or has done.
fn sign(p: &Painter, center: Pos2, compared: bool, on: bool, hovered: bool) {
    let t = theme();
    match (compared, on, hovered) {
        (_, false, false) => drop(p.circle_filled(center, 2.0, t.faint)),
        (false, _, _) => icon(p, Icon::Warning, center, 6.0, if on { t.bad } else { t.faint }),
        (true, true, true) => icon(p, Icon::Plus, center, 5.0, t.text),
        (true, _, _) => icon(p, Icon::Minus, center, 5.0, if on { t.faint } else { t.text }),
    }
}
