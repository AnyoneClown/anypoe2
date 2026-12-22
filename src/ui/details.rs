//! The selected waystone: the suggested price, what it was compared with, and its modifiers.

use super::theme::{rarity_color, regular, semibold, theme};
use super::widgets::{button, confidence_bars, elided, icon, icon_button, link, note, price, segmented, stroke, Icon, Tone, ROUND};
use super::{format, place, Action};
use crate::app::{plural, Entry, State, Status};
use crate::parser::{Values, Waystone, PROPS, PROP_COUNT};
use crate::pricing::{Comparable, Confidence, Estimate, PriceResult, QuerySpec};
use crate::settings::Settings;
use crate::trade::unix_now;
use eframe::egui::{pos2, vec2, Align, Align2, Color32, Layout, Pos2, Rect, RichText, ScrollArea, Sense, StrokeKind, Ui};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tab {
    #[default]
    Listings,
    Modifiers,
}

#[derive(Default)]
pub struct Details {
    pub tab: Tab,
    /// Search minimums being edited, and what they started from: the stone and its conditions.
    draft: Option<(u64, Values, Values)>,
}

impl Details {
    /// The space needed: most of it goes to the listings, and without them a few lines are enough.
    pub fn height(entry: &Entry, window: f32) -> f32 {
        if entry.result.is_some() {
            (window * 0.52).clamp(250.0, 470.0)
        } else {
            132.0
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, entry: &Entry, state: &State, actions: &mut Vec<Action>) {
        header(ui, entry, actions);
        let Some(result) = &entry.result else {
            ui.add_space(4.0);
            return waiting(ui, entry, actions);
        };
        summary(ui, entry, result, state, actions);
        self.limits(ui, entry, result, actions);

        ui.horizontal(|ui| {
            let found = result.estimate.comparables.len();
            let (listings, modifiers) = (format!("Listings {found}"), format!("Modifiers {}", entry.stone.mod_lines.len()));
            let options = [(Tab::Listings, listings.as_str()), (Tab::Modifiers, modifiers.as_str())];
            if let Some(tab) = segmented(ui, &options, self.tab, None) {
                self.tab = tab;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let skipped = result.estimate.unknown_currency;
                let only = conditions(&result.spec);
                if self.tab == Tab::Modifiers {
                } else if skipped > 0 {
                    note(ui, format!("{} skipped", plural(skipped, "listing")), theme().warn)
                        .on_hover_text("There is no exchange rate for their currency yet");
                } else if !only.is_empty() {
                    let mut hint = String::from("Other waystones are not compared.");
                    if can_be_loosened(&result.spec) {
                        hint += "\nThe switches for 8 modifiers and corrupted waystones are in the settings, on the Search tab.";
                    }
                    note(ui, format!("Only {}", only.join(", ")), theme().faint).on_hover_text(hint);
                }
            });
        });
        match self.tab {
            Tab::Listings => listings(ui, entry, result, state),
            Tab::Modifiers => modifiers(ui, entry, &state.settings, actions),
        }
    }

    /// Five tiles: what the stone has, and how much of it a listing must have to be compared.
    fn limits(&mut self, ui: &mut Ui, entry: &Entry, result: &PriceResult, actions: &mut Vec<Action>) {
        let t = theme();
        let current = result.spec.mins;
        let mut mins = match self.draft {
            Some((id, started, draft)) if id == entry.id && started == current => draft,
            _ => current,
        };
        const GAP: f32 = 5.0;
        let width = (ui.available_width() - GAP * (PROP_COUNT - 1) as f32) / PROP_COUNT as f32;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        for (i, prop) in PROPS.iter().enumerate() {
            let rect = Rect::from_min_size(pos2(row.left() + (width + GAP) * i as f32, row.top()), vec2(width, row.height()));
            let own = entry.stone.values[i];
            let id = ui.id().with(("limit", i));
            let response = ui.interact(rect, id, if own > 0 { Sense::click() } else { Sense::hover() });
            let on = mins[i] > 0;
            let changed = mins[i] != current[i];
            let border = if changed {
                t.accent
            } else if response.hovered() && own > 0 {
                t.faint
            } else {
                t.line
            };
            let p = ui.painter();
            p.rect(rect, ROUND, if on { t.surface } else { t.inset }, stroke(1.0, border), StrokeKind::Inside);
            let top = rect.top() + 14.0;
            p.text(pos2(rect.left() + 8.0, top), Align2::LEFT_CENTER, prop.short, regular(11.5), t.faint);
            let value = if own > 0 { own.to_string() } else { "–".into() };
            p.text(pos2(rect.right() - 8.0, top), Align2::RIGHT_CENTER, value, semibold(13.5), if own > 0 { t.text } else { t.faint });

            let middle = pos2(rect.center().x, rect.bottom() - 14.0);
            let (text, ink) =
                if on { (format!("≥ {}", mins[i]), if changed { t.accent } else { t.dim }) } else { ("any".into(), t.faint) };
            p.text(middle, Align2::CENTER_CENTER, text, regular(12.5), ink);
            if own == 0 {
                response.on_hover_text(format!("This waystone has no {}", prop.label));
                continue;
            }
            // Clicks on the ends of the lower half move the limit, clicks anywhere else switch it.
            let end = |x: f32| Rect::from_center_size(pos2(x, middle.y), vec2(24.0, 22.0));
            let (less, more) = (end(rect.left() + 13.0), end(rect.right() - 13.0));
            let pointer = response.hover_pos();
            let is_over = |r: Rect| pointer.is_some_and(|pos| r.contains(pos));
            if on {
                for (area, kind) in [(less, Icon::Minus), (more, Icon::Plus)] {
                    icon(p, kind, area.center(), 4.0, if is_over(area) { t.text } else { t.faint });
                }
            }
            if response.clicked() {
                mins[i] = match () {
                    _ if on && is_over(less) => (mins[i] - prop.step).max(1),
                    _ if on && is_over(more) => mins[i] + prop.step,
                    _ if on => 0,
                    _ => own,
                };
            }
            response.on_hover_text(format!(
                "{}: this waystone has {own}%.\n{}\nClick to turn the limit {}.",
                prop.label,
                if on { format!("Compared with those that have at least {}%.", mins[i]) } else { "Any value is compared.".into() },
                if on { "off" } else { "on" }
            ));
        }
        self.draft = (mins != current).then_some((entry.id, current, mins));

        if mins != current || entry.custom.is_some() {
            ui.horizontal(|ui| {
                if mins != current {
                    if button(ui, Some(Icon::Refresh), "Search with these limits", Tone::Accent, !entry.is_queued()).clicked() {
                        actions.push(Action::Search(entry.id, Some(mins)));
                    }
                    if link(ui, "Reset").clicked() {
                        self.draft = None;
                    }
                } else if link(ui, "Back to automatic limits").clicked() {
                    actions.push(Action::Search(entry.id, None));
                }
            });
        }
    }
}

fn header(ui: &mut Ui, entry: &Entry, actions: &mut Vec<Action>) {
    let t = theme();
    let stone = &entry.stone;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 56.0, 24.0), Sense::hover());
        let name = elided(ui.painter(), &stone.name, semibold(16.0), rarity_color(stone.rarity), rect.width() - 8.0);
        let cut = name.elided;
        super::put(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, name);
        if cut {
            ui.interact(rect, ui.id().with("name"), Sense::hover()).on_hover_text(&stone.name);
        }
        if icon_button(ui, Icon::Trash, vec2(26.0, 24.0), "Remove from the list (or middle-click its row)").clicked() {
            actions.push(Action::Remove(entry.id));
        }
        if icon_button(ui, Icon::Hide, vec2(26.0, 24.0), "Close the details (or click the row again)").clicked() {
            actions.push(Action::Select(None));
        }
    });
    let mut parts = vec![(format!("Tier {}", stone.tier), t.dim)];
    if let Some(mods) = stone.mods {
        parts.push((plural(mods as usize, "modifier"), t.dim));
    }
    if let Some(revives) = stone.revives {
        parts.push((plural(revives.max(0) as usize, "revive"), t.dim));
    }
    if stone.corrupted {
        parts.push(("Corrupted".into(), t.bad));
    }
    if stone.unidentified {
        parts.push(("Unidentified".into(), t.warn));
    }
    if let Some(note) = &stone.note {
        parts.push((format!("Listed for {}", note.trim_start_matches("~b/o ").trim_start_matches("~price ")), t.dim));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (i, (text, color)) in parts.into_iter().enumerate() {
            if i > 0 {
                note(ui, "·", t.faint);
            }
            note(ui, text, color);
        }
    });
}

/// What the listings have in common besides the limits in the tiles.
fn conditions(spec: &QuerySpec) -> Vec<&'static str> {
    let corrupted = spec.corrupted.map(|yes| if yes { "corrupted" } else { "not corrupted" });
    let others = [(spec.eight_mods, "8+ modifiers"), (spec.unidentified, "unidentified")];
    others.into_iter().filter(|(on, _)| *on).map(|(_, text)| text).chain(corrupted).collect()
}

/// Whether the settings have a switch for one of these conditions.
fn can_be_loosened(spec: &QuerySpec) -> bool {
    spec.eight_mods || spec.corrupted.is_some()
}

/// Nothing has been found yet.
fn waiting(ui: &mut Ui, entry: &Entry, actions: &mut Vec<Action>) {
    let t = theme();
    match &entry.status {
        Status::Failed(message) => {
            note(ui, format!("Could not be priced: {message}"), t.bad);
            if button(ui, Some(Icon::Refresh), "Try again", Tone::Plain, true).clicked() {
                actions.push(Action::Search(entry.id, entry.custom));
            }
        }
        Status::Working => drop(note(ui, "Looking for similar listings…", t.dim)),
        _ => drop(note(ui, "In the queue. The newest waystone is priced first.", t.dim)),
    }
}

/// The suggested price and how much it can be trusted.
fn summary(ui: &mut Ui, entry: &Entry, result: &PriceResult, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let estimate = &result.estimate;
    let rates = state.rates.as_ref();
    let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), 88.0), Sense::hover());
    ui.painter().rect(card, 7, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
    let (left, right) = (card.left() + 12.0, card.right() - 12.0);
    let fresh = entry.status == Status::Done && !entry.is_outdated(&state.settings);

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
    let buttons = pos2(right - 220.0, line - 14.0);
    place(ui, buttons, vec2(220.0, 28.0), Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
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
    let (confidence, why) = describe(estimate);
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
    super::put(ui.painter(), pos2(label.right() + 7.0, line), Align2::LEFT_CENTER, facts);
    let (state_text, color) = match &entry.status {
        Status::Failed(_) => ("not refreshed".into(), t.bad),
        Status::Pending | Status::Working => ("updating…".into(), t.dim),
        Status::Done if !fresh => ("outdated".into(), t.warn),
        Status::Done => (entry.priced_at.map(|at| format::ago(at.elapsed().as_secs() as i64)).unwrap_or_default(), t.faint),
    };
    let state_text = ui.painter().text(pos2(right, line), Align2::RIGHT_CENTER, state_text, regular(12.0), color);
    if entry.needs_search(&state.settings) {
        let why = match &entry.status {
            Status::Failed(message) => message.as_str(),
            _ if !fresh => "The search conditions have changed since this price was found",
            _ => "This price is old",
        };
        let again = ui.interact(state_text.expand(4.0), ui.id().with("again"), Sense::click());
        if again.on_hover_text(format!("{why}.\nClick to search again.")).clicked() {
            actions.push(Action::Search(entry.id, entry.custom));
        }
    }

    strip(ui, Rect::from_min_max(pos2(left, card.bottom() - 21.0), pos2(right, card.bottom() - 7.0)), result, state);
}

fn describe(estimate: &Estimate) -> (&'static str, &'static str) {
    match estimate.confidence {
        Confidence::Medium | Confidence::Low if estimate.from_weaker => {
            ("Likely more", "This is the price of waystones weaker than yours, so yours is probably worth more: look at the listings.")
        }
        Confidence::High => ("Reliable", "Several sellers ask about the same for waystones that are not worse"),
        Confidence::Medium => ("Approximate", "The sellers ask rather different prices, or some of their waystones are weaker"),
        Confidence::Low => ("Rough guess", "There are few such waystones, or their prices are far apart"),
        Confidence::None => ("No price", "Nobody is selling anything similar. Loosen the limits below or in the settings."),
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
const COLUMNS: [f32; PROP_COUNT] = [158.0, 196.0, 234.0, 272.0, 310.0];

fn listings(ui: &mut Ui, entry: &Entry, result: &PriceResult, state: &State) {
    let t = theme();
    let all = &result.estimate.comparables;
    if all.is_empty() {
        ui.add_space(6.0);
        let text = if result.estimate.unknown_currency > 0 {
            "All the listings found are priced in currencies without a known exchange rate."
        } else {
            "Nobody is selling anything similar right now. Lower a limit above and search again."
        };
        note(ui, text, t.dim);
        if can_be_loosened(&result.spec) {
            let only = conditions(&result.spec).join(", ");
            note(ui, format!("Only these waystones were searched for: {only}."), t.dim);
            note(ui, "The settings have switches for 8 modifiers and corrupted waystones on the Search tab.", t.dim);
        }
        return;
    }
    let width = ui.available_width();
    let (head, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    let y = head.center().y;
    ui.painter().text(pos2(head.left() + 8.0, y), Align2::LEFT_CENTER, "Price", regular(11.5), t.faint);
    ui.painter().text(pos2(head.right() - 12.0, y), Align2::RIGHT_CENTER, "Listed", regular(11.5), t.faint);
    for (prop, x) in PROPS.iter().zip(COLUMNS) {
        let label = ui.painter().text(pos2(head.left() + x, y), Align2::LEFT_CENTER, prop.short, regular(11.5), t.faint);
        ui.interact(label.expand(4.0), ui.id().with(("head", prop.key)), Sense::hover()).on_hover_text(prop.label);
    }
    ui.painter().hline(head.x_range(), head.bottom(), stroke(1.0, t.line));

    // Set here, because `show_rows` counts with it. Every stone keeps its own scroll position.
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical().id_salt(("listings", entry.id)).auto_shrink([false; 2]).show_rows(ui, 24.0, all.len(), |ui, rows| {
        for i in rows {
            listing(ui, i, &all[i], &entry.stone, state);
        }
    });
}

fn listing(ui: &mut Ui, index: usize, c: &Comparable, own: &Waystone, state: &State) {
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
    for (i, x) in COLUMNS.into_iter().enumerate() {
        let (value, own) = (l.values[i], own.values[i]);
        let text = if value == 0 { "–".to_string() } else { value.to_string() };
        // Whatever is not worse than in the stone being priced stands out.
        let ink = if c.outlier || value == 0 {
            t.faint
        } else if value >= own {
            t.text
        } else {
            t.dim
        };
        p.text(pos2(rect.left() + x, y), Align2::LEFT_CENTER, text, regular(12.5), ink);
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
    });
}

fn modifiers(ui: &mut Ui, entry: &Entry, settings: &Settings, actions: &mut Vec<Action>) {
    let t = theme();
    let lines = &entry.stone.mod_lines;
    if lines.is_empty() {
        ui.add_space(6.0);
        note(ui, "The game copied no modifiers of this waystone.", t.dim);
        return;
    }
    note(ui, "Click a modifier to be warned about it on every waystone.", t.faint);
    ScrollArea::vertical().id_salt(("modifiers", entry.id)).auto_shrink([false; 2]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, line) in lines.iter().enumerate() {
            let marked = settings.warn_mods.contains(&line.template);
            let width = ui.available_width();
            let ink = if marked { t.bad } else { t.text };
            let galley = ui.painter().layout(line.text.clone(), regular(13.0), ink, width - 38.0);
            let size = vec2(width, galley.size().y + 9.0);
            let (_, rect) = ui.allocate_space(size);
            let response = ui.interact(rect, ui.id().with(("modifier", entry.id, i)), Sense::click());
            let fill = match (marked, response.hovered()) {
                (true, _) => t.bad.gamma_multiply(0.14),
                (false, true) => t.hover,
                (false, false) => Color32::TRANSPARENT,
            };
            ui.painter().rect_filled(rect, ROUND, fill);
            if marked || response.hovered() {
                let center: Pos2 = pos2(rect.left() + 14.0, rect.center().y);
                icon(ui.painter(), Icon::Warning, center, 6.0, if marked { t.bad } else { t.faint });
            } else {
                ui.painter().circle_filled(pos2(rect.left() + 14.0, rect.center().y), 2.0, t.faint);
            }
            ui.painter().galley(rect.min + vec2(28.0, 4.5), galley, ink);
            if response.clicked() {
                actions.push(Action::ToggleWarning(line.template.clone()));
            }
        }
    });
}
