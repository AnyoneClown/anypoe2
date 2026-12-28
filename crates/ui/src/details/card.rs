//! The card with the suggested price, and in a few words what the listings it comes from have in common.

use crate::theme::{confidence_color, regular, semibold, theme};
use crate::widgets::{button, confidence_bars, elided, focus_ring, note, price, put, stroke, Icon, Tone};
use crate::{format, place, Action};
use app::{plural, Entry, State, Status};
use eframe::egui::{pos2, vec2, Align, Align2, CursorIcon, Label, Layout, Rect, RichText, Sense, StrokeKind, Ui};
use pricing::{Confidence, Estimate, PriceResult, QuerySpec};
use trade::{currency_names, unix_now, Rates};

pub(super) const CARD: f32 = 88.0;
/// As wide as `59 min ago`.
const AGE: f32 = 59.0;

/// Where the price is, or is going to be.
pub(super) fn card(ui: &mut Ui, height: f32) -> Rect {
    let t = theme();
    let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect(card, 7, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
    card
}

/// The buttons at the right end of the first line of the card.
pub(super) fn card_buttons(ui: &mut Ui, card: Rect, add: impl FnOnce(&mut Ui)) {
    place(ui, pos2(card.right() - 232.0, card.top() + 11.0), vec2(220.0, 28.0), Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        add(ui);
    });
}

/// Nothing has been found yet. It is said in the place of the price.
pub(super) fn waiting(ui: &mut Ui, entry: &Entry, is_for_sale: bool, actions: &mut Vec<Action>) {
    let t = theme();
    let card = card(ui, if entry.item.good().is_some() { super::stack::CARD } else { CARD });
    let (state, color, more) = match &entry.status {
        Status::Failed(why) => ("Could not be priced", t.bad, format::capitalized(why)),
        Status::Working => ("Searching…", t.dim, "It is on its way".into()),
        _ if is_for_sale => ("Queued", t.dim, "What is in the list is priced first".into()),
        _ => ("Queued", t.dim, "The newest item is priced first".into()),
    };
    let left = card.left() + 12.0;
    ui.painter().text(pos2(left, card.top() + 25.0), Align2::LEFT_CENTER, state, semibold(17.0), color);
    let line = Rect::from_min_max(pos2(left, card.top() + 43.0), pos2(card.right() - 12.0, card.top() + 63.0));
    let text = elided(ui.painter(), &more, regular(12.5), t.dim, line.width());
    let cut = text.elided;
    put(ui.painter(), line.left_center(), Align2::LEFT_CENTER, text);
    if cut {
        ui.interact(line, ui.scope_id().with("why"), Sense::hover()).on_hover_text(more);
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
pub(super) fn summary(ui: &mut Ui, entry: &Entry, result: &PriceResult, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let estimate = &result.estimate;
    let rates = state.rates.as_ref();
    let card = card(ui, CARD);
    let (left, right) = (card.left() + 12.0, card.right() - 12.0);
    let fresh = is_fresh(entry);

    // Left: the price and what it is worth in the main currency.
    let line = card.top() + 25.0;
    match &estimate.price {
        Some(suggested) => {
            let ink = if fresh { t.text } else { t.faint };
            let main = price(ui.painter(), pos2(left, line), Align2::LEFT_CENTER, 26.0, &suggested.text(), &suggested.currency, ink);
            let same = format::value(suggested.ex, rates);
            let is_main = matches!(suggested.currency.as_str(), "exalted" | "divine");
            if !is_main || !same.starts_with(&format!("{} ", suggested.amount)) {
                ui.painter().text(pos2(main.right() + 10.0, line + 2.0), Align2::LEFT_CENTER, format!("≈ {same}"), regular(13.5), t.faint);
            }
        }
        None => {
            ui.painter().text(pos2(left, line), Align2::LEFT_CENTER, "No similar listings", semibold(17.0), t.dim);
        }
    }

    // Right: what can be done with it.
    card_buttons(ui, card, |ui| {
        if button(ui, Some(Icon::Open), "Trade", Tone::Plain, true).on_hover_text("Open this search on the trade site").clicked() {
            actions.push(Action::Open(result.url.clone()));
        }
        // The note tells the price of one, however many there are.
        if let Some(one) = result.one(&rates.copied().unwrap_or_default(), &state.settings) {
            let hint = format!("Copy {} to paste into the price note of the item", one.note());
            if button(ui, Some(Icon::Copy), "Note", Tone::Plain, true).on_hover_text(hint).clicked() {
                actions.push(Action::CopyNote(one.note()));
            }
        }
    });

    let line = card.top() + 53.0;
    let (confidence, why) = describe(estimate, entry.item.noun(), rates);
    let mut facts = Vec::new();
    if let Some(suggested) = &estimate.price {
        // What an equal one costs tells how much more this may be worth, so it is the last thing to be left out.
        if let Some(ex) = estimate.cheapest_equal.filter(|_| estimate.from_weaker) {
            facts.push(format!("equal: from {}", format::value(ex, rates)));
        }
        let used = estimate.comparables.iter().filter(|c| !c.outlier).count().min(state.settings.sample as usize);
        let all_weaker = estimate.comparables.iter().filter(|c| !c.outlier).take(used).all(|c| c.weaker);
        let who = if all_weaker { "weaker:".to_string() } else { format!("{} at", plural(used, "seller")) };
        // The sellers ask for one, however many there are.
        let one = result.one(&rates.copied().unwrap_or_default(), &state.settings).filter(|_| result.count > 1);
        if let Some(one) = &one {
            facts.push(format!("{} × {} {}", result.count, one.text(), currency_names(&one.currency).0));
        }
        facts.push(format!("{who} {}", format::range_of(one.as_ref().unwrap_or(suggested), rates)));
    }
    if let Some(total) = result.total {
        facts.push(format!("{total}{} listed", if total >= trade::MOST_COUNTED { "+" } else { "" }));
    }
    state_line(ui, (left, right), line, entry, (Some(estimate.confidence), confidence, &why), &facts, actions);
    strip(ui, Rect::from_min_max(pos2(left, card.bottom() - 21.0), pos2(right, card.bottom() - 7.0)), result, state);
}

/// The conditions have not changed since the price was found, and no other one is on its way.
pub(super) fn is_fresh(entry: &Entry) -> bool {
    entry.status == Status::Done && !entry.is_outdated()
}

/// One line between these edges: how much the price can be trusted and why, what is known besides, and how old it is. Of
/// what the sellers ask nobody has to be told how far it can be trusted.
pub(super) fn state_line(
    ui: &Ui,
    (left, right): (f32, f32),
    y: f32,
    entry: &Entry,
    (confidence, word, why): (Option<Confidence>, &str, &str),
    facts: &[String],
    actions: &mut Vec<Action>,
) {
    let (t, p) = (theme(), ui.painter());
    let (start, ink) = match confidence {
        Some(confidence) => {
            confidence_bars(p, pos2(left, y + 5.0), 10.0, confidence);
            (left + 20.0, confidence_color(confidence))
        }
        None => (left, t.dim),
    };
    let label = p.text(pos2(start, y), Align2::LEFT_CENTER, word, regular(12.5), ink);
    ui.interact(label.expand(4.0), ui.scope_id().with("confidence"), Sense::hover()).on_hover_text(why);
    let fresh = is_fresh(entry);
    let (state_text, color) = match &entry.status {
        Status::Failed(_) => ("not refreshed".into(), t.bad),
        Status::Pending | Status::Working => ("updating…".into(), t.dim),
        Status::Choosing => (String::new(), t.dim),
        Status::Done if !fresh => ("outdated".into(), t.warn),
        Status::Done => (entry.priced_at.map(|at| format::ago(unix_now() - at)).unwrap_or_default(), t.faint),
    };
    let state_text = p.text(pos2(right, y), Align2::RIGHT_CENTER, state_text, regular(12.0), color);
    // Whole ones only: what is cut may be the very number that matters. There is always room for the longest age, or one
    // of them would leave by itself when the price gets older.
    let end = state_text.left().min(right - AGE) - 10.0;
    let room = Rect::from_min_max(pos2(label.right() + 7.0, label.top()), pos2(end, label.bottom()));
    let line = |count: usize| {
        let text: String = facts[..count].iter().map(|fact| format!("·  {fact}  ")).collect();
        p.layout_no_wrap(text.trim_end().into(), regular(12.5), t.dim)
    };
    let count = (1..=facts.len()).rev().find(|count| line(*count).size().x <= room.width()).unwrap_or(0);
    put(p, room.left_center(), Align2::LEFT_CENTER, line(count));
    if count < facts.len() {
        ui.interact(room, ui.scope_id().with("facts"), Sense::hover()).on_hover_ui(|ui| {
            for fact in facts {
                note(ui, fact, t.text);
            }
        });
    }
    if entry.needs_search() {
        let why = match &entry.status {
            Status::Failed(message) => format::capitalized(message),
            _ if !fresh => "The search conditions have changed since this price was found".into(),
            _ => "This price is old".into(),
        };
        let again = ui.interact(state_text.expand(4.0), ui.scope_id().with("again"), Sense::click());
        // It looks like the other links as soon as the mouse is there.
        if again.hovered() {
            p.hline(state_text.x_range(), state_text.bottom(), stroke(1.0, color));
            ui.set_cursor_icon(CursorIcon::PointingHand);
        }
        focus_ring(ui, state_text.expand(1.0), &again);
        if again.on_hover_text(format!("{why}.\nClick to search again.")).clicked() {
            actions.push(Action::Search(entry.id, entry.custom.clone()));
        }
    }
}

fn describe(estimate: &Estimate, noun: &str, rates: Option<&Rates>) -> (&'static str, String) {
    let waits = estimate.waiting.map(|waiting| {
        let time = match waiting.seconds / 60 {
            minutes @ ..60 => plural(minutes as usize, "minute"),
            minutes @ 60..2880 => plural(minutes as usize / 60, "hour"),
            minutes => plural(minutes as usize / 1440, "day"),
        };
        let asked = format::value(waiting.ex, rates);
        let why = format!("One that is not worse has been for sale for {asked} for {time}, and nobody has bought it.");
        // A cheap item may cost the same, because prices are whole numbers.
        let is_lower = estimate.price.as_ref().is_some_and(|price| price.ex < waiting.ex);
        if is_lower {
            format!("{why}\nSo this price is a little lower: the cheapest one is bought first.")
        } else {
            why
        }
    });
    if let Some(why) = waits.as_ref().filter(|_| estimate.waiting.is_some_and(|waiting| waiting.is_unsold())) {
        return ("Sells slowly", why.clone());
    }
    let (confidence, why) = match estimate.confidence {
        Confidence::Medium | Confidence::Low if estimate.from_weaker => {
            let why = "so yours is probably worth more: look at the listings.";
            ("Likely more", format!("This is the price of {noun}s weaker than yours, {why}"))
        }
        Confidence::High => ("Reliable", format!("Several sellers ask about the same for {noun}s that are not worse")),
        Confidence::Medium => ("Approximate", format!("The sellers ask rather different prices, or some of their {noun}s are weaker")),
        Confidence::Low => ("Rough guess", format!("There are few such {noun}s, or their prices are far apart")),
        Confidence::None => ("No price", "Nobody is selling anything similar. Loosen the limits below or in the settings.".into()),
    };
    (confidence, waits.map_or(why.clone(), |waits| format!("{why}.\n{waits}")))
}

/// All the listings on one line from cheap to expensive: it shows at a glance whether the sellers agree.
pub(super) fn strip(ui: &Ui, area: Rect, result: &PriceResult, state: &State) {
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
    let is_quote = result.estimate.is_quote;
    let one = result.one(&state.rates.unwrap_or_default(), &state.settings);
    if let Some(suggested) = one.filter(|_| !is_quote) {
        p.vline(x(suggested.ex), area.y_range(), stroke(2.0, t.text));
    }
    ui.interact(area, ui.scope_id().with("strip"), Sense::hover()).on_hover_ui(|ui| {
        note(ui, "Listings from the cheapest to the most expensive", t.text);
        if is_quote {
            note(ui, "Bright dots are the cheapest sellers.", t.dim);
        } else {
            note(ui, "Bright dots are the cheapest sellers; the vertical line is the suggestion.", t.dim);
        }
        if all.iter().any(|c| c.outlier) {
            note(ui, "Red rings are suspiciously cheap and are left out.", t.dim);
        }
    });
}

/// What the listings have in common besides the limits in the tiles.
pub(super) fn conditions(spec: &QuerySpec) -> Vec<&'static str> {
    let corrupted = spec.corrupted.map(|yes| if yes { "corrupted" } else { "not corrupted" });
    let others = [(spec.target.eight_mods, "8+ modifiers"), (spec.identified == Some(false), "unidentified")];
    others.into_iter().filter(|(on, _)| *on).map(|(_, text)| text).chain(corrupted).collect()
}

/// Where one of these conditions can be turned off, if the settings have a switch for it.
pub(super) fn switches(spec: &QuerySpec) -> Option<&'static str> {
    let on = spec.target.eight_mods || spec.corrupted.is_some();
    let waystone = spec.target.tier.is_some();
    on.then_some(if waystone {
        "The switches for 8 modifiers and corrupted items are in the settings, on the Search tab."
    } else {
        "The switch for corrupted items is in the settings, on the Search tab."
    })
}

/// What the listings have in common, or what is wrong with them.
pub(super) fn about_search(ui: &mut Ui, entry: &Entry, result: &PriceResult) {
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
