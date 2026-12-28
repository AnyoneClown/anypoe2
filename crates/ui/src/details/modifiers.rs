//! The Modifiers tab. A click leaves a modifier out of the search, or marks it as a dangerous one.

use crate::theme::{regular, theme};
use crate::widgets::{focus_ring, icon, note, put, Icon, ROUND};
use crate::Action;
use app::Entry;
use eframe::egui::{pos2, vec2, Align2, Color32, Painter, Pos2, ScrollArea, Sense, Ui};
use item::Measure;
use settings::Settings;

/// `scrolls`: the whole of it is in something that scrolls already.
pub(super) fn modifiers(ui: &mut Ui, entry: &Entry, settings: &Settings, scrolls: bool, actions: &mut Vec<Action>) {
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
    let mut rows = |ui: &mut Ui| {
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
            let response = ui.interact(rect, ui.scope_id().with(("modifier", entry.id, i)), sense);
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
            focus_ring(ui, rect.shrink(2.5), &response);
            if response.clicked() {
                actions.push(match measure {
                    Some(measure) => Action::ToggleModifier(entry.id, measure),
                    None => Action::ToggleWarning(line.template.clone()),
                });
            }
        }
    };
    if scrolls {
        return rows(ui);
    }
    ScrollArea::vertical().id_salt(("modifiers", entry.id)).auto_shrink([false; 2]).show(ui, rows);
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
