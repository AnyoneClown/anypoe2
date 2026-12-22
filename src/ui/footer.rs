//! The lines below the list: what is going on, what everything is worth, and the main buttons.

use super::theme::{semibold, theme};
use super::widgets::{button, link, note, segmented, Icon, Tone};
use super::{format, proxies, Action, SIDE};
use crate::app::{count, State};
use crate::net::Health;
use crate::settings::{Choice, Sort};
use eframe::egui::{vec2, Align, Label, Layout, Rect, RichText, Ui};
use std::time::Instant;

pub fn footer(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let queued = state.entries.iter().filter(|e| e.is_queued()).count();
    // A thin line along the top edge shows how much of the list is priced.
    if queued > 0 {
        let edge = ui.max_rect().expand2(vec2(SIDE as f32, 8.0));
        let done = (state.entries.len() - queued) as f32 / state.entries.len() as f32;
        let bar = Rect::from_min_size(edge.min, vec2(edge.width(), 2.0));
        ui.painter().rect_filled(bar, 0, t.line);
        ui.painter().rect_filled(bar.with_max_x(edge.left() + edge.width() * done.max(0.03)), 0, t.accent);
    }

    // The line keeps its height whatever is written on it, so the panel does not jump.
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 20.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(20.0);
        if let Some(notice) = &state.notice {
            if notice.undo {
                ui.scope(|ui| {
                    // Room for the button after a long name.
                    ui.set_max_width(ui.available_width() - 45.0);
                    ui.add(Label::new(RichText::new(&notice.text).size(12.5).color(t.text)).truncate());
                });
                if link(ui, "Undo").clicked() {
                    actions.push(Action::Undo);
                }
            } else {
                let text = RichText::new(&notice.text).size(12.5).color(t.warn);
                ui.add(Label::new(text).truncate()).on_hover_text(&notice.text);
            }
            return;
        }
        let waiting = state.waiting_until.and_then(|t| t.checked_duration_since(Instant::now())).map(|d| d.as_secs() + 1);
        let has = |health: fn(&Health) -> bool| state.network.routes.iter().any(|r| health(&r.health));
        let works = has(|h| *h == Health::Works);
        let limited = |until: Option<Instant>| until.is_some_and(|until| until > Instant::now());
        let free = state.network.routes.iter().any(|r| r.health == Health::Works && !limited(r.limited_until));
        let status = match waiting {
            // The queue looks every moment whether a check has ended, so there is nothing to count down.
            _ if queued > 0 && !free && has(|h| *h == Health::Checking) => format!("Checking the proxies, {queued} waiting"),
            Some(left) if queued > 0 && (state.trade_problem.is_some() || !works) => {
                format!("Next try in {}, {queued} waiting", format::countdown(left))
            }
            Some(left) if queued > 0 => format!("Trade limit: {} left, {queued} waiting", format::countdown(left)),
            _ if queued > 0 => format!("Pricing, {queued} left"),
            _ if state.entries.is_empty() => String::new(),
            _ if state.group().is_some() => format!("{} of {}", state.shown().len(), count(&state.entries)),
            _ => count(&state.entries),
        };
        note(ui, status, t.dim).on_hover_ui(|ui| proxies::summary(ui, state));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (priced, total) = state.total();
            if priced > 0 {
                ui.label(RichText::new(format!("≈ {}", format::value(total, state.rates.as_ref()))).font(semibold(14.0)).color(t.accent));
                note(ui, format!("{priced} priced"), t.dim);
            }
        });
    });
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some(sort) = segmented(ui, Sort::ALL, state.settings.sort, None) {
            actions.push(Action::Sort(sort));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let any = !state.entries.is_empty();
            if button(ui, Some(Icon::Trash), "Clear", Tone::Danger, any).clicked() {
                actions.push(Action::Clear);
            }
            if button(ui, Some(Icon::Paste), "Paste", Tone::Plain, true)
                .on_hover_text("Add a waystone or a tablet copied in the game with Ctrl+C")
                .clicked()
            {
                actions.push(Action::Paste);
            }

            let outdated = state.entries.iter().any(|e| !e.is_queued() && e.is_outdated());
            let count = state.entries.iter().filter(|e| e.needs_search()).count();
            let (tone, hint) = match count {
                _ if outdated => (Tone::Accent, "The search conditions have changed since some prices were found"),
                0 if queued < state.entries.len() => (Tone::Plain, "All prices are less than 10 minutes old"),
                _ => (Tone::Plain, "Look again for prices that are old or were not found"),
            };
            let text = if count > 0 { format!("Reprice {count}") } else { "Reprice".into() };
            if button(ui, Some(Icon::Refresh), &text, tone, count > 0).on_hover_text(hint).clicked() {
                actions.push(Action::Reprice);
            }
        });
    });
}
