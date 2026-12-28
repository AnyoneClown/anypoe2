//! The maps the player has played: those of this session, those of the last thirty days, and all that is known about one
//! of them.

mod days;
mod one;
mod session;

use super::details::Details;
use super::footer::{one_line, said, trouble, Line};
use super::theme::{regular, semibold, theme};
use super::widgets::{note, segmented, stroke, toggle, ROUND};
use super::{Action, SIDE};
use app::{Log, State};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, StrokeKind, Ui, UiBuilder,
};
use journal::{clock, date, day, weekday, Run};

const DAYS: i64 = 30 * 86_400;
/// The space inside a card.
const INSIDE: f32 = 13.0;
const FOOTER_HEIGHT: f32 = 58.0;

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Session,
    Days,
}

#[derive(Default)]
pub(super) struct MapsPage {
    tab: Tab,
    /// The map whose details are open, known by the moment it was entered.
    open: Option<i64>,
    /// The rows have to scroll to it. Only what the player does may scroll them.
    scrolls: bool,
}

impl MapsPage {
    pub(super) fn new(with_days: bool, open: Option<i64>) -> Self {
        Self { tab: if with_days { Tab::Days } else { Tab::Session }, open, scrolls: open.is_some() }
    }

    /// Returns the place of the line with the messages.
    pub(super) fn show(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 9));
        let bottom = egui::Panel::bottom("maps").frame(chrome).exact_size(FOOTER_HEIGHT).show_separator_line(false);
        let line = bottom.show(ui, |ui| footer(ui, state, actions)).inner;
        let (maps, now) = (&state.maps, state.maps.now());
        let mut clicked = None;
        let opened = self.open.filter(|_| self.tab == Tab::Session);
        let opened = opened.and_then(|started| maps.played.runs.iter().rposition(|run| run.started == started));
        if let Some(number) = opened {
            let height = Details::height(ui.content_rect().height()).min(400.0);
            let frame = Frame::new().fill(t.background).inner_margin(Margin { left: SIDE, right: SIDE, top: 8, bottom: 0 });
            egui::Panel::bottom("map").frame(frame).exact_size(height).show_separator_line(false).show(ui, |ui| {
                let edge = ui.max_rect().expand2(vec2(SIDE as f32, 8.0));
                ui.painter().hline(edge.x_range(), edge.top(), stroke(1.0, t.line));
                clicked = one::map(ui, maps, number, now);
            });
        }
        let scrolls = std::mem::take(&mut self.scrolls);
        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(ui, |ui| {
            Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 10, bottom: 8 }).show(ui, |ui| {
                let session = if maps.played.is_over(now) && !maps.played.runs.is_empty() { "Last session" } else { "This session" };
                let tabs = [(Tab::Session, session), (Tab::Days, "30 days")];
                if let Some(tab) = segmented(ui, &tabs, self.tab, Some(ui.available_width())) {
                    self.tab = tab;
                }
            });
            ScrollArea::vertical().id_salt(("maps", self.tab as usize)).auto_shrink([false; 2]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                match self.tab {
                    _ if maps.played.runs.is_empty() => nothing(ui, state),
                    Tab::Days if maps.played.finished().is_empty() => nothing(ui, state),
                    Tab::Session => clicked = clicked.or(session::session(ui, maps, self.open, scrolls, now)),
                    Tab::Days => days::days(ui, maps, now),
                }
                ui.add_space(5.0);
            });
        });
        actions.extend(clicked.map(Action::PickMap));
        line
    }

    /// The same row closes what it has opened.
    pub(super) fn pick(&mut self, started: i64) {
        (self.open, self.scrolls) = if self.open == Some(started) { (None, false) } else { (Some(started), true) };
    }
}

/// The clock as it looks over the game, and its switch.
fn footer(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
    let t = theme();
    let (maps, settings) = (&state.maps, &state.settings);
    let mut line = Rect::NOTHING;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let (rect, _) = ui.allocate_exact_size(vec2(84.0, 40.0), Sense::hover());
        let p = ui.painter();
        let session = maps.session();
        let time = clock(if session.is_empty() { 0 } else { maps.played.seconds(maps.now()) });
        let is_bright = settings.clock && maps.is_running();
        // It begins where the widest digits would, so it does not move with the seconds.
        let widest = p.layout_no_wrap(time.replace(|sign: char| sign.is_ascii_digit(), "4"), semibold(18.0), t.text).size().x;
        let begin = pos2(rect.center().x - widest / 2.0, rect.top() + 10.0);
        p.text(begin, Align2::LEFT_CENTER, time, semibold(18.0), if is_bright { t.text } else { t.faint });
        let y = rect.top() + 23.0;
        p.hline(rect.x_range(), y, stroke(2.0, t.line));
        let done = if is_bright { t.accent } else { t.accent.lerp_to_gamma(t.chrome, 0.4) };
        p.hline(rect.left()..=rect.left() + rect.width() * maps.share().unwrap_or(0.0), y, stroke(2.0, done));
        let below = match session.last() {
            None => "no map yet".into(),
            Some(last) if !last.is_map => "not a usual map".into(),
            Some(_) => format!("map {}", session.iter().filter(|run| run.is_map).count()),
        };
        p.text(rect.center_top() + vec2(0.0, 33.0), Align2::CENTER_CENTER, below, regular(12.0), t.dim);

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut is_on = settings.clock;
            if toggle(ui, &mut is_on).on_hover_text("The time in the map, over the game").clicked() {
                actions.push(Action::SwitchClock);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Clock over the game").font(semibold(14.0)).color(t.text));
                let usual = || match settings.hotkey_clock.as_str() {
                    "" => Line::of("the time in the map while you play".into(), t.faint),
                    key => Line::of(format!("or press {key} where you want it"), t.faint),
                };
                line = one_line(ui, Layout::left_to_right(Align::Center), |ui| {
                    let line = said(state).or_else(|| trouble(state)).or_else(|| unread(state));
                    line.unwrap_or_else(usual).show_with_link(ui, state, actions);
                });
            });
        });
    });
    line
}

/// Why nothing new comes from the log, if it does not.
pub(super) fn unread(state: &State) -> Option<Line> {
    match &state.maps.log {
        Log::Failed(why) => Some(Line::of(format!("The log of the game cannot be read: {why}"), theme().warn)),
        _ => None,
    }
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
        // It has its own place, because this one is as wide as the page already.
        ui.allocate_ui_with_layout(vec2(340.0, 0.0), Layout::top_down(Align::Center), |ui| note(ui, text, t.dim));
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

fn deaths(runs: &[Run]) -> usize {
    runs.iter().map(|run| run.deaths as usize).sum()
}

fn name(run: &Run) -> &str {
    if run.name.is_empty() {
        "…" // the game tells it a moment later
    } else {
        &run.name
    }
}

/// `Tycho and Saphira`: the names without the titles.
fn bosses(run: &Run) -> String {
    run.bosses.iter().map(|boss| boss.split(',').next().unwrap_or(boss)).collect::<Vec<_>>().join(" and ")
}

/// A card as wide as the page. Returns the space inside it.
fn card(ui: &mut Ui, height: f32) -> Rect {
    let t = theme();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect(rect, ROUND, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
    rect.shrink2(vec2(INSIDE, 0.0))
}

/// A number, what it is, and a hint.
type Stat = (String, &'static str, &'static str, Color32);

/// Four of them side by side at the top of a card.
fn stats(ui: &Ui, inside: Rect, top: f32, stats: [Stat; 4]) {
    let width = inside.width() / stats.len() as f32;
    for (i, (number, what, hint, ink)) in stats.into_iter().enumerate() {
        let place = Rect::from_min_size(pos2(inside.left() + i as f32 * width, top), vec2(width - 4.0, 44.0));
        let p = ui.painter();
        p.text(pos2(place.left(), place.top() + 13.0), Align2::LEFT_CENTER, number, semibold(20.0), ink);
        p.text(pos2(place.left(), place.top() + 34.0), Align2::LEFT_CENTER, what, regular(12.0), theme().faint);
        let response = ui.interact(place, ui.scope_id().with(("stat", top as i32, i)), Sense::hover());
        if !hint.is_empty() {
            response.on_hover_text(hint);
        }
    }
}

fn died(deaths: usize, tells_deaths: bool) -> Stat {
    let t = theme();
    if !tells_deaths {
        return ("–".into(), "deaths", "They are known only when the game is in English", t.faint);
    }
    let ink = if deaths > 0 { t.bad } else { t.text };
    (deaths.to_string(), if deaths == 1 { "death" } else { "deaths" }, "Your own, not those of your party", ink)
}

/// Keeps the space of the page free on both sides of what is added.
fn within<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().inner_margin(Margin::symmetric(SIDE, 0)).show(ui, add).inner
}

/// A place for something that is painted, and whether it is pointed at or clicked. Only the mouse tells what is meant there, so
/// the keyboard does not stop at it.
fn spot(ui: &Ui, rect: Rect, id: impl egui::AsIdSalt) -> egui::Response {
    ui.interact(rect, ui.scope_id().with(id), Sense::CLICK)
}

fn scroll_to(response: &egui::Response) {
    // At once: rows on the move are hard to click.
    response.scroll_to_me_animation(None, ScrollAnimation::none());
}

/// Controls at this place, whatever comes after them.
fn inside(ui: &mut Ui, rect: Rect) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)))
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
    fn a_boss_is_called_by_the_name_alone() {
        let of = |all: &'static [&'static str]| bosses(&Run { bosses: all, ..Run::default() });
        assert_eq!(of(&["Tycho, the Black Praetor", "Saphira, The Dread Consort"]), "Tycho and Saphira");
        assert_eq!((of(&["The Rabid King"]), of(&[])), ("The Rabid King".into(), String::new()));
    }
}
