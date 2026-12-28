//! A stack of something that is exchanged in the game: what it is worth, and what every currency brings for it.

use super::card::{card, card_buttons, is_fresh, state_line};
use crate::theme::{regular, semibold, theme};
use crate::widgets::{button, price, stroke, Icon, Tone};
use crate::{format, Action};
use app::{Entry, State};
use eframe::egui::{pos2, vec2, Align2, ScrollArea, Sense, Ui};
use pricing::{Confidence, PriceResult, Stack};
use trade::currency_names;

/// The card is as high before the price comes.
pub(super) const CARD: f32 = 118.0;
/// The last line of the card, with how sure the price is.
const STRIP: f32 = 30.0;
const ROW: f32 = 40.0;

fn hours(stack: &Stack) -> String {
    if stack.hours == 1 {
        "the last hour".into()
    } else {
        format!("the last {} hours", stack.hours)
    }
}

pub(super) fn exchanged(ui: &mut Ui, entry: &Entry, result: &PriceResult, stack: &Stack, state: &State, actions: &mut Vec<Action>) {
    summary(ui, entry, result, stack, state, actions);
    if stack.traded.pairs().next().is_some() {
        ui.add_space(4.0);
        // A low panel has no room for all of it.
        let area = ScrollArea::vertical().id_salt(("exchanged", entry.id)).auto_shrink([false; 2]).min_scrolled_height(0.0);
        area.show(ui, |ui| offers(ui, stack, state));
    }
}

/// What all of it is worth, and below it what one is and how much that can be trusted.
fn summary(ui: &mut Ui, entry: &Entry, result: &PriceResult, stack: &Stack, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let card = card(ui, CARD);
    let (left, right, line) = (card.left() + 12.0, card.right() - 12.0, card.bottom() - STRIP);
    ui.painter().hline(card.x_range().shrink(1.0), line, stroke(1.0, t.line.gamma_multiply(0.6)));
    let (first, second) = (card.top() + 31.0, card.top() + 67.0);
    let rates = state.rates.unwrap_or_default();
    let p = ui.painter();
    if let Some(all) = &result.estimate.price {
        let ink = if is_fresh(entry) { t.text } else { t.faint };
        price(p, pos2(left, first), Align2::LEFT_CENTER, 28.0, &all.text(), &all.currency, ink);
        let mut end = left;
        if let Some(one) = result.one(&rates, &state.settings).filter(|_| stack.count > 1) {
            let text = format!("{} × {} {}", stack.count, one.text(), currency_names(&one.currency).0);
            end = p.text(pos2(left, second), Align2::LEFT_CENTER, text, regular(13.5), t.dim).right() + 12.0;
        }
        let same = format::same(all, stack.count, &rates);
        if let Some(same) = same {
            p.text(pos2(end, second), Align2::LEFT_CENTER, format!("≈ {same}"), regular(13.5), t.faint);
        }
    } else {
        p.text(pos2(left, first), Align2::LEFT_CENTER, "Nobody exchanges it", semibold(18.0), t.dim);
        p.text(pos2(left, second), Align2::LEFT_CENTER, format!("{} in the stack", stack.count), regular(13.5), t.faint);
    }
    card_buttons(ui, card, |ui| {
        let hint = "Open the page of the trade site where everything is exchanged";
        if button(ui, Some(Icon::Open), "Trade", Tone::Plain, true).on_hover_text(hint).clicked() {
            actions.push(Action::Open(result.url.clone()));
        }
    });

    let amount = stack.traded.amount();
    let confidence = result.estimate.confidence;
    let why = format!("Players have exchanged {amount:.0} of these in {}", hours(stack));
    let (word, facts) = if amount > 0.0 {
        (confidence.word().into(), vec![format!("{amount:.0} exchanged in {}", hours(stack))])
    } else if confidence == Confidence::None {
        (format!("No trades in {}", hours(stack)), Vec::new())
    } else {
        (confidence.word().into(), Vec::new())
    };
    state_line(ui, (left, right), line + STRIP / 2.0, entry, (Some(confidence), &word, &why), &facts, actions);
}

/// What the stack brings in every currency, and by how much the others are worse than the best one. They always stand in
/// the same order.
fn offers(ui: &mut Ui, stack: &Stack, state: &State) {
    let t = theme();
    let width = ui.available_width();
    let (head, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    ui.painter().text(head.left_center(), Align2::LEFT_CENTER, "What you get for it", semibold(13.5), t.text);

    let rates = state.rates.unwrap_or_default();
    let (best, worth) = (stack.best(&rates), stack.offers(&rates).collect::<Vec<_>>());
    let (left, right) = (head.left() + 12.0, head.right() - 12.0);
    let [each, less] = [0.4, 0.62].map(|part| head.left() + width * part);
    let (names, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    let is_stack = stack.count > 1;
    let all = if is_stack { format!("All {}", stack.count) } else { "One".into() };
    let (y, p) = (names.center().y, ui.painter());
    p.text(pos2(left, y), Align2::LEFT_CENTER, all, regular(12.0), t.faint);
    if is_stack {
        p.text(pos2(each, y), Align2::LEFT_CENTER, "One", regular(12.0), t.faint);
    }
    if best.is_some() || stack.traded.pairs().any(|(_, one, _)| !stack.brings_one(one)) {
        p.text(pos2(less, y), Align2::LEFT_CENTER, "Difference", regular(12.0), t.faint);
    }
    p.text(pos2(right, y), Align2::RIGHT_CENTER, "Exchanged", regular(12.0), t.faint);

    for (currency, one, amount) in stack.traded.pairs() {
        let (row, response) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
        let (y, p) = (row.center().y, ui.painter());
        let is_best = best.is_some_and(|(name, _)| name == currency);
        if is_best {
            p.rect_filled(row, 5, t.selected.gamma_multiply(0.6));
        } else {
            p.hline(row.x_range(), row.top(), stroke(1.0, t.line.gamma_multiply(0.5)));
        }
        let all = format::exact(one * stack.count as f64);
        price(p, pos2(left, y), Align2::LEFT_CENTER, 16.0, &all, currency, t.text);
        if is_stack {
            let one = format!("{} {}", format::exact(one), currency_names(currency).0);
            p.text(pos2(each, y), Align2::LEFT_CENTER, one, regular(13.5), t.dim);
        }
        let worth = worth.iter().find(|(name, _)| *name == currency).map(|(_, worth)| *worth);
        let (text, ink) = match (best, worth) {
            _ if is_best => ("best".into(), t.good),
            _ if !stack.brings_one(one) => ("less than 1".into(), t.faint),
            (Some((_, best)), Some(worth)) => (format!("−{:.1}%", (1.0 - worth / best) * 100.0), t.faint),
            _ => (String::new(), t.faint),
        };
        p.text(pos2(less, y), Align2::LEFT_CENTER, text, regular(13.0), ink);
        p.text(pos2(right, y), Align2::RIGHT_CENTER, format!("{amount:.0}"), regular(13.0), t.dim);
        if let Some(rate) = rates.get(currency) {
            let mut hint = format!("One brings {} here", format::each(one * rate, Some(&rates)));
            if !stack.brings_one(one) {
                hint += ".\nThe exchange gives only whole orbs, so it takes a larger stack to get one.";
            }
            response.on_hover_text(hint);
        }
    }
}
