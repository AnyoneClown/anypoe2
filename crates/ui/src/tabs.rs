//! The pages of the panel by their names, and below every name what is going on there.
//!
//! So nobody has to know what a sign means, and whatever the program does by itself is seen without looking for it.

use super::theme::{regular, semibold, theme};
use super::title_bar::Page;
use super::widgets::{elided, focus_ring, put, stroke};
use super::{shop_page, Action};
use app::{Log, Maps, State};
use eframe::egui::{pos2, vec2, Align2, Rect, Sense, Ui};
use journal::{day, Road};
use settings::Settings;

pub const HEIGHT: f32 = 46.0;
/// Space on both sides of all the tabs, and of the name in every one of them.
const SIDE: f32 = 6.0;
const INSIDE: f32 = 11.0;

const TABS: [(Page, &str, &str); 5] = [
    (Page::List, "Prices", "What you have priced in the game"),
    (Page::Shop, "Shop", "What you sell and what you have sold, and whether the prices are still right"),
    (Page::Maps, "Maps", "Every map you have played: how long it took, its boss and what was in it"),
    (Page::Xp, "XP", "How many maps are left to the next level, and what every level took"),
    (Page::Regexes, "Regex", "Your texts for the search field of the stash. One click copies them."),
];

/// What a page is called in the settings. The others were there before the tabs, so they are nothing new.
fn id(page: Page) -> Option<&'static str> {
    match page {
        Page::Maps => Some("maps"),
        Page::Xp => Some("xp"),
        Page::Regexes => Some("regex"),
        _ => None,
    }
}

/// Its id, if the player has never opened this page.
pub fn unseen(settings: &Settings, page: Page) -> Option<&'static str> {
    id(page).filter(|id| !settings.seen_pages.contains(*id))
}

pub fn tabs(ui: &mut Ui, state: &State, page: Page, actions: &mut Vec<Action>) {
    let t = theme();
    let bar = ui.max_rect();
    ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, stroke(1.0, t.line));
    let width = (bar.width() - 2.0 * SIDE) / TABS.len() as f32;
    for (number, (tab, name, hint)) in TABS.into_iter().enumerate() {
        let rect = Rect::from_min_size(pos2(bar.left() + SIDE + number as f32 * width, bar.top()), vec2(width, bar.height()));
        let response = ui.interact(rect, ui.scope_id().with(name), Sense::click());
        let is_open = tab == page;
        let p = ui.painter();
        let ink = if is_open || response.hovered() { t.text } else { t.dim };
        let font = if is_open { semibold(14.5) } else { regular(14.5) };
        let left = rect.left() + INSIDE;
        let word = p.text(pos2(left, rect.top() + 16.0), Align2::LEFT_CENTER, name, font, ink);
        let below = elided(p, &fact(state, tab), regular(12.0), if is_open { t.accent } else { t.faint }, rect.right() - left);
        put(p, pos2(left, rect.top() + 33.0), Align2::LEFT_CENTER, below);
        if is_open {
            let line = Rect::from_x_y_ranges(rect.left() + 4.0..=rect.right() - 4.0, rect.bottom() - 2.0..=rect.bottom());
            p.rect_filled(line, 0, t.accent);
        } else if unseen(&state.settings, tab).is_some() {
            p.circle_filled(pos2(word.right() + 7.0, word.top() + 5.0), 3.0, t.accent);
        }
        focus_ring(ui, rect.shrink2(vec2(4.0, 4.0)), &response);
        if response.on_hover_text(hint).clicked() && !is_open {
            actions.push(Action::Show(tab));
        }
    }
}

/// What is said below the name. It has room for some twelve letters.
fn fact(state: &State, page: Page) -> String {
    match page {
        // It tells the key and not how many are left to price, so nothing changes here with every item.
        Page::List => state.settings.hotkey_add.clone(),
        Page::Shop => shop(state),
        Page::Maps => maps(&state.maps),
        Page::Xp => match Road::of(&state.maps.looks, &state.maps.played) {
            Some(Road { ahead: Some(ahead), .. }) => format!("≈ {} {}", ahead.maps, if ahead.maps == 1 { "map" } else { "maps" }),
            Some(road) => format!("level {}", road.level),
            None => "no level yet".into(),
        },
        Page::Regexes => match state.settings.regexes.len() {
            0 => "none saved".into(),
            count => format!("{count} saved"),
        },
        Page::RegexForm | Page::Item | Page::Settings => String::new(),
    }
}

fn shop(state: &State) -> String {
    match (shop_page::wrong(state), state.shop.wares.len()) {
        (0, 0) if state.shop.checked_at.is_none() => "not checked".into(),
        (0, 0) => "empty".into(),
        (0, count) => format!("{count} for sale"),
        (wrong, _) => format!("{wrong} to change"),
    }
}

fn maps(maps: &Maps) -> String {
    let runs = maps.played.finished();
    let today = day(maps.now());
    match runs.iter().filter(|run| run.is_map && day(run.ended) == today).count() {
        0 if maps.log != Log::Read && runs.is_empty() => "no log yet".into(),
        0 => format!("{} played", runs.iter().filter(|run| run.is_map).count()),
        count => format!("{count} today"),
    }
}
