//! The Proxies tab of the settings, and the state of every address in a few words. What is changed
//! here takes effect at once: only a proxy in use can show whether it works.

use super::settings_page::controls::{section, switch};
use super::theme::{example_ink, regular, theme};
use super::widgets::{button, elided, follow_keyboard, icon_button, link, note, put, stroke, Icon, Tone, ROUND};
use super::{format, Action};
use app::State;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Layout, Margin, Rect, RichText, Sense, StrokeKind, Ui};
use net::Usage;
use net::{read_sources, Health, RouteStatus, Source, MOST_PROXIES, TOO_MANY};
use std::time::Instant;

pub(super) const EXAMPLE: &str = "host:port\nhost:port:user:password\nhttps://… (a link to a list)";
const ROW_HEIGHT: f32 = 42.0;

/// What is typed into the tab.
#[derive(Default)]
pub struct Proxies {
    pasted: String,
    /// Why the lines still in the field were not added.
    refused: Option<&'static str>,
}

impl Proxies {
    /// Something is in the field and would be lost.
    pub fn has_unsaved(&self) -> bool {
        !self.pasted.trim().is_empty()
    }

    pub fn show(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
        let t = theme();
        section(ui, "Where requests are sent from");
        note(
            ui,
            "Trade counts searches separately for every address. The least used address is taken every time, and none goes over \
             its limit. Changes on this tab take effect at once.",
            t.faint,
        );
        let proxies = &state.settings.proxies;
        let mut own = state.settings.own_connection;
        if !proxies.is_empty() {
            switch(ui, "Use my own connection too", "Otherwise trade sees only the proxies", &mut own);
            if own != state.settings.own_connection {
                actions.push(Action::UseOwnConnection(own));
            }
        }
        ui.add_space(8.0);
        for route in state.network.routes.iter().filter(|r| r.source.is_empty()) {
            row(ui, route, 0.0);
        }

        section(ui, "Proxies");
        if proxies.is_empty() {
            note(ui, "None. Your own connection is enough for about 25 searches in five minutes.", t.faint);
        } else {
            let working: Vec<_> = state.network.routes.iter().filter(|r| !r.source.is_empty() && r.health == Health::Works).collect();
            let limited = working.iter().filter(|r| time_left(r.limited_until).is_some()).count();
            ui.horizontal(|ui| {
                let limited = if limited > 0 { format!(", {limited} at the limit") } else { String::new() };
                let word = if working.len() == 1 { "works" } else { "work" };
                note(ui, format!("{} {word}{limited}", working.len()), t.dim);
                // At the edge, or the text would move one of them to the place of the other.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if proxies.len() > 1 && link(ui, "Remove all").clicked() {
                        actions.push(Action::RemoveAllProxies);
                    }
                    if link(ui, "Check again").on_hover_text("Also reads the lists again").clicked() {
                        actions.push(Action::CheckProxies);
                    }
                });
            });
        }
        for text in proxies {
            let routes: Vec<_> = state.network.routes.iter().filter(|r| r.source == *text).collect();
            ui.add_space(4.0);
            let width = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.allocate_ui_with_layout(vec2(width - 30.0, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.set_min_width(width - 30.0); // the button stays at the edge whatever is written here
                    match Source::parse(text) {
                        Ok(source @ Source::List(_)) => {
                            list_title(ui, state, text, &source.name(), routes.len());
                            routes.iter().for_each(|route| row(ui, route, 12.0));
                        }
                        Ok(source) => {
                            ui.set_min_height(ROW_HEIGHT); // also before it is known whether it works
                            match routes.first() {
                                Some(route) => row(ui, route, 0.0),
                                None => drop(note(ui, format!("{}: {}", source.name(), unused(state, text)), t.faint)),
                            }
                        }
                        Err(_) => {}
                    }
                });
                if icon_button(ui, Icon::Trash, vec2(26.0, 26.0), "Remove").clicked() {
                    actions.push(Action::RemoveProxies(vec![text.clone()]));
                }
            });
        }

        ui.add_space(12.0);
        let field = egui::TextEdit::multiline(&mut self.pasted)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .hint_text(RichText::new(EXAMPLE).color(example_ink(t)))
            .margin(Margin::symmetric(8, 6));
        let pasted = egui::ScrollArea::vertical().id_salt("pasted").max_height(140.0).show(ui, |ui| ui.add(field)).inner;
        follow_keyboard(&pasted);
        if let Some(why) = self.refused {
            note(ui, why, t.bad);
        }
        if button(ui, Some(Icon::Plus), "Add", Tone::Plain, self.has_unsaved()).clicked() {
            let (good, mut bad, mut why) = read_sources(&self.pasted);
            let mut good: Vec<String> = good.iter().map(Source::text).filter(|text| !proxies.contains(text)).collect();
            let rest = good.split_off(good.len().min(MOST_PROXIES.saturating_sub(proxies.len())));
            if !rest.is_empty() {
                why = Some(TOO_MANY);
                bad.extend(rest);
            }
            (self.pasted, self.refused) = (bad.join("\n"), why);
            if !good.is_empty() {
                actions.push(Action::AddProxies(good));
            }
        }
        ui.add_space(4.0);
        note(ui, "HTTP and SOCKS proxies, one on every line. They are kept in settings.json together with their passwords.", t.faint);
    }
}

/// Why no address in use comes from this line.
fn unused(state: &State, line: &str) -> &'static str {
    state.network.unused.iter().find(|(text, _)| text == line).map_or("loading…", |(_, why)| why)
}

fn list_title(ui: &mut Ui, state: &State, link: &str, name: &str, found: usize) {
    let t = theme();
    let problem = state.network.failed_lists.iter().find(|(failed, _)| failed == link).map(|(_, why)| why);
    let (text, color) = match problem {
        Some(why) => (format!("List from {name}: {why}"), t.bad),
        None if found == 0 => (format!("List from {name}: {}", unused(state, link)), t.dim),
        None => (format!("List from {name}: {}", plural_proxies(found)), t.dim),
    };
    note(ui, text, color);
}

fn plural_proxies(n: usize) -> String {
    if n == 1 {
        "1 proxy".into()
    } else {
        format!("{n} proxies")
    }
}

/// Seconds until the moment, unless it has passed.
fn time_left(until: Option<Instant>) -> Option<u64> {
    until?.checked_duration_since(Instant::now()).map(|d| d.as_secs() + 1)
}

/// The state in a few words, and in more words if there is something to explain.
fn describe(route: &RouteStatus) -> (String, Color32, Option<String>) {
    let t = theme();
    match &route.health {
        Health::Checking => ("Checking…".into(), t.dim, None),
        Health::Down { until, why } => {
            let next = time_left(Some(*until)).map(|left| format!(". Next check in {}", format::countdown(left))).unwrap_or_default();
            ("Not working".into(), t.bad, Some(format!("{}{next}", format::capitalized(why))))
        }
        Health::Works => match time_left(route.limited_until) {
            Some(left) => (format!("Limit reached, {} left", format::countdown(left)), t.warn, None),
            None => ("Ready".into(), t.good, None),
        },
    }
}

/// The limit that is the closest to being used up.
fn tightest(usage: &[Usage]) -> Option<&Usage> {
    let now = Instant::now();
    usage.iter().filter(|u| u.used(now) > 0).max_by(|a, b| a.part(now).total_cmp(&b.part(now)))
}

fn used(usage: &Usage) -> String {
    let used = usage.used(Instant::now()) as u32;
    // Otherwise the address would seem to wait although it could go on.
    let free = if (usage.allowed..usage.max).contains(&used) { ", the rest is kept free" } else { "" };
    format!("{used} of {} searches in {}{free}", usage.max, format::period(usage.period))
}

fn row(ui: &mut Ui, route: &RouteStatus, indent: f32) {
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    if !ui.is_rect_visible(area) {
        return; // there may be a hundred of them
    }
    let t = theme();
    let (state, color, more) = describe(route);
    let usage = tightest(&route.usage);
    let below = more.or_else(|| usage.map(used)).unwrap_or_else(|| "No searches lately".into());

    let rect = area.with_min_x(area.left() + indent);
    let p = ui.painter();
    p.rect(rect, ROUND, t.surface, stroke(1.0, t.line), StrokeKind::Inside);
    p.circle_filled(pos2(rect.left() + 13.0, rect.top() + 14.0), 3.5, color);
    let state = p.text(pos2(rect.right() - 10.0, rect.top() + 14.0), Align2::RIGHT_CENTER, state, regular(12.5), color);
    let name = elided(p, &route.name, regular(13.5), t.text, state.left() - rect.left() - 34.0);
    let name_cut = name.elided;
    put(p, pos2(rect.left() + 24.0, rect.top() + 14.0), Align2::LEFT_CENTER, name);
    let line = elided(p, &below, regular(12.0), t.faint, rect.width() - 34.0);
    let shortened = line.elided;
    put(p, pos2(rect.left() + 24.0, rect.top() + 30.0), Align2::LEFT_CENTER, line);
    if let Some(usage) = usage {
        // How much of the limit is used up, along the lower edge.
        let track = Rect::from_min_max(pos2(rect.left() + 5.0, rect.bottom() - 2.0), pos2(rect.right() - 5.0, rect.bottom()));
        let part = usage.part(Instant::now());
        p.rect_filled(track.with_max_x(track.left() + track.width() * part), 1, color);
    }
    let all: Vec<String> = route.usage.iter().map(used).collect();
    if name_cut || shortened || !all.is_empty() {
        response.on_hover_ui(|ui| {
            if name_cut {
                note(ui, &route.name, t.text);
            }
            if shortened {
                note(ui, &below, t.text);
            }
            all.iter().for_each(|line| drop(note(ui, line, t.dim)));
        });
    }
}

/// What the footer shows about the limits when the cursor is over it.
pub fn summary(ui: &mut Ui, state: &State) {
    const MOST: usize = 12;
    let t = theme();
    ui.label(RichText::new("Trade searches used").font(super::theme::semibold(13.0)).color(t.text));
    let routes = &state.network.routes;
    if let [route] = &routes[..] {
        route.usage.iter().for_each(|u| drop(note(ui, used(u), t.dim)));
    }
    if routes.iter().all(|r| r.usage.is_empty()) {
        note(ui, "None yet", t.dim);
    } else if routes.len() > 1 {
        for route in routes.iter().take(MOST) {
            let (state, color, _) = describe(route);
            let used = tightest(&route.usage).map(|u| format!(", {}", used(u))).unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                note(ui, &route.name, t.text);
                note(ui, format!("{state}{used}"), color);
            });
        }
        if routes.len() > MOST {
            note(ui, format!("and {} more", routes.len() - MOST), t.faint);
        }
    }
    note(ui, "Your own limit is shared with your browser and other tools.", t.faint);
}
