//! One map: what has happened in it and when, and how it went the other times.

use super::{bosses, card, day_name, deaths, died, inside, name, spot, stats, DAYS};
use crate::format::ago;
use crate::theme::{regular, semibold, theme};
use crate::widgets::{elided, icon_button, pieces, put, stroke, Icon};
use app::Maps;
use eframe::egui::{pos2, vec2, Align2, Color32, Rect, ScrollArea, Sense, Ui};
use journal::{clock, since, time, usual, Happened, Run};

const LINE_HEIGHT: f32 = 26.0;
/// Where the dots are.
const DOT: f32 = 50.0;
const TALLEST: f32 = 38.0;

struct Line {
    at: String,
    ink: Color32,
    title: String,
    words: String,
}

/// Returns the map that was clicked: this one to close it, or another time it was played.
pub(super) fn map(ui: &mut Ui, maps: &Maps, number: usize, now: i64) -> Option<i64> {
    let run = &maps.played.runs[number];
    let running = (maps.is_inside() && number + 1 == maps.played.runs.len()).then(|| maps.played.seconds(now));
    let all = since(maps.played.finished(), now - DAYS);
    let same: Vec<&Run> = all.iter().filter(|other| other.is_map && !other.name.is_empty() && other.name == run.name).collect();
    let usual = usual(same.iter().copied());
    let mut clicked = title(ui, run, running, usual, now).then_some(run.started);
    ui.add_space(1.0);
    ScrollArea::vertical().id_salt(("map", run.started)).auto_shrink([false; 2]).show(ui, |ui| {
        story(ui, &lines(run, running));
        ui.add_space(3.0);
        if run.is_map && !same.is_empty() {
            clicked = clicked.or(others(ui, run, &same, usual, maps.played.tells_deaths, now));
        }
        ui.add_space(8.0);
    });
    clicked
}

/// Returns whether it was closed.
fn title(ui: &mut Ui, run: &Run, running: Option<u32>, usual: Option<u32>, now: i64) -> bool {
    let t = theme();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let (above, below) = (rect.top() + 12.0, rect.top() + 34.0);
    let button = Rect::from_center_size(pos2(rect.right() - 11.0, above), vec2(24.0, 24.0));
    let is_closed = icon_button(&mut inside(ui, button), Icon::Close, button.size(), "Close the details").clicked();
    let p = ui.painter();
    let seconds = clock(running.unwrap_or(run.seconds));
    let took = p.text(
        pos2(button.left() - 8.0, above),
        Align2::RIGHT_CENTER,
        seconds,
        semibold(18.0),
        if running.is_some() { t.accent } else { t.text },
    );
    put(
        p,
        pos2(rect.left() + 2.0, above),
        Align2::LEFT_CENTER,
        elided(p, name(run), semibold(18.0), t.text, took.left() - rect.left() - 12.0),
    );
    let when = match day_name(run.started, now).as_str() {
        day @ ("Today" | "Yesterday") => day.to_lowercase(),
        day => day.into(),
    };
    let until = if running.is_some() { "now".into() } else { time(run.ended) };
    let words = format!("Area level {}, {when} {} – {until}", run.level, time(run.started));
    p.text(pos2(rect.left() + 2.0, below), Align2::LEFT_CENTER, words, regular(13.0), t.dim);
    let usual = match usual {
        _ if !run.is_map => "not a usual map".into(),
        Some(usual) => format!("your usual {}", clock(usual)),
        None => String::new(),
    };
    p.text(pos2(rect.right() - 2.0, below), Align2::RIGHT_CENTER, usual, regular(13.0), t.dim);
    is_closed
}

/// What has happened, from the first to the last thing.
fn lines(run: &Run, running: Option<u32>) -> Vec<Line> {
    let t = theme();
    let plain = t.accent.lerp_to_gamma(t.surface, 0.4);
    let boss = match run.bosses {
        [one] => one.to_string(),
        _ => bosses(run),
    };
    let of_map = if run.bosses.len() > 1 { "bosses" } else { "boss" };
    let of_map = if run.is_map { format!("{of_map} of this map") } else { of_map.into() };
    let line = |at: String, ink: Color32, title: &str, words: &str| Line { at, ink, title: title.into(), words: words.into() };
    // The time in it is known only when the player has come up again.
    let depths = if run.below > 0 { format!("{} in its depths", clock(run.below)) } else { "you went into its depths".into() };
    let mut lines: Vec<Line> = Vec::new();
    for moment in &run.moments {
        let at = clock(moment.at);
        lines.push(match moment.what {
            Happened::Delirium => line(at, plain, "Delirium", "a mirror was touched"),
            Happened::Ritual => line(at, plain, "Ritual", "the King in the Mists has spoken"),
            Happened::Abyss => line(at, plain, "Abyss", &depths),
            Happened::Wisp => line(at, plain, "Azmeri wisp", "with Delwyn"),
            Happened::Exile(name) => line(at, plain, name, "exile"),
            Happened::Boss => line(at, t.accent, &boss, &of_map),
            Happened::Killed => line(at, t.good, &boss, "killed"),
            Happened::Death => line(at, t.bad, "You died", ""),
        });
    }
    // He is there, but he has not said a word.
    let is_silent = !run.moments.iter().any(|moment| matches!(moment.what, Happened::Boss | Happened::Killed));
    if is_silent && !boss.is_empty() {
        lines.push(line(String::new(), t.faint, &boss, &of_map));
    }
    lines.push(match running {
        Some(seconds) => line(clock(seconds), t.accent, "You are here", ""),
        None => line(clock(run.seconds), t.faint, "You left", ""),
    });
    lines
}

fn story(ui: &mut Ui, lines: &[Line]) {
    let t = theme();
    let place = card(ui, lines.len() as f32 * LINE_HEIGHT + 14.0);
    let y = |number: usize| place.top() + 7.0 + (number as f32 + 0.5) * LINE_HEIGHT;
    let p = ui.painter();
    let x = place.left() + DOT;
    p.vline(x, y(0)..=y(lines.len() - 1), stroke(1.0, t.line.lerp_to_gamma(t.faint, 0.3)));
    for (number, line) in lines.iter().enumerate() {
        let y = y(number);
        p.text(pos2(x - 15.0, y), Align2::RIGHT_CENTER, &line.at, regular(13.0), t.faint);
        p.circle_filled(pos2(x, y), 7.5, t.surface);
        p.circle_filled(pos2(x, y), 4.5, line.ink);
        let left = x + 17.0;
        let title = put(p, pos2(left, y), Align2::LEFT_CENTER, elided(p, &line.title, semibold(14.0), t.text, place.right() - left));
        let left = title.right() + 9.0;
        put(p, pos2(left, y), Align2::LEFT_CENTER, pieces(p, regular(13.0), &[(&line.words, t.faint)], place.right() - left));
    }
}

/// The same map in the last days. Returns the time that was clicked.
fn others(ui: &mut Ui, run: &Run, same: &[&Run], usual: Option<u32>, tells_deaths: bool, now: i64) -> Option<i64> {
    let t = theme();
    let place = card(ui, 143.0);
    let p = ui.painter();
    let title = format!("{} in the last 30 days", name(run));
    let title = elided(p, &title, semibold(14.0), t.text, place.width());
    put(p, pos2(place.left(), place.top() + 19.0), Align2::LEFT_CENTER, title);
    let quickest = same.iter().map(|run| run.seconds).min().unwrap_or_default();
    let deadly = same.iter().map(|run| deaths(std::slice::from_ref(*run))).sum();
    let all = [
        (same.len().to_string(), if same.len() == 1 { "map" } else { "maps" }, "", t.text),
        (usual.map_or("–".into(), clock), "usual", "Half of them were quicker, and half were slower", t.text),
        (clock(quickest), "quickest", "", t.text),
        died(deadly, tells_deaths),
    ];
    stats(ui, place, place.top() + 34.0, all);

    // Only the last ones, if there are too many of them.
    let bars = Rect::from_min_max(pos2(place.left(), place.bottom() - 12.0 - TALLEST), pos2(place.right(), place.bottom() - 12.0));
    let same = &same[same.len().saturating_sub(40)..];
    let step = (bars.width() / same.len() as f32).min(60.0);
    let gap = (step / 6.0).min(8.0);
    let longest = same.iter().map(|run| run.seconds).max().unwrap_or_default().max(60) as f32;
    let p = ui.painter();
    p.hline(bars.x_range(), bars.bottom(), stroke(1.0, t.line));
    let response = spot(ui, bars, "times");
    let pointed = response.hover_pos().map(|pos| ((pos.x - bars.left()) / step) as usize);
    for (number, other) in same.iter().enumerate() {
        let left = bars.left() + number as f32 * step;
        let height = (other.seconds as f32 / longest * TALLEST).max(2.0);
        let ink = match other.deaths {
            _ if pointed == Some(number) => t.text,
            _ if other.started == run.started => t.accent,
            0 => t.accent.lerp_to_gamma(t.surface, 0.5),
            _ => t.bad.lerp_to_gamma(t.surface, 0.3),
        };
        p.rect_filled(Rect::from_min_max(pos2(left, bars.bottom() - height), pos2(left + step - gap, bars.bottom())), 2, ink);
    }
    let other = same.get(pointed?)?;
    let died = if other.deaths > 0 { format!(", {}", app::plural(other.deaths as usize, "death")) } else { String::new() };
    let day = match day_name(other.started, now).as_str() {
        day @ ("Today" | "Yesterday") => day.to_lowercase(),
        day => format!("on {day}"),
    };
    let words = format!("{} {day}, {}{died}", clock(other.seconds), time(other.started));
    response.clone().on_hover_text_at_pointer(format!("{words}\n{}", ago(now - other.ended)));
    (response.clicked() && other.started != run.started).then_some(other.started)
}

#[cfg(test)]
mod tests {
    use super::*;
    use journal::Moment;

    fn told(run: &Run, running: Option<u32>) -> Vec<(String, String)> {
        lines(run, running).into_iter().map(|line| (line.at, line.title)).collect()
    }

    #[test]
    fn the_time_in_the_depths_is_told_when_it_is_known() {
        let mut run = Run { moments: vec![Moment { at: 130, what: Happened::Abyss }], ..Run::default() };
        let words = |run: &Run| lines(run, Some(250))[0].words.clone();
        assert_eq!(words(&run), "you went into its depths");
        run.below = 65;
        assert_eq!(words(&run), "1:05 in its depths");
    }

    #[test]
    fn the_story_of_a_map_ends_when_the_player_leaves() {
        let moment = |at, what| Moment { at, what };
        let mut run = Run { bosses: &["Hask, the Fallen Son"], seconds: 306, is_map: true, ..Run::default() };
        let of = |all: &[(&str, &str)]| all.iter().map(|(at, title)| (at.to_string(), title.to_string())).collect::<Vec<_>>();
        assert_eq!(told(&run, None), of(&[("", "Hask, the Fallen Son"), ("5:06", "You left")]), "nobody has said a word");
        run.moments = vec![moment(53, Happened::Delirium), moment(200, Happened::Death), moment(280, Happened::Boss)];
        let wanted = [("0:53", "Delirium"), ("3:20", "You died"), ("4:40", "Hask, the Fallen Son"), ("5:10", "You are here")];
        assert_eq!(told(&run, Some(310)), of(&wanted));
        run.bosses = &["Tycho, the Black Praetor", "Saphira, The Dread Consort"];
        assert_eq!(told(&run, None)[2].1, "Tycho and Saphira", "both of them have to fit");
    }
}
