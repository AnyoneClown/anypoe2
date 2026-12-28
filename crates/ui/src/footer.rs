//! The lines below the list: what is going on, what everything is worth, and the main buttons.

use super::theme::{semibold, theme};
use super::widgets::{button, icon, link, note, Icon, Tone};
use super::{format, proxies, Action, SIDE};
use app::{count, State, Trouble, Update};
use eframe::egui::{vec2, Align, Color32, Label, Layout, Rect, Response, RichText, Sense, Ui};
use net::Health;
use std::time::Instant;
use update::Release;

/// Returns the place of the line with the messages.
pub fn footer(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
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

    // Everything else is more urgent.
    let news = if queued == 0 && said(state).is_none() && problem(state).is_none() { update(&state.update) } else { None };
    // The total is always there, and whatever there is to say gets the rest of the line.
    let line = one_line(ui, Layout::right_to_left(Align::Center), |ui| {
        let (priced, total) = state.total();
        if priced > 0 {
            ui.label(RichText::new(format!("≈ {}", format::value(total, state.rates.as_ref()))).font(semibold(14.0)).color(t.accent));
            note(ui, format!("{priced} priced"), t.dim);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| match news {
            Some((text, offer)) => {
                ui.scope(|ui| {
                    ui.set_max_width(ui.available_width() - 80.0); // room for the link after a long text
                    Line::of(text, t.text).show(ui, state);
                });
                if let Some((word, hint, action)) = offer {
                    if link(ui, word).on_hover_text(hint).clicked() {
                        actions.push(action);
                    }
                }
            }
            None => status(state, queued).show_with_link(ui, state, actions),
        });
    });
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let hint = "Kinds together, the dearest first.\nNew items still go on top.";
        if button(ui, Some(Icon::Sort), "Sort", Tone::Plain, state.entries.len() > 1).on_hover_text(hint).clicked() {
            actions.push(Action::Arrange);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let any = !state.entries.is_empty();
            if button(ui, Some(Icon::Trash), "Clear", Tone::Danger, any).clicked() {
                actions.push(Action::Clear);
            }
            if button(ui, Some(Icon::Paste), "Paste", Tone::Plain, true)
                .on_hover_text("Add an item copied in the game with Ctrl+C")
                .clicked()
            {
                actions.push(Action::Paste);
            }

            // How many there are is told only by the hint: on the button the number would change its size.
            let stale: Vec<_> = state.entries.iter().filter(|e| e.needs_search()).collect();
            let what = if stale.is_empty() { "items".into() } else { count(stale.iter().copied()) };
            let is_waiting = stale.is_empty() && state.entries.iter().any(|e| e.needs_choice());
            let (tone, hint) = if is_waiting {
                (Tone::Plain, "Nothing to search for again.\nOn a rare or unique item, choose what a similar one must have.".into())
            } else if stale.iter().any(|e| e.is_outdated()) {
                (Tone::Accent, format!("Search again for {what}.\nThe search conditions have changed since some prices were found."))
            } else if any && queued == 0 && stale.is_empty() {
                (Tone::Plain, "Everything was searched for less than 10 minutes ago".into())
            } else {
                (Tone::Plain, format!("Search again for {what} with an old price or a failed search"))
            };
            if button(ui, Some(Icon::Refresh), "Reprice", tone, !stale.is_empty()).on_hover_text(hint).clicked() {
                actions.push(Action::Reprice);
            }
        });
    });
    line
}

/// Only the line with the messages, for a page that has no list. `idle` is said while there is nothing else.
pub fn messages(ui: &mut Ui, state: &State, idle: &str, actions: &mut Vec<Action>) -> Rect {
    let queued = state.entries.iter().filter(|e| e.is_queued()).count();
    one_line(ui, Layout::left_to_right(Align::Center), |ui| {
        if queued == 0 && said(state).is_none() && problem(state).is_none() {
            note(ui, idle, theme().faint);
        } else {
            status(state, queued).show_with_link(ui, state, actions);
        }
    })
}

/// What to click, a hint, and what it does.
type Offer = (&'static str, &'static str, Action);

/// What is said about a newer version, and what the player can do.
fn update(update: &Update) -> Option<(String, Option<Offer>)> {
    let offer = |word, release: &Release| match &release.setup {
        Some(_) => {
            (word, "Loads the new version, closes the program and starts it again.\nThe settings and the list stay.", Action::Update)
        }
        None => ("See it", "Opens its page in the browser", Action::Open(release.page.clone())),
    };
    match update {
        Update::None => None,
        Update::Ready(release) => Some((format!("Version {} is out", release.version), Some(offer("Update", release)))),
        Update::Loading(release) => Some((format!("Loading version {}…", release.version), None)),
        Update::Loaded(..) => Some(("Starting the setup…".into(), None)),
        Update::Failed(release, why) => Some((format!("The update has failed: {why}"), Some(offer("Try again", release)))),
    }
}

/// A line that keeps its height whatever is written on it, so the panel does not jump. Returns its place.
pub fn one_line(ui: &mut Ui, layout: Layout, add: impl FnOnce(&mut Ui)) -> Rect {
    let line = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 20.0));
    ui.allocate_ui_with_layout(line.size(), layout, |ui| {
        ui.set_min_height(line.height());
        add(ui);
    });
    line
}

/// What is said on the line. All messages share it, so that none of them has to push anything away.
pub struct Line {
    text: String,
    color: Color32,
    /// The whole of it, for those who point at the line.
    more: Vec<String>,
    is_problem: bool,
    /// The limits of trade have to do with it.
    with_limits: bool,
    /// It stays until the player says that they have read it.
    trouble: Option<Trouble>,
}

impl Line {
    /// Only this text. If it is cut, all of it is in the hint.
    pub fn of(text: String, color: Color32) -> Self {
        Self { more: vec![text.clone()], text, color, is_problem: false, with_limits: false, trouble: None }
    }

    /// It must be read before anything else.
    fn is_urgent(&self) -> bool {
        self.trouble.is_some_and(|trouble| trouble != Trouble::LeagueOver)
    }

    /// The same with what the player can do about it at the end: take back what was removed, or put away what they have read.
    pub fn show_with_link(&self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
        ui.scope(|ui| {
            // Room for the link after a long text.
            let link = if state.removal.is_some() || self.trouble.is_some() { 45.0 } else { 0.0 };
            ui.set_max_width(ui.available_width() - link);
            self.show(ui, state);
        });
        if let Some(trouble) = self.trouble.filter(|_| link(ui, "OK").on_hover_text("Puts this message away").clicked()) {
            actions.push(Action::Dismiss(trouble));
        }
        // Something else may have been said since then, so the hint tells what the link is about.
        if state.removal.as_ref().is_some_and(|removal| link(ui, "Undo").on_hover_text(&removal.text).clicked()) {
            actions.push(Action::Undo);
        }
    }

    pub fn show(&self, ui: &mut Ui, state: &State) -> Response {
        if self.is_problem {
            let (rect, _) = ui.allocate_exact_size(vec2(13.0, 16.0), Sense::hover());
            icon(ui.painter(), Icon::Warning, rect.center(), 5.5, self.color);
        }
        let text = Label::new(RichText::new(&self.text).size(12.5).color(self.color));
        let response = ui.add(text.truncate().show_tooltip_when_elided(false));
        if self.more.is_empty() && !self.with_limits {
            return response;
        }
        response.on_hover_ui(|ui| {
            for text in &self.more {
                note(ui, text, theme().text);
            }
            if self.with_limits {
                proxies::summary(ui, state);
            }
        })
    }
}

/// The last thing that was said, for as long as it is worth reading.
pub fn said(state: &State) -> Option<Line> {
    let notice = [&state.notice, &state.removal].into_iter().flatten().max_by_key(|notice| notice.at)?;
    let color = if notice.is_warning { theme().warn } else { theme().text };
    Some(Line::of(notice.text.clone(), color))
}

/// What does not work until it is fixed, the most important first.
pub fn problem(state: &State) -> Option<Line> {
    let connection = [state.network.problem(), state.trade_problem.as_deref()];
    let with_limits = connection.iter().any(Option::is_some);
    let other = |text| (None, text);
    let troubles = state.troubles.iter().map(|(trouble, text)| (Some(*trouble), Some(text.as_str())));
    let (league, troubles): (Vec<_>, Vec<_>) = troubles.partition(|(trouble, _)| *trouble == Some(Trouble::LeagueOver));
    let all = [other(state.game_problem.as_deref())].into_iter().chain(troubles).chain(connection.map(other)).chain(league);
    let all = all.chain([other(state.hotkey_problem.as_deref())]);
    let (troubles, more): (Vec<_>, Vec<_>) = all.filter_map(|(trouble, text)| Some((trouble, format::capitalized(text?)))).unzip();
    let text = brief(more.first()?).into();
    Some(Line { text, color: theme().warn, more, is_problem: true, with_limits, trouble: troubles[0] })
}

/// The same for a page that has something else to say as long as nothing of the player is in danger.
pub fn trouble(state: &State) -> Option<Line> {
    problem(state).filter(|line| line.trouble.is_some())
}

fn status(state: &State, queued: usize) -> Line {
    let plain = |text: String| Line { more: Vec::new(), with_limits: true, ..Line::of(text, theme().dim) };
    if let Some(said) = said(state) {
        return said;
    }
    match problem(state) {
        // Without the keys there is nothing to price, and everything else can wait until there is. The prices come without
        // anybody looking, but a list that cannot be saved is lost.
        Some(problem) if queued == 0 || state.game_problem.is_some() || problem.is_urgent() => problem,
        // This is why the prices do not come.
        Some(problem) if state.is_stuck() => Line { text: format!("{}, {}", problem.text, next_step(state)), ..problem },
        _ if queued > 0 => match waiting(state) {
            Some(what) => plain(format!("{queued} waiting, {what}")),
            None => plain(format!("Pricing, {queued} left")),
        },
        _ if state.entries.is_empty() => plain(String::new()),
        _ => plain(count(&state.entries)),
    }
}

/// What the queue waits for, if it does. The time comes last, so the words before it do not move.
fn waiting(state: &State) -> Option<String> {
    let routes = &state.network.routes;
    let has = |health: fn(&Health) -> bool| routes.iter().any(|r| health(&r.health));
    let limited = |until: Option<Instant>| until.is_some_and(|until| until > Instant::now());
    let free = routes.iter().any(|r| r.health == Health::Works && !limited(r.limited_until));
    if !free && has(|h| *h == Health::Checking) {
        // The queue looks every moment whether a check has ended, so there is nothing to count down.
        return Some("checking the proxies".into());
    }
    let left = state.waiting_until?.checked_duration_since(Instant::now())?;
    let what = if state.trade_problem.is_none() && has(|h| *h == Health::Works) { "trade limit" } else { "next try in" };
    Some(format!("{what} {}", format::countdown(left.as_secs() + 1)))
}

fn next_step(state: &State) -> String {
    waiting(state).unwrap_or_else(|| "trying again".into())
}

/// The beginning of a problem: what does not work. The rest explains it.
fn brief(problem: &str) -> &str {
    let end = [". ", ": ", " ("].iter().filter_map(|sign| problem.find(sign)).min();
    &problem[..end.unwrap_or(problem.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_is_told_from_its_explanation() {
        for (problem, short) in [
            ("no connection (the address was not found)", "No connection"),
            ("trade answered 403. Open the trade site in a browser to see why", "Trade answered 403"),
            ("Could not load the leagues: trade answered 503", "Could not load the leagues"),
            ("Another program is using Ctrl+.. Close it or choose another hotkey", "Another program is using Ctrl+."),
            ("trade answered 503", "Trade answered 503"),
            ("", ""),
        ] {
            assert_eq!(brief(&format::capitalized(problem)), short);
        }
    }

    #[test]
    fn only_a_warning_has_the_color_of_one() {
        // Another test may be changing the theme right now.
        let is_yellow = |state: &State| crate::theme::THEMES.iter().any(|t| t.warn == said(state).unwrap().color);
        let mut state = State::default();
        state.tell("Copied ~b/o 35 chaos");
        assert!(!is_yellow(&state));
        state.notify("The clipboard is busy, try again");
        assert!(is_yellow(&state));
    }
}
