//! The last thirty days: how many maps and deaths there were on every one of the last ones, which level goes best, and
//! what was in the maps.

use super::{card, day_name, deaths, died, stats, within, DAYS};
use crate::theme::{regular, semibold, theme};
use crate::widgets::{stroke, ROUND};
use app::{plural, Maps};
use eframe::egui::{pos2, vec2, Align2, Color32, Rect, Sense, Ui};
use journal::{by_level, by_met, clock, date, day, since, span, usual, Run};

const DAY: i64 = 86_400;
/// There is room for so many days.
const SHOWN: i64 = 14;
/// The highest bar of the maps, and as much as there is for the deaths below it.
const ABOVE: f32 = 84.0;
const BELOW: f32 = 38.0;
/// With fewer maps than this a level tells nothing.
const ENOUGH: usize = 5;
/// More than one death in so many maps is worth a look.
const MANY_DEATHS: usize = 10;

pub(super) fn days(ui: &mut Ui, maps: &Maps, now: i64) {
    // The one the player is in has no time yet.
    let runs = since(maps.played.finished(), now - DAYS);
    let tells_deaths = maps.played.tells_deaths;
    within(ui, |ui| {
        summary(ui, runs, tells_deaths, now);
        let all = by_level(runs);
        let has_enough = all.iter().any(|level| level.maps >= ENOUGH);
        let shown = all.iter().filter(|level| level.maps >= ENOUGH || !has_enough);
        let rows = shown.map(|level| Row {
            name: level.level.to_string(),
            beside: tier(level.level),
            maps: level.maps,
            usual: level.usual,
            deadly: level.deadly,
        });
        let rows: Vec<_> = rows.collect();
        let mut hint: String =
            "The level of the monsters. The tier is that of a plain waystone:\nan irradiated map of the tier below has the same level."
                .into();
        if rows.len() < all.len() {
            hint += "\nA level with fewer than five maps is left out.";
        }
        table(ui, "Area level", &hint, &rows, tells_deaths);
        let met = by_met(runs);
        let rows = met.iter().map(|met| Row {
            name: met.name.into(),
            beside: String::new(),
            maps: met.maps,
            usual: met.usual,
            deadly: met.deadly,
        });
        let hint = "Only what the log has told: a character has spoken, or you have gone down into an abyss. \
                    There may have been more of them than are counted here.";
        table(ui, "What was in them", hint, &rows.collect::<Vec<_>>(), tells_deaths);
    });
}

fn summary(ui: &mut Ui, runs: &[Run], tells_deaths: bool, now: i64) {
    let t = theme();
    let count = runs.iter().filter(|run| run.is_map).count();
    let seconds: u32 = runs.iter().map(|run| run.seconds).sum();
    let inside = card(ui, 230.0);
    let all = [
        (
            count.to_string(),
            if count == 1 { "map" } else { "maps" },
            "In the last 30 days. The bars below are only the last 14 of them.",
            t.text,
        ),
        (usual(runs).map_or("–".into(), clock), "usual map", "Half of the maps were quicker, and half were slower", t.text),
        (span(seconds), "in maps", "With the towers, the last bosses and everything else that is entered like a map", t.text),
        died(deaths(runs), tells_deaths),
    ];
    stats(ui, inside, inside.top() + 9.0, all);
    chart(ui, Rect::from_min_max(pos2(inside.left(), inside.top() + 62.0), pos2(inside.right(), inside.bottom() - 9.0)), runs, now);
}

/// The maps of every day upwards and the deaths downwards.
fn chart(ui: &Ui, place: Rect, runs: &[Run], now: i64) {
    let t = theme();
    let p = ui.painter();
    let first = day(now) - SHOWN + 1;
    let mut counts = [(0usize, 0usize); SHOWN as usize];
    for run in runs {
        // A map belongs to the day on which it was left.
        if let Some(count) = usize::try_from(day(run.ended) - first).ok().and_then(|number| counts.get_mut(number)) {
            count.0 += run.is_map as usize;
            count.1 += run.deaths as usize;
        }
    }
    let ground = place.top() + 14.0 + ABOVE;
    p.hline(place.x_range(), ground + 0.5, stroke(1.0, t.line));
    let most = counts.iter().map(|count| count.0).max().unwrap_or_default().max(10) as f32;
    let step = place.width() / SHOWN as f32;
    let width = 22.0;
    for (number, (maps, deaths)) in counts.into_iter().enumerate() {
        let column = Rect::from_min_size(pos2(place.left() + number as f32 * step, place.top()), vec2(step, place.height()));
        let x = column.center().x;
        let is_today = number + 1 == counts.len();
        let response = ui.interact(column, ui.scope_id().with(("day", number)), Sense::hover());
        let ink = if response.hovered() || is_today { t.accent } else { t.accent.lerp_to_gamma(t.surface, 0.5) };
        let height = maps as f32 / most * ABOVE;
        if maps > 0 {
            let bar = Rect::from_min_max(pos2(x - width / 2.0, ground - height.max(2.0)), pos2(x + width / 2.0, ground));
            p.rect_filled(bar, 2, ink);
            p.text(pos2(x, bar.top() - 8.0), Align2::CENTER_CENTER, maps, semibold(12.0), t.text);
        }
        if deaths > 0 {
            let height = (deaths as f32 / most * ABOVE).clamp(2.0, BELOW - 18.0);
            let bar = Rect::from_min_size(pos2(x - width / 2.0, ground + 1.0), vec2(width, height));
            p.rect_filled(bar, 2, t.bad.lerp_to_gamma(t.surface, 0.35));
            p.text(pos2(x, bar.bottom() + 9.0), Align2::CENTER_CENTER, deaths, regular(12.0), t.bad);
        }
        let at = (first + number as i64) * DAY;
        let color = if is_today { t.accent } else { t.faint };
        p.text(pos2(x, place.bottom() - 7.0), Align2::CENTER_CENTER, date(at).0, regular(12.0), color);
        if maps + deaths > 0 {
            response.on_hover_text(format!("{}: {}, {}", day_name(at, now), plural(maps, "map"), plural(deaths, "death")));
        }
    }
}

/// What a waystone of which tier leads there, as far as the level alone tells it.
fn tier(level: u32) -> String {
    match level {
        65..=80 => format!("T{}", level - 64),
        81.. => "above T16".into(),
        _ => String::new(),
    }
}

struct Row {
    name: String,
    beside: String,
    maps: usize,
    usual: u32,
    /// How many of them have killed the player.
    deadly: usize,
}

fn table(ui: &mut Ui, title: &str, hint: &str, rows: &[Row], tells_deaths: bool) {
    let t = theme();
    let Some(most) = rows.iter().map(|row| row.maps).max() else { return };
    ui.add_space(6.0);
    // Where the maps begin, and where the other two end.
    let columns = |rect: Rect| [rect.left() + rect.width() * 0.32 + 12.0, rect.left() + rect.width() * 0.83, rect.right() - 12.0];
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let p = ui.painter();
    let y = rect.center().y;
    p.text(pos2(rect.left() + 2.0, y), Align2::LEFT_CENTER, title, semibold(14.0), t.text);
    let [maps, usual, deadly] = columns(rect);
    p.text(pos2(maps, y), Align2::LEFT_CENTER, "Maps", regular(12.5), t.faint);
    p.text(pos2(usual, y), Align2::RIGHT_CENTER, "Usual", regular(12.5), t.faint);
    p.text(pos2(deadly, y), Align2::RIGHT_CENTER, "Died in", regular(12.5), t.faint);
    response.on_hover_text(hint);
    for row in rows {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, ROUND, if response.hovered() { t.hover } else { t.surface });
        let y = rect.center().y;
        let [maps, usual, deadly] = columns(rect);
        let name = p.text(pos2(rect.left() + 12.0, y), Align2::LEFT_CENTER, &row.name, semibold(13.5), t.text);
        p.text(pos2(name.right() + 7.0, y), Align2::LEFT_CENTER, &row.beside, regular(12.5), t.faint);
        let width = (row.maps as f32 / most as f32 * 110.0).max(3.0);
        p.rect_filled(Rect::from_min_size(pos2(maps, y - 3.0), vec2(width, 6.0)), 3, t.accent.lerp_to_gamma(t.surface, 0.5));
        p.text(pos2(maps + width + 8.0, y), Align2::LEFT_CENTER, row.maps, regular(13.5), t.text);
        p.text(pos2(usual, y), Align2::RIGHT_CENTER, clock(row.usual), regular(13.5), t.text);
        let is_deadly = row.maps >= MANY_DEATHS && row.deadly * MANY_DEATHS > row.maps;
        let (word, ink): (String, Color32) = match tells_deaths {
            true => (row.deadly.to_string(), if is_deadly { t.bad } else { t.faint }),
            false => ("–".into(), t.faint),
        };
        p.text(pos2(deadly, y), Align2::RIGHT_CENTER, word, regular(13.5), ink);
        if row.deadly > 0 {
            response.on_hover_text(format!("You have died in {} of {}", row.deadly, plural(row.maps, "map")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_above_the_last_tier_has_none() {
        assert_eq!([64, 65, 80, 81, 82].map(tier), ["", "T1", "T16", "above T16", "above T16"]);
    }
}
