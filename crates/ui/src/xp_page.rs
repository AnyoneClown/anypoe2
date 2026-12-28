//! How far the next level is, and what every level before it took. One block is one map.

use super::footer::{one_line, problem, said};
use super::maps_page::unread;
use super::theme::{regular, semibold, theme};
use super::widgets::{elided, key_caps, note, put, stroke, ROUND};
use super::{format, place, Action, SIDE};
use app::{plural, Log, Maps, State};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, ScrollArea, Sense, StrokeKind, Ui,
};
use journal::{date, percent, span, time, Experience, Road, Took};

const INSIDE: f32 = 13.0;
const HERO_HEIGHT: f32 = 184.0;
const STRIP_HEIGHT: f32 = 44.0;
const ROW_HEIGHT: f32 = 43.0;
/// A block with the gap after it, as long as there is room.
const BLOCK: f32 = 9.0;

pub(super) struct XpPage;

impl XpPage {
    /// Returns the place of the line with the messages.
    pub(super) fn show(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 9));
        let bottom = egui::Panel::bottom("xp").frame(chrome).show_separator_line(false);
        let line = bottom.show(ui, |ui| footer(ui, state, actions)).inner;
        let (maps, now) = (&state.maps, state.maps.now());
        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(ui, |ui| {
            ScrollArea::vertical().id_salt("xp").auto_shrink([false; 2]).show(ui, |ui| {
                Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 10, bottom: 8 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let road = Road::of(&maps.looks, &maps.played);
                    let tells_levels = maps.log == Log::Read && maps.played.tells_deaths;
                    hero(ui, road.as_ref(), tells_levels, &state.settings.hotkey_add, now);
                    let mut levels = road.map_or(Vec::new(), |road| maps.played.took(&road));
                    levels.retain(|took| took.maps > 0);
                    before(ui, &levels);
                });
            });
        });
        line
    }
}

/// What this session has brought, unless there is something to say.
fn footer(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
    let t = theme();
    let gained = |maps: &Maps| {
        let from = maps.session().iter().map(|run| run.started).min()?;
        let gain = maps.gain_since(from)?;
        let sign = if gain.points() < 0 { "−" } else { "+" };
        let took = if gain.maps > 0 { plural(gain.maps, "map") } else { span(gain.seconds) };
        Some(format!("This session {sign}{} in {took}", percent(gain.levels().abs())))
    };
    one_line(ui, Layout::left_to_right(Align::Center), |ui| {
        if let Some(line) = said(state).or_else(|| problem(state)).or_else(|| unread(state)) {
            line.show_with_link(ui, state, actions);
        } else {
            note(ui, gained(&state.maps).unwrap_or_else(|| "The levels come from the log of the game".into()), t.dim);
        }
    })
}

/// The next level. `tells_levels`: the log can be read, and it is one of an English game.
fn hero(ui: &mut Ui, road: Option<&Road>, tells_levels: bool, hotkey: &str, now: i64) {
    let t = theme();
    let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), HERO_HEIGHT), Sense::hover());
    let is_last = road.and_then(|road| Experience::at(road.level)).is_some_and(|start| start.left() == 0);
    let needs_look = !is_last && road.is_none_or(|road| road.is_due || road.deaths_since > 0);
    let strip = card.with_min_y(card.bottom() - STRIP_HEIGHT);
    let below = CornerRadius { nw: 0, ne: 0, sw: 5, se: 5 };
    let p = ui.painter();
    p.rect_filled(card, ROUND, t.surface);
    p.rect_filled(strip, below, if needs_look { t.selected } else { t.inset });
    p.hline(strip.x_range(), strip.top(), stroke(1.0, if needs_look { t.accent.gamma_multiply(0.7) } else { t.line }));
    p.rect_stroke(card, ROUND, stroke(1.0, t.line), StrokeKind::Inside);
    let inside = card.shrink2(vec2(INSIDE, 0.0));

    // The bar of the game with the cursor on it.
    let bar = Rect::from_min_size(pos2(inside.left(), strip.center().y - 8.0), vec2(84.0, 9.0));
    p.rect(bar, 0, t.background, stroke(1.0, t.faint), StrokeKind::Inside);
    let share = road.and_then(|road| road.look).map_or(0.5, |look| look.experience.share()) as f32;
    p.rect_filled(Rect::from_min_size(bar.min + vec2(1.5, 1.5), vec2((bar.width() - 3.0) * share, 6.0)), 0, t.accent.gamma_multiply(0.8));
    let tip = pos2(bar.left() + 52.0, bar.center().y);
    let cursor = [(0.0, 0.0), (0.0, 14.0), (3.4, 11.0), (5.8, 16.0), (7.8, 15.0), (5.5, 10.0), (10.0, 10.0)];
    p.add(egui::Shape::convex_polygon(vec![tip, tip + vec2(0.0, 14.0), tip + vec2(10.0, 10.0)], t.text, egui::Stroke::NONE));
    p.add(egui::Shape::closed_line(cursor.iter().map(|(x, y)| tip + vec2(*x, *y)).collect(), stroke(1.0, t.text)));
    let words = if hotkey.is_empty() { "Choose the first hotkey in the settings" } else { "Point at the experience bar" };
    let mut end = inside.right();
    if !hotkey.is_empty() {
        let (min, size) = (strip.min, vec2(strip.width() - INSIDE, STRIP_HEIGHT));
        place(ui, min, size, Layout::right_to_left(Align::Center), |ui| {
            key_caps(ui, hotkey);
            end = ui.min_rect().left() - 10.0;
        });
    }
    let left = bar.right() + 14.0;
    let ink = if needs_look { t.text } else { t.dim };
    let p = ui.painter();
    put(p, pos2(left, strip.center().y), Align2::LEFT_CENTER, elided(p, words, regular(13.0), ink, end - left));

    let p = ui.painter();
    let [title, first, second] = [31.0, 60.0, 123.0].map(|y| inside.top() + y);
    let left = |y: f32, text: &str, color: Color32| p.text(pos2(inside.left(), y), Align2::LEFT_CENTER, text, regular(13.0), color);
    let right = |y: f32, text: &str, color: Color32| p.text(pos2(inside.right(), y), Align2::RIGHT_CENTER, text, regular(13.0), color);
    let headline = |text: &str, beside: &str| {
        let text = p.text(pos2(inside.left(), title), Align2::LEFT_CENTER, text, semibold(32.0), t.text);
        p.text(pos2(text.right() + 9.0, title + 4.0), Align2::LEFT_CENTER, beside, regular(16.0), t.dim);
    };
    let blocks = Rect::from_min_size(pos2(inside.left(), inside.top() + 77.0), vec2(inside.width(), 24.0));
    let Some(road) = road else {
        headline("Which level?", "");
        let words =
            if tells_levels { "The next new level tells it, or one look at the experience" } else { "One look at the experience tells it" };
        left(first, words, t.dim);
        p.rect_filled(blocks, 3, t.inset);
        return;
    };
    if let Some(look) = road.look.filter(|_| !is_last) {
        p.text(pos2(inside.right(), title + 3.0), Align2::RIGHT_CENTER, percent(look.experience.share()), semibold(18.0), t.text);
        let died = if road.deaths_since > 0 { format!("{} since, ", plural(road.deaths_since as usize, "death")) } else { String::new() };
        let ink = if road.deaths_since > 0 { t.bad } else { t.faint };
        right(first, &format!("{died}seen {}", format::ago(now - look.at)), ink);
    }
    let played = plural(road.maps, "map");
    if let Some(ahead) = &road.ahead {
        headline(&format!("≈ {}", plural(ahead.maps as usize, "map")), &format!("to level {}", road.level + 1));
        let words = format!("{} with breaks, {} a map", span(ahead.seconds), percent(ahead.per_map));
        let all = format!("{words}, {} an hour", percent(ahead.per_hour));
        // There is no room for all of it beside the deaths, nor sometimes beside the longest time since the look.
        let width = |text: &str| p.layout_no_wrap(text.into(), regular(13.0), t.dim).size().x;
        let fits = road.deaths_since == 0 && width(&all) + 14.0 + width("seen 59 min ago") <= inside.width();
        left(first, if fits { &all } else { &words }, t.dim);
        row_of_blocks(ui, blocks, road.maps, ahead.maps as usize, t.accent);
    } else {
        let beside = if is_last { "on the last level" } else { &format!("on level {} so far", road.level) };
        headline(&played, beside);
        left(first, &format!("{} in maps", span(road.seconds)), t.dim);
        if road.look.is_none() {
            right(first, &format!("since {}", moment(road.since)), t.faint);
        }
        row_of_blocks(ui, blocks, road.maps, 0, t.accent);
    }
    // Without the log only the first look tells when the level began for us.
    let on = if road.is_whole { "on" } else { "seen on" };
    let words = match (road.look, road.ahead) {
        _ if is_last => String::new(),
        (_, Some(_)) => format!("{played} {on} level {}, {} in maps", road.level, span(road.seconds)),
        _ if road.is_due => format!("One look tells how many are left to level {}", road.level + 1),
        (None, _) => "After a few more maps one look tells how many are left".into(),
        _ => "After a few more maps another look tells how many are left".into(),
    };
    left(second, &words, t.dim);
    if road.deaths > 0 {
        right(second, &plural(road.deaths as usize, "death"), t.bad);
    }
}

/// `24 Dec, 10:09`
fn moment(at: i64) -> String {
    let (day, month) = date(at);
    format!("{day} {month}, {}", time(at))
}

/// The maps that were played, and the empty places of those that are left.
fn row_of_blocks(ui: &Ui, rect: Rect, played: usize, ahead: usize, ink: Color32) {
    let t = theme();
    let p = ui.painter();
    let step = step(rect.width(), played + ahead);
    if step < 1.0 {
        // Nobody can count them any more.
        let (done, left) = rect.split_left_right_at_x(rect.left() + played as f32 * step);
        p.rect_filled(done, 0, ink);
        p.rect_filled(left, 0, t.line);
        return;
    }
    let gap = (step / 4.0).min(2.0);
    for number in 0..played + ahead {
        let block = Rect::from_min_size(pos2(rect.left() + number as f32 * step, rect.top()), vec2(step - gap, rect.height()));
        let round = if step > 4.0 { 2 } else { 0 };
        if number < played {
            p.rect_filled(block, round, ink);
        } else if step > 4.0 {
            p.rect_stroke(block, round, stroke(1.0, t.faint.gamma_multiply(0.7)), StrokeKind::Inside);
        } else {
            p.rect_filled(block, round, t.line);
        }
    }
}

/// They get narrower when there are many of them.
fn step(width: f32, count: usize) -> f32 {
    (width / count.max(1) as f32).min(BLOCK)
}

/// What the levels before this one took, from the last to the first.
fn before(ui: &mut Ui, levels: &[Took]) {
    let t = theme();
    ui.add_space(12.0);
    let Some(most) = levels.iter().map(|took| took.maps).max() else {
        // Only the game in English writes down when a level was reached.
        Frame::new().inner_margin(Margin::symmetric(INSIDE as i8, 0)).show(ui, |ui| {
            note(ui, "What every level took is told here from the second new level on. The game has to be in English.", t.faint)
        });
        return;
    };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter();
    let y = rect.top() + 10.0;
    p.text(pos2(rect.left() + INSIDE, y), Align2::LEFT_CENTER, "What every level took", semibold(14.5), t.text);
    p.text(pos2(rect.right() - INSIDE, y), Align2::RIGHT_CENTER, "time in maps, one block is one map", regular(12.5), t.faint);
    for took in levels {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let p = ui.painter();
        p.hline(rect.x_range(), rect.top(), stroke(1.0, t.line.gamma_multiply(0.7)));
        let inside = rect.shrink2(vec2(INSIDE, 0.0));
        let y = rect.top() + 15.0;
        p.text(pos2(inside.left(), y), Align2::LEFT_CENTER, format!("Level {}", took.level), semibold(14.0), t.text);
        let words = p.layout_no_wrap(format!("{}, {}", plural(took.maps, "map"), span(took.seconds)), regular(13.0), t.dim);
        put(p, pos2(inside.left() + 68.0, y), Align2::LEFT_CENTER, words);
        let (word, ink) = match took.deaths {
            0 => ("no deaths".into(), t.faint),
            deaths => (plural(deaths as usize, "death"), t.bad),
        };
        p.text(pos2(inside.right(), y), Align2::RIGHT_CENTER, word, regular(13.0), ink);
        // All the rows have blocks of the same width, so that they can be compared.
        let width = inside.width().min(step(inside.width(), most) * took.maps as f32);
        let blocks = Rect::from_min_size(pos2(inside.left(), rect.top() + 28.0), vec2(width, 8.0));
        let ink = if response.hovered() { t.accent } else { t.accent.lerp_to_gamma(t.surface, 0.5) };
        row_of_blocks(ui, blocks, took.maps, 0, ink);
        response.on_hover_text(format!("Reached on {}", moment(took.since)));
    }
}
