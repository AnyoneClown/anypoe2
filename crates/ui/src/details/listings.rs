//! The Listings tab: a table of everything the item was compared with.

use super::card::{conditions, switches};
use crate::format;
use crate::theme::{regular, semibold, theme};
use crate::widgets::{icon, note, price, stroke, Icon};
use app::{plural, Entry, State};
use eframe::egui::{pos2, vec2, Align2, RichText, ScrollArea, Sense, Ui};
use item::{Limits, Measure};
use pricing::{Comparable, PriceResult};
use trade::{currency_names, unix_now};

/// Where the columns begin; the last one is aligned to the right edge.
const COLUMNS: [f32; 5] = [158.0, 196.0, 234.0, 272.0, 310.0];
/// The same for a rare item, whose heads are words.
const WIDE: [f32; 5] = [158.0, 198.0, 238.0, 278.0, 318.0];
/// With one column less there is more room for each.
const WIDER: [f32; 4] = [158.0, 208.0, 258.0, 308.0];

fn columns(measures: &[(Measure, i32)]) -> &'static [f32] {
    let is_gear = measures.iter().any(|(measure, _)| measure.of_gear().is_some());
    match measures.len() {
        _ if !is_gear => &COLUMNS,
        ..=4 => &WIDER,
        _ => &WIDE,
    }
}

pub(super) fn listings(ui: &mut Ui, entry: &Entry, result: &PriceResult, state: &State) {
    let t = theme();
    let all = &result.estimate.comparables;
    if all.is_empty() {
        ui.add_space(6.0);
        // A low panel has no room for all of it.
        ScrollArea::vertical().id_salt(("nothing", entry.id)).min_scrolled_height(0.0).show(ui, |ui| {
            let text = if result.estimate.unknown_currency > 0 {
                "All the listings found are priced in currencies without a known exchange rate."
            } else {
                match entry.item.gear() {
                    Some(_) => {
                        "Nobody is selling anything with all of that right now. Choose less or lower a limit above, and search again."
                    }
                    None => "Nobody is selling anything similar right now. Loosen a limit above or turn it off, and search again.",
                }
            };
            // Trade counts what the player sells too.
            let has_own = result.estimate.own_listings > 0;
            note(ui, if has_own { text.replace("Nobody is", "Nobody else is") } else { text.into() }, t.dim);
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
    // Of something with many modifiers only those have a column that the player has chosen.
    let is_gear = entry.item.gear().is_some();
    let measures: Limits = if is_gear { result.own.clone() } else { entry.item.measures() };
    for ((measure, _), x) in measures.iter().zip(columns(&measures)) {
        let label = ui.painter().text(pos2(head.left() + *x, y), Align2::LEFT_CENTER, format::code(*measure), regular(11.5), t.faint);
        ui.interact(label.expand(4.0), ui.id().with(("head", measure)), Sense::hover()).on_hover_text(measure.label());
    }
    ui.painter().hline(head.x_range(), head.bottom(), stroke(1.0, t.line));

    // Set here, because `show_rows` counts with it. Every item keeps its own scroll position.
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical().id_salt(("listings", entry.id)).auto_shrink([false; 2]).show_rows(ui, 24.0, all.len(), |ui, rows| {
        for i in rows {
            listing(ui, i, &all[i], &measures, result.found_at, state);
        }
    });
}

fn listing(ui: &mut Ui, index: usize, c: &Comparable, own: &[(Measure, i32)], found_at: i64, state: &State) {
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
        // Not through the picture of the currency, which is 20 points wide.
        cell.hline(drawn.left()..=drawn.right() - 24.0, y, stroke(1.0, t.bad));
    } else if !matches!(l.currency.as_str(), "exalted" | "divine") {
        cell.text(pos2(drawn.right() + 7.0, y), Align2::LEFT_CENTER, format::value(c.ex, state.rates.as_ref()), regular(11.5), t.faint);
    }
    for ((measure, own), x) in own.iter().zip(columns(own)) {
        let value = l.value(*measure).filter(|value| *value != 0 || !matches!(measure, Measure::Property(_)));
        // Whatever is not worse than in the item being priced stands out.
        let ink = match value {
            Some(value) if !c.outlier && measure.is_within(value, *own) => t.text,
            Some(_) if !c.outlier => t.dim,
            _ => t.faint,
        };
        let place = pos2(rect.left() + *x, y);
        match value {
            Some(_) if measure.is_flag() => icon(p, Icon::Check, place + vec2(5.0, 0.0), 4.5, ink),
            Some(value) => {
                let text = if measure.of_gear().is_some() { format::narrow(value) } else { value.to_string() };
                p.text(place, Align2::LEFT_CENTER, text.replace('-', "−"), regular(12.5), ink);
            }
            None => drop(p.text(place, Align2::LEFT_CENTER, "–", regular(12.5), ink)),
        }
    }
    let age = l.indexed.map(|at| format::ago(unix_now() - at)).unwrap_or_default();
    // Since then nobody has looked whether it is still there.
    let unsold = c.unsold_days(found_at).filter(|_| !c.outlier);
    let ink = if unsold.is_some() { t.warn } else { t.dim };
    let age = p.text(pos2(rect.right() - 12.0, y), Align2::RIGHT_CENTER, age, regular(12.0), ink);
    let (kind, how) = if l.instant { (Icon::Instant, "Instant buyout") } else { (Icon::Person, "Sold in person") };
    icon(p, kind, pos2(age.left() - 10.0, y), 4.5, t.faint);

    response.on_hover_ui(|ui| {
        ui.label(RichText::new(&l.seller).font(semibold(13.5)).color(t.text));
        let worth = format::value(c.ex, state.rates.as_ref());
        note(ui, format!("{} {}, worth {worth}", format::number(l.amount), currency_names(&l.currency).1), t.dim);
        note(ui, if l.corrupted { format!("{how} · Corrupted") } else { how.to_string() }, t.dim);
        if c.outlier {
            note(ui, "Suspiciously cheap, so it does not affect the price", t.bad);
        }
        if let Some(days) = unsold {
            note(ui, format!("Nobody has bought it for {}", plural(days as usize, "day")), t.warn);
        }
        for line in &l.lines {
            note(ui, line, t.text);
        }
        // The columns have no room for the names, and a listing may have modifiers this tablet lacks.
        let is_named = |measure: &Measure| matches!(measure, Measure::Uses | Measure::Modifier(_));
        for (measure, value) in l.values.iter().filter(|(measure, _)| is_named(measure)) {
            let known = own.iter().any(|(own, _)| own == measure);
            let value = if measure.is_flag() { String::new() } else { format!("  {}", format::measure(*measure, *value)) };
            note(ui, format!("{}{value}", measure.label()), if known { t.text } else { t.dim });
        }
    });
}
