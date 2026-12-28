//! The maps since the player has sat down to play: what they took, when they were, and a row for every one of them.

use super::{bosses, card, day_name, deaths, name, scroll_to, spot, stats, within, INSIDE};
use crate::theme::{regular, semibold, theme};
use crate::widgets::{elided, focus_ring, follow_keyboard, pieces, put, stroke, ROUND};
use app::{plural, Maps};
use eframe::egui::{pos2, vec2, Align2, Color32, Rect, Response, Sense, StrokeKind, Ui};
use journal::{clock, span, time, usual, Happened, Outside, Run};

const ROW_HEIGHT: f32 = 44.0;
const BAR: f32 = 72.0;
/// A map that takes so many times longer than usual fills its bar, or the bars of all the others would be too short.
const LONGEST: f32 = 2.5;

/// Returns the map that was clicked.
pub(super) fn session(ui: &mut Ui, maps: &Maps, open: Option<i64>, scrolls: bool, now: i64) -> Option<i64> {
    let runs = maps.played.session();
    let mut clicked = None;
    within(ui, |ui| {
        clicked = summary(ui, maps, runs, now);
        ui.add_space(5.0);
        let finished = &runs[..runs.len() - (maps.is_inside() && !runs.is_empty()) as usize];
        let usual = usual(finished);
        for (number, run) in runs.iter().enumerate().rev() {
            let is_now = maps.is_inside() && number + 1 == runs.len();
            let is_open = open == Some(run.started);
            let running = is_now.then(|| maps.played.seconds(now));
            let response = ui.push_id(run.started, |ui| row(ui, run, running, usual, is_open)).inner;
            if is_open && scrolls {
                scroll_to(&response);
            }
            if response.clicked() {
                clicked = Some(run.started);
            }
        }
    });
    clicked
}

/// How many, how long, and the whole time from the first map on.
fn summary(ui: &mut Ui, maps: &Maps, runs: &[Run], now: i64) -> Option<i64> {
    let t = theme();
    let is_inside = maps.is_inside();
    let finished = &runs[..runs.len() - (is_inside && !runs.is_empty()) as usize];
    let count = finished.iter().filter(|run| run.is_map).count();
    let seconds: u32 = finished.iter().map(|run| run.seconds).sum::<u32>() + if is_inside { maps.played.seconds(now) } else { 0 };
    let short = |seconds: u32| if seconds < 60 { format!("{seconds} s") } else { clock(seconds) };
    // The log tells it in a sentence, and only the English one is known.
    let without = if maps.played.tells_deaths {
        "Without the hideout, and without the time away from the keyboard"
    } else {
        "Without the hideout. The time away from the keyboard is left out only when the game is in English"
    };
    let all = [
        (count.to_string(), if count == 1 { "map" } else { "maps" }, "Without the one you are in", t.text),
        (usual(finished).map_or("–".into(), clock), "usual map", "Half of the maps were quicker, and half were slower", t.text),
        (
            maps.played.between(runs).map_or("–".into(), short),
            "between maps",
            "As long as you usually need from one map to the next",
            t.text,
        ),
        (span(seconds), "in maps", without, t.text),
    ];
    let inside = card(ui, 149.0);
    stats(ui, inside, inside.top() + 9.0, all);

    let is_over = maps.played.is_over(now);
    let from = runs.iter().map(|run| run.started).min()?;
    let until = if is_over { runs.last()?.ended } else { now }.max(from + 60);
    let place = Rect::from_min_size(inside.min + vec2(0.0, 63.0), vec2(inside.width(), 26.0));
    let clicked = timeline(ui, place, maps, runs, from, until);
    hours(ui, pos2(place.left(), place.bottom() + 12.0), place.width(), from, until, is_over.then(|| day_name(from, now)));

    let Outside { hideout, away } = maps.played.outside(runs, until);
    let mut words = format!("In the hideout {}", span(hideout));
    if away >= 60 {
        words += &format!(", away from the keyboard {}", span(away));
    }
    let y = inside.bottom() - 18.0;
    let p = ui.painter();
    let died = deaths(runs);
    let word = if died > 0 { plural(died, "death") } else { String::new() };
    let right = p.text(pos2(inside.right(), y), Align2::RIGHT_CENTER, word, regular(13.0), t.bad);
    put(p, pos2(inside.left(), y), Align2::LEFT_CENTER, elided(p, &words, regular(13.0), t.faint, right.left() - inside.left() - 8.0));
    clicked
}

/// When the player was in which map. The gaps are the time between them.
fn timeline(ui: &Ui, place: Rect, maps: &Maps, runs: &[Run], from: i64, until: i64) -> Option<i64> {
    let t = theme();
    let p = ui.painter();
    p.rect_filled(place, 2, t.inset);
    let x = |at: i64| place.left() + place.width() * ((at - from) as f32 / (until - from) as f32).clamp(0.0, 1.0);
    let response = spot(ui, place, "timeline");
    let pointed = response.hover_pos().map(|pos| pos.x);
    let mut found = None;
    for (number, run) in runs.iter().enumerate() {
        let is_now = maps.is_inside() && number + 1 == runs.len();
        let going = maps.played.inside_since.filter(|_| is_now).map(|since| (since, until));
        let blocks: Vec<Rect> = run
            .stays
            .iter()
            .copied()
            .chain(going)
            .map(|(from, to)| Rect::from_x_y_ranges(x(from)..=x(to).max(x(from) + 1.5), place.y_range()))
            .collect();
        let is_pointed = pointed.is_some_and(|x| blocks.iter().any(|block| block.x_range().expand(0.5).contains(x)));
        if is_pointed {
            found = Some((run, is_now));
        }
        let ink = match run.deaths {
            _ if is_pointed => t.text,
            _ if is_now => t.accent,
            0 if run.is_map => t.accent.lerp_to_gamma(t.surface, 0.45),
            0 => t.accent.lerp_to_gamma(t.surface, 0.7),
            _ => t.bad.lerp_to_gamma(t.surface, 0.3),
        };
        for block in blocks {
            p.rect_filled(block, if block.width() > 5.0 { 2 } else { 0 }, ink);
        }
    }
    let (run, is_now) = found?;
    let seconds = if is_now { maps.played.seconds(until) } else { run.seconds };
    let text =
        format!("{}, {}, {} – {}", name(run), clock(seconds), time(run.started), if is_now { "now".into() } else { time(run.ended) });
    response.clone().on_hover_text_at_pointer(text);
    response.clicked().then_some(run.started)
}

/// The time below the blocks: when it began, when it ended, and round ones between them. `day`: that of the first map, when
/// the session is over.
fn hours(ui: &Ui, left: eframe::egui::Pos2, width: f32, from: i64, until: i64, day: Option<String>) {
    let t = theme();
    let p = ui.painter();
    let (word, ink) = if day.is_some() { (time(until), t.faint) } else { ("now".into(), t.accent) };
    let first = day.map_or_else(|| time(from), |day| format!("{day} {}", time(from)));
    let first = p.text(left, Align2::LEFT_CENTER, first, regular(12.0), t.faint);
    p.text(left + vec2(width, 0.0), Align2::RIGHT_CENTER, word, regular(12.0), ink);
    // As many as there is room for.
    let whole = until - from;
    let Some(step) = [900, 1800, 3600, 7200, 3 * 3600, 6 * 3600].into_iter().find(|step| width * *step as f32 / whole as f32 >= 80.0)
    else {
        return;
    };
    for at in (from.div_euclid(step) + 1..).map(|number| number * step).take_while(|at| *at < until) {
        let x = width * (at - from) as f32 / whole as f32;
        if x > first.width() + 28.0 && x < width - 58.0 {
            p.text(left + vec2(x, 0.0), Align2::CENTER_CENTER, time(at), regular(12.0), t.faint);
        }
    }
}

/// What was in it, in the same order in every row.
fn met(run: &Run) -> String {
    let names = run.met();
    let mut words: Vec<String> = Vec::new();
    for (name, word) in [("Delirium", "Delirium"), ("Ritual", "Ritual"), ("Abyss", "Abyss"), ("Azmeri wisp", "wisp")] {
        if names.contains(&name) {
            words.push(word.into());
        }
    }
    match run.moments.iter().filter(|moment| matches!(moment.what, Happened::Exile(_))).count() {
        0 => {}
        1 => words.push("exile".into()),
        count => words.push(format!("{count} exiles")),
    }
    words.join(", ")
}

/// `running`: the player is in it, and how long until now.
fn row(ui: &mut Ui, run: &Run, running: Option<u32>, usual: Option<u32>, is_open: bool) -> Response {
    let t = theme();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    follow_keyboard(&response);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = ui.painter();
    let fill = match is_open {
        true => t.selected,
        false if response.hovered() => t.hover,
        false => t.surface,
    };
    p.rect_filled(rect, ROUND, fill);
    if is_open {
        p.rect_stroke(rect, ROUND, stroke(1.0, t.accent.gamma_multiply(0.7)), StrokeKind::Inside);
    }
    let y = rect.center().y;
    let badge = Rect::from_center_size(pos2(rect.left() + 23.0, y), vec2(30.0, 20.0));
    p.rect_filled(badge, 4, t.inset);
    p.text(badge.center(), Align2::CENTER_CENTER, run.level, semibold(12.5), t.dim);

    let seconds = running.unwrap_or(run.seconds);
    let ink = if running.is_some() { t.accent } else { t.text };
    let right = rect.right() - INSIDE + 1.0;
    p.text(pos2(right, y), Align2::RIGHT_CENTER, clock(seconds), semibold(14.0), ink);
    // The time has its place however long it is, so that the bars stand below each other.
    let bar = Rect::from_min_size(pos2(right - 44.0 - BAR, y - 3.0), vec2(BAR, 6.0));
    p.rect_filled(bar, 3, t.inset);
    let whole = usual.unwrap_or(300).max(20) as f32 * LONGEST;
    let color: Color32 = match (running, run.deaths) {
        (Some(_), _) => t.accent,
        (_, 0) => t.accent.lerp_to_gamma(t.surface, 0.5),
        _ => t.bad.lerp_to_gamma(t.surface, 0.3),
    };
    // Nothing usual is known about the time in a tower, and it would mean nothing beside the maps.
    if run.is_map {
        let part = (seconds as f32 / whole).min(1.0);
        p.rect_filled(Rect::from_min_size(bar.min, vec2((BAR * part).max(3.0), 6.0)), 3, color);
        if usual.is_some() {
            p.vline(bar.left() + BAR / LONGEST, y - 6.0..=y + 6.0, stroke(1.0, t.dim));
        }
    }

    let left = rect.left() + 47.0;
    let room = bar.left() - 10.0 - left;
    let title = elided(p, name(run), semibold(14.0), t.text, room);
    let who = bosses(run);
    let died = if run.deaths > 0 { plural(run.deaths as usize, "death") } else { String::new() };
    let what = met(run);
    let mut parts: Vec<(&str, Color32)> = Vec::new();
    for part in [(who.as_str(), t.dim), (died.as_str(), t.bad), (what.as_str(), t.faint)] {
        if !part.0.is_empty() {
            if !parts.is_empty() {
                parts.push((", ", t.faint));
            }
            parts.push(part);
        }
    }
    if parts.is_empty() {
        put(p, pos2(left, y), Align2::LEFT_CENTER, title);
    } else {
        put(p, pos2(left, rect.top() + 14.0), Align2::LEFT_CENTER, title);
        put(p, pos2(left, rect.top() + 31.0), Align2::LEFT_CENTER, pieces(p, regular(12.5), &parts, room));
    }
    focus_ring(ui, rect.shrink(1.0), &response);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use journal::Moment;

    #[test]
    fn a_row_tells_what_was_in_the_map() {
        let of = |all: &[Happened]| met(&Run { moments: all.iter().map(|what| Moment { at: 0, what: *what }).collect(), ..Run::default() });
        let exile = |name| Happened::Exile(name);
        assert_eq!(of(&[Happened::Boss, Happened::Death]), "");
        assert_eq!(of(&[exile("One"), Happened::Ritual, Happened::Delirium]), "Delirium, Ritual, exile");
        assert_eq!(of(&[exile("One"), exile("Another"), Happened::Wisp, Happened::Abyss]), "Abyss, wisp, 2 exiles");
    }
}
