//! The maps the player has played: those of this session with the experience they have brought, and those of the last
//! thirty days.

use super::footer::{one_line, said, Line};
use super::theme::{regular, semibold, theme};
use super::widgets::{button, elided, note, pieces, put, segmented, stroke, Icon, Tone, ROUND};
use super::{format, Action, SIDE};
use app::{plural, Log, Maps, State};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, Frame, Key, Layout, Margin, Painter, Rect, RichText, ScrollArea, Sense, Shape, StrokeKind, Ui,
};
use journal::{by_level, clock, date, day, percent, sessions, short, since, span, time, usual, weekday, Run};

const DAYS: i64 = 30 * 86_400;
const ROW_HEIGHT: f32 = 32.0;
const SESSION_HEIGHT: f32 = 46.0;
/// The space inside a card.
const INSIDE: f32 = 13.0;
/// With fewer maps than this a level tells nothing.
const ENOUGH: usize = 3;
/// A map that takes so many times longer than usual ends at the upper edge, or all the others would be too low to compare.
const HIGHEST: f32 = 2.5;
/// More than one death in so many maps is worth a look.
const MANY_DEATHS: usize = 10;

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Session,
    Days,
}

#[derive(Default)]
pub(super) struct MapsPage {
    tab: Tab,
}

impl MapsPage {
    pub(super) fn with_days() -> Self {
        Self { tab: Tab::Days }
    }

    /// Returns the place of the line with the messages.
    pub(super) fn show(&mut self, context: &egui::Context, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        if context.input(|i| i.key_pressed(Key::Escape)) {
            actions.push(Action::CloseMaps);
        }
        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 9));
        let bottom = egui::TopBottomPanel::bottom("maps").frame(chrome).show_separator_line(false);
        let line = bottom.show(context, |ui| footer(ui, state, actions)).inner;
        let (maps, now) = (&state.maps, state.maps.now());
        let is_over = maps.played.is_over(now);
        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(context, |ui| {
            Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 12, bottom: 8 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Maps").font(semibold(20.0)).color(t.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let about = match self.tab {
                            Tab::Session => about_session(maps.played.session(), is_over, now),
                            Tab::Days => about_days(since(maps.played.finished(), now - DAYS)),
                        };
                        note(ui, about, t.dim);
                    });
                });
                ui.add_space(4.0);
                let session = if is_over { "Last session" } else { "This session" };
                let tabs = [(Tab::Session, session), (Tab::Days, "30 days")];
                if let Some(tab) = segmented(ui, &tabs, self.tab, Some(ui.available_width())) {
                    self.tab = tab;
                }
            });
            ScrollArea::vertical().id_salt(("maps", self.tab as usize)).auto_shrink([false; 2]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                match self.tab {
                    _ if maps.played.runs.is_empty() => nothing(ui, state),
                    Tab::Days if maps.played.finished().is_empty() => nothing(ui, state),
                    Tab::Session => session(ui, state, now),
                    Tab::Days => days(ui, maps, now),
                }
                ui.add_space(4.0);
            });
        });
        line
    }
}

fn footer(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
    let t = theme();
    let line = one_line(ui, Layout::left_to_right(Align::Center), |ui| {
        let failed = || match &state.maps.log {
            Log::Failed(why) => Some(Line::of(format!("The log of the game cannot be read: {why}"), t.warn)),
            _ => None,
        };
        let usual = || Line::of("From the log of the game. Nothing is sent anywhere.".into(), t.dim);
        said(state).or_else(failed).unwrap_or_else(usual).show(ui, state);
    });
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let settings = &state.settings;
        let (word, tone) = if settings.clock { ("on", Tone::Chosen) } else { ("off", Tone::Plain) };
        let hint = match settings.hotkey_clock.as_str() {
            "" => "The time in the map, over the game".into(),
            key => format!("The time in the map, over the game.\n{key} puts it where the cursor is, and takes it away."),
        };
        if button(ui, Some(Icon::Clock), &format!("Clock over the game: {word}"), tone, true).on_hover_text(hint).clicked() {
            actions.push(Action::SwitchClock);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, None, "Back to the list", Tone::Plain, true).clicked() {
                actions.push(Action::CloseMaps);
            }
        });
    });
    line
}

/// Why there are no maps.
fn nothing(ui: &mut Ui, state: &State) {
    let t = theme();
    let (title, text) = match &state.maps.log {
        Log::Unknown => (
            "Start the game once",
            "The maps are counted from the log that the game writes itself. It is found as soon as the game is running.",
        ),
        Log::Failed(_) => ("The log cannot be read", "It is tried again all the time, so the maps come as soon as it works."),
        Log::Read => ("No maps yet", "This session has a map as soon as you have entered it, and the last days when you have left it. Only those from level 65 on count."),
    };
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.5 - 60.0).max(12.0));
        ui.label(RichText::new(title).font(semibold(17.0)).color(t.text));
        ui.add_space(2.0);
        ui.set_max_width(340.0);
        note(ui, text, t.dim);
    });
}

/// `Today`, or `Wednesday`, or `19 Dec`.
fn day_name(at: i64, now: i64) -> String {
    match day(now) - day(at) {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => weekday(at).into(),
        _ => {
            let (day, month) = date(at);
            format!("{day} {month}")
        }
    }
}

/// When the player has entered the first of these maps. It may be the last one now, if they have come back to it.
fn began(runs: &[Run]) -> Option<i64> {
    runs.iter().map(|run| run.started).min()
}

/// From the first map to the last one.
fn hours(runs: &[Run]) -> String {
    began(runs).zip(runs.last()).map(|(from, last)| format!("{} – {}", time(from), time(last.ended))).unwrap_or_default()
}

fn about_session(runs: &[Run], is_over: bool, now: i64) -> String {
    match began(runs) {
        None => String::new(),
        Some(from) if is_over => format!("{}, {}", day_name(from, now), hours(runs)),
        Some(from) => format!("since {}, {}", time(from), span((now - from).max(0) as u32)),
    }
}

fn about_days(runs: &[Run]) -> String {
    let maps = runs.iter().filter(|run| run.is_map).count();
    if runs.is_empty() {
        return String::new();
    }
    format!("{}, {} in them", plural(maps, "map"), span(runs.iter().map(|run| run.seconds).sum()))
}

fn deaths(runs: &[Run]) -> usize {
    runs.iter().map(|run| run.deaths as usize).sum()
}

/// A card as wide as the page. Returns the space inside it.
fn card(ui: &mut Ui, height: f32) -> Rect {
    let t = theme();
    let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    ui.painter().rect(rect, ROUND, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
    rect.shrink2(vec2(INSIDE, 0.0))
}

// ---------- this session ----------

fn session(ui: &mut Ui, state: &State, now: i64) {
    let maps = &state.maps;
    let runs = maps.played.session();
    summary(ui, maps, runs, now);
    ui.add_space(4.0);
    experience(ui, state, runs, now);
    ui.add_space(4.0);
    for (number, run) in runs.iter().enumerate().rev() {
        let is_now = maps.is_inside() && number + 1 == runs.len();
        ui.push_id(number, |ui| run_row(ui, run, is_now.then(|| maps.played.seconds(now))));
    }
}

/// How many, how long and how deadly, and every map as a bar.
fn summary(ui: &mut Ui, maps: &Maps, runs: &[Run], now: i64) {
    let t = theme();
    let is_inside = maps.is_inside();
    let finished = &runs[..runs.len() - (is_inside && !runs.is_empty()) as usize];
    let count = finished.iter().filter(|run| run.is_map).count();
    let usual = usual(finished);
    let last = maps.played.seconds(now);
    let inside: u32 = finished.iter().map(|run| run.seconds).sum::<u32>() + if is_inside { last } else { 0 };
    let died = deaths(runs);
    let stats = [
        (count.to_string(), if count == 1 { "map" } else { "maps" }, "Without the one you are in"),
        (usual.map_or("–".into(), clock), "usual map", "Half of the maps were quicker, and half were slower"),
        (span(inside), "in maps", "Without the hideout, and without the time away from the keyboard"),
        if maps.played.tells_deaths {
            (died.to_string(), if died == 1 { "death" } else { "deaths" }, "Your own, not those of your party")
        } else {
            ("–".into(), "deaths", "They are known only when the game is in English")
        },
    ];

    let inside = card(ui, 128.0);
    let width = inside.width() / stats.len() as f32;
    for (i, (number, what, hint)) in stats.into_iter().enumerate() {
        let place = Rect::from_min_size(inside.min + vec2(i as f32 * width, 9.0), vec2(width - 4.0, 44.0));
        let p = ui.painter();
        p.text(pos2(place.left(), place.top() + 13.0), Align2::LEFT_CENTER, number, semibold(20.0), t.text);
        p.text(pos2(place.left(), place.top() + 34.0), Align2::LEFT_CENTER, what, regular(12.0), t.faint);
        ui.interact(place, ui.id().with(("stat", i)), Sense::hover()).on_hover_text(hint);
    }
    let bars: Vec<(&Run, u32, bool)> = runs
        .iter()
        .enumerate()
        .map(|(i, run)| (run, i + 1 == runs.len() && is_inside))
        .filter(|(run, _)| run.is_map)
        .map(|(run, is_now)| (run, if is_now { last } else { run.seconds }, is_now))
        .collect();
    chart(ui, Rect::from_min_max(pos2(inside.left(), inside.top() + 62.0), pos2(inside.right(), inside.bottom() - 11.0)), &bars, usual);
}

/// The time of every map from the first to the last one, and a line at the usual time.
fn chart(ui: &Ui, place: Rect, bars: &[(&Run, u32, bool)], usual: Option<u32>) {
    let t = theme();
    let p = ui.painter();
    p.hline(place.x_range(), place.bottom(), stroke(1.0, t.line));
    if bars.is_empty() {
        return;
    }
    // Bars and gaps get narrower with their number, and at last only the newest ones are there.
    let gap = match bars.len() {
        ..=60 => 4.0,
        61..=100 => 2.0,
        _ => 1.0,
    };
    let most = ((place.width() + gap) / (2.0 + gap)) as usize;
    let bars = &bars[bars.len().saturating_sub(most)..];
    let step = ((place.width() + gap) / bars.len() as f32).min(24.0);
    // It follows only what is usual, so a long map moves none of the others.
    let whole = usual.unwrap_or(300).max(20) as f32 * HIGHEST;
    let height = |seconds: u32| (seconds as f32 / whole).min(1.0) * place.height();
    let response = ui.interact(place, ui.id().with("bars"), Sense::hover());
    let pointed = response.hover_pos().map(|pos| ((pos.x - place.left()) / step) as usize);
    for (i, (run, seconds, is_now)) in bars.iter().enumerate() {
        let left = place.left() + i as f32 * step;
        let bar = Rect::from_min_max(pos2(left, place.bottom() - height(*seconds).max(2.0)), pos2(left + step - gap, place.bottom()));
        let color = match (pointed == Some(i), is_now, run.deaths) {
            (true, ..) => t.text,
            (_, true, _) => t.accent,
            (_, _, 0) => t.faint.gamma_multiply(0.5),
            _ => t.bad.gamma_multiply(0.7),
        };
        p.rect_filled(bar, if step > 8.0 { 2 } else { 0 }, color);
    }
    if let Some(usual) = usual {
        let y = (place.bottom() - height(usual)).round() + 0.5;
        p.extend(Shape::dashed_line(&[pos2(place.left(), y), pos2(place.right(), y)], stroke(1.0, t.dim), 3.0, 4.0));
    }
    if let Some((run, seconds, _)) = pointed.and_then(|i| bars.get(i)) {
        response.on_hover_text_at_pointer(format!("{}, {}{}", name(run), clock(*seconds), died(run)));
    }
}

fn name(run: &Run) -> &str {
    if run.name.is_empty() {
        "…" // the game tells it a moment later
    } else {
        &run.name
    }
}

fn died(run: &Run) -> String {
    if run.deaths == 0 {
        String::new()
    } else {
        format!(", {}", plural(run.deaths as usize, "death"))
    }
}

/// How far the level is, and what the maps of this session have brought.
fn experience(ui: &mut Ui, state: &State, runs: &[Run], now: i64) {
    let t = theme();
    let maps = &state.maps;
    let inside = card(ui, 82.0);
    let [title, bar, text] = [21.0, 41.0, 62.0].map(|y| inside.top() + y);
    let p = ui.painter();
    let left = |y: f32, parts: &[(&str, Color32)]| {
        put(p, pos2(inside.left(), y), Align2::LEFT_CENTER, pieces(p, regular(13.0), parts, inside.width()))
    };
    let right = |y: f32, text: String, color: Color32| p.text(pos2(inside.right(), y), Align2::RIGHT_CENTER, text, regular(13.0), color);
    let how = match state.settings.hotkey_add.as_str() {
        "" => "Choose the first hotkey in the settings".into(),
        key => format!("Hold the cursor on the experience bar and press {key}"),
    };
    let line = |from: f64, to: f64, color: Color32| {
        let at = |share: f64| inside.left() + inside.width() * share.clamp(0.0, 1.0) as f32;
        p.rect_filled(Rect::from_x_y_ranges(at(from)..=at(to), bar - 3.0..=bar + 3.0), 3, color);
    };
    line(0.0, 1.0, t.inset);
    let Some(look) = maps.looks.last() else {
        p.text(pos2(inside.left(), title), Align2::LEFT_CENTER, "Experience", semibold(16.0), t.text);
        left(text, &[(&how, t.dim)]);
        return;
    };
    let experience = look.experience;
    p.text(pos2(inside.left(), title), Align2::LEFT_CENTER, format!("Level {}", experience.level()), semibold(16.0), t.text);
    let seen = format!("seen {}", format::ago(now - look.at));
    right(title, if experience.left() > 0 { format!("{}, {seen}", percent(experience.share())) } else { seen }, t.dim);
    let old = t.accent.lerp_to_gamma(t.surface, 0.45);
    let gain = began(runs).and_then(|from| maps.gain_since(from));
    let Some(gain) = gain else {
        line(0.0, experience.share(), old);
        if experience.left() > 0 {
            left(text, &[(&format!("{} to the next level", short(experience.left() as f64, 1)), t.dim)]);
            right(text, "look again after a few maps".into(), t.faint);
        }
        return;
    };
    let before = if gain.from.experience.level() < experience.level() { 0.0 } else { gain.from.experience.share() };
    line(0.0, experience.share(), t.accent);
    line(0.0, before.min(experience.share()), old);
    let is_loss = gain.points() < 0;
    let gained = format!("{}{}", if is_loss { "−" } else { "+" }, percent(gain.levels().abs()));
    let took = if gain.maps > 0 { plural(gain.maps, "map") } else { span(gain.seconds) };
    let each = gain.per_map().filter(|_| gain.maps > 1).map(|share| format!(", {} each", percent(share))).unwrap_or_default();
    left(text, &[(&gained, if is_loss { t.bad } else { t.accent }), (&format!(" in {took}{each}"), t.dim)]);
    if let Some((maps, seconds)) = gain.to_next() {
        right(
            text,
            match maps {
                0 => format!("next level: ≈ {}", span(seconds)),
                _ => format!("next level: ≈ {}, {}", plural(maps as usize, "map"), span(seconds)),
            },
            t.dim,
        );
    }
    let place = Rect::from_min_max(inside.min, pos2(inside.right(), inside.top() + 82.0));
    let hint = match gain.per_hour() {
        Some(points) => format!("{} an hour, with the short breaks between the maps.\n{how} to see the newest.", short(points, 0)),
        None => format!("{how} to see the newest."),
    };
    ui.interact(place, ui.id().with("experience"), Sense::hover()).on_hover_text(hint);
}

fn badge(p: &Painter, center: egui::Pos2, level: u32) {
    let t = theme();
    let rect = Rect::from_center_size(center, vec2(34.0, 20.0));
    p.rect_filled(rect, 4, t.inset);
    p.text(rect.center(), Align2::CENTER_CENTER, level, semibold(12.0), t.dim);
}

/// `running`: the player is in it, and how long until now.
fn run_row(ui: &mut Ui, run: &Run, running: Option<u32>) {
    let t = theme();
    let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    if !ui.is_rect_visible(full) {
        return;
    }
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    let p = ui.painter();
    p.rect_filled(rect, ROUND, if response.hovered() { t.hover } else { t.surface });
    let y = rect.center().y;
    badge(p, pos2(rect.left() + 25.0, y), run.level);
    let ink = if running.is_some() { t.accent } else { t.text };
    p.text(pos2(rect.right() - 12.0, y), Align2::RIGHT_CENTER, clock(running.unwrap_or(run.seconds)), semibold(14.0), ink);
    // The time has its place however long it is, so that the words stand below each other.
    let right = rect.right() - 68.0;
    let (word, color) = match run.deaths {
        0 if running.is_some() => ("now".into(), t.accent),
        0 => (String::new(), t.dim),
        deaths => (plural(deaths as usize, "death"), t.bad),
    };
    let word = p.text(pos2(right, y), Align2::RIGHT_CENTER, word, regular(12.0), color);
    let left = rect.left() + 52.0;
    put(p, pos2(left, y), Align2::LEFT_CENTER, elided(p, name(run), semibold(14.0), t.text, word.left() - 8.0 - left));
    let until = if running.is_some() { "now".into() } else { time(run.ended) };
    let what = if run.is_map { "" } else { "\nNot an ordinary map, so it does not count for the usual time" };
    response.on_hover_text(format!("Monsters of level {}, {} – {until}{}{what}", run.level, time(run.started), died(run)));
}

// ---------- the last days ----------

fn heading(ui: &mut Ui, text: &str) {
    let t = theme();
    let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    let p = ui.painter();
    let text = p.text(rect.left_center(), Align2::LEFT_CENTER, text, semibold(14.0), t.accent);
    p.hline(text.right() + 8.0..=rect.right(), rect.center().y, stroke(1.0, t.line));
}

fn days(ui: &mut Ui, maps: &Maps, now: i64) {
    // The one the player is in has no time yet.
    let runs = since(maps.played.finished(), now - DAYS);
    if runs.iter().any(|run| run.is_map) {
        heading(ui, "Which maps go best");
        levels(ui, runs, maps.played.tells_deaths);
        ui.add_space(8.0);
    }
    heading(ui, "Sessions");
    for (number, runs) in sessions(runs).enumerate() {
        ui.push_id(number, |ui| session_row(ui, runs, now));
    }
}

/// What a waystone of which tier leads there, as far as the level alone tells it.
fn tier(level: u32) -> String {
    match level {
        65..=80 => format!("T{}", level - 64),
        81 => "T16, irradiated".into(),
        _ => String::new(),
    }
}

/// A table with a line for every level of the monsters.
fn levels(ui: &mut Ui, runs: &[Run], tells_deaths: bool) {
    let t = theme();
    let all = by_level(runs);
    let has_enough = all.iter().any(|level| level.maps >= ENOUGH);
    let shown = all.iter().filter(|level| level.maps >= ENOUGH || !has_enough);
    // Where every column ends.
    let columns = |rect: Rect| [0.52, 0.76, 1.0].map(|part| rect.left() + 8.0 + (rect.width() - 16.0) * part);
    let mut row = |height: f32| {
        let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        (full.shrink2(vec2(SIDE as f32, 0.0)), response, ui.painter().clone())
    };
    let (rect, response, p) = row(18.0);
    let y = rect.center().y;
    p.text(pos2(rect.left() + 8.0, y), Align2::LEFT_CENTER, "Area level", regular(12.0), t.faint);
    for (x, title) in columns(rect).into_iter().zip(["Maps", "Usual time", "With a death"]) {
        p.text(pos2(x, y), Align2::RIGHT_CENTER, title, regular(12.0), t.faint);
    }
    response.on_hover_text(
        "The level of the monsters. The tier is that of a plain waystone:\nan irradiated map of the tier below has the same level.",
    );
    for level in shown {
        let (rect, response, p) = row(28.0);
        if response.hovered() {
            p.rect_filled(rect, ROUND, t.hover);
        }
        p.hline(rect.x_range(), rect.top() - 2.0, stroke(1.0, t.line.gamma_multiply(0.6)));
        let y = rect.center().y;
        let number = p.text(pos2(rect.left() + 8.0, y), Align2::LEFT_CENTER, level.level, semibold(14.0), t.text);
        p.text(pos2(number.right() + 7.0, y), Align2::LEFT_CENTER, tier(level.level), regular(12.5), t.faint);
        let share = (level.deadly * 100 + level.maps / 2) / level.maps.max(1);
        let is_deadly = level.deadly * MANY_DEATHS > level.maps;
        let [maps, usual, deadly] = columns(rect);
        p.text(pos2(maps, y), Align2::RIGHT_CENTER, level.maps, regular(13.5), t.text);
        p.text(pos2(usual, y), Align2::RIGHT_CENTER, clock(level.usual), semibold(13.5), t.text);
        let (word, ink) =
            if tells_deaths { (format!("{share}%"), if is_deadly { t.bad } else { t.text }) } else { ("–".into(), t.faint) };
        p.text(pos2(deadly, y), Align2::RIGHT_CENTER, word, regular(13.5), ink);
        if tells_deaths && level.deadly > 0 {
            response.on_hover_text(format!("You have died in {} of {}", level.deadly, plural(level.maps, "map")));
        }
    }
}

fn session_row(ui: &mut Ui, runs: &[Run], now: i64) {
    let t = theme();
    let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), SESSION_HEIGHT), Sense::hover());
    if !ui.is_rect_visible(full) {
        return;
    }
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    let p = ui.painter();
    p.rect_filled(rect, ROUND, t.surface);
    let (above, below) = (rect.top() + 15.0, rect.bottom() - 13.0);
    let (left, right) = (rect.left() + 12.0, rect.right() - 12.0);
    p.text(pos2(left, above), Align2::LEFT_CENTER, day_name(began(runs).unwrap_or(now), now), semibold(14.0), t.text);
    p.text(pos2(left, below), Align2::LEFT_CENTER, hours(runs), regular(12.0), t.faint);
    let count = runs.iter().filter(|run| run.is_map).count();
    p.text(pos2(right, above), Align2::RIGHT_CENTER, plural(count, "map"), semibold(14.0), t.text);
    if let Some(usual) = usual(runs) {
        p.text(pos2(right, below), Align2::RIGHT_CENTER, format!("usually {}", clock(usual)), regular(12.0), t.faint);
    }
    let died = deaths(runs);
    if died > 0 {
        p.text(pos2(right - 104.0, rect.center().y), Align2::RIGHT_CENTER, plural(died, "death"), regular(12.0), t.bad);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_called_as_people_call_it() {
        const DAY: i64 = 86_400;
        // Three in the morning of the 25th of December 2026, which is a Friday.
        let now = 1_798_156_800 + 3 * 3600;
        let names = [0, 4 * 3600, DAY + 4 * 3600, 6 * DAY, 7 * DAY].map(|ago| day_name(now - ago, now));
        assert_eq!(names, ["Today", "Yesterday", "Wednesday", "Saturday", "18 Dec"]);
    }

    #[test]
    fn a_session_begins_with_the_map_entered_first() {
        let run = |started: i64, ended: i64| Run { started, ended, ..Run::default() };
        // The player has come back to the first one after the second one.
        let runs = [run(600, 900), run(0, 1200)];
        assert_eq!((hours(&runs), hours(&[]), began(&[])), ("00:00 – 00:20".into(), String::new(), None));
    }
}
