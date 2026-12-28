//! The list of items and what stands above it.

use super::theme::{rarity_color, regular, semibold, theme};
use super::widgets::{
    confidence_bars, elided, focus_ring, follow_keyboard, gear_tile, good_tile, icon, key_caps, logo, note, pieces, price, put, stroke,
    tablet_tile, Icon, ROUND,
};
use super::{format, orbs, Action, SIDE};
use app::{plural, Entry, State, Status};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    pos2, vec2, Align, Align2, Color32, Frame, Layout, Margin, Painter, Pos2, Rect, Response, RichText, ScrollArea, Sense, StrokeKind, Ui,
    Vec2,
};
use item::{table, Class, Item, Kind, Measure, PROPS};
use pricing::Confidence;
use settings::hotkey::{Hotkey, ALT, SHIFT};
use settings::Settings;
use trade::{currency_names, MOST_COUNTED};

const ROW_HEIGHT: f32 = 54.0;
const COMPACT_HEIGHT: f32 = 32.0;
/// The room for the price and for the line below it. It is there before they are, so that what stands to
/// the left of them is cut at the same place all the time.
const PRICE_WIDTH: f32 = 136.0;
const RANGE_WIDTH: f32 = 96.0;

/// Chips that turn the properties on and off for every search.
pub fn property_filter(ui: &mut Ui, settings: &Settings, actions: &mut Vec<Action>) {
    let t = theme();
    Frame::new().inner_margin(Margin { left: SIDE, right: SIDE, top: 10, bottom: 8 }).show(ui, |ui| {
        const GAP: f32 = 5.0;
        let width = ui.available_width();
        let font = || regular(12.0);
        let galleys: Vec<_> = PROPS.iter().map(|p| ui.painter().layout_no_wrap(p.label.into(), font(), Color32::PLACEHOLDER)).collect();
        let text: f32 = galleys.iter().map(|g| g.size().x).sum();
        let count = PROPS.len() as f32;
        // Exactly as wide as the list below.
        let padding = ((width - text - GAP * (count - 1.0)) / count / 2.0).max(4.0);
        let (row, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        let mut x = row.left();
        for (prop, galley) in PROPS.iter().zip(galleys) {
            let rect = Rect::from_min_size(pos2(x, row.top()), vec2(galley.size().x + padding * 2.0, row.height()));
            x = rect.right() + GAP;
            let response = ui.interact(rect, ui.scope_id().with(prop.key), Sense::click());
            let on = settings.is_on(prop.key);
            let (fill, border, ink) = match (on, response.hovered()) {
                (true, _) => (t.selected, t.accent.gamma_multiply(0.75), t.text),
                (false, true) => (t.hover, t.line, t.text),
                (false, false) => (t.inset, t.line, t.faint),
            };
            ui.painter().rect(rect, ROUND, fill, stroke(1.0, border), StrokeKind::Inside);
            let pos = rect.center() - galley.size() / 2.0;
            ui.painter().galley_with_override_text_color(pos, galley, ink);
            focus_ring(ui, rect, &response);
            let hint = format!(
                "Compare by {}: {}.\nIgnored on waystones that have less than {}% of it.",
                prop.label,
                if on { "on" } else { "off" },
                settings.notable(prop)
            );
            if response.on_hover_text(hint).clicked() {
                actions.push(Action::ToggleProperty(prop.key));
            }
        }
    });
}

pub fn empty(ui: &mut Ui, state: &State) {
    let t = theme();
    let height = ui.available_height();
    // On a low panel the words need the place of everything else.
    let is_low = height < 420.0;
    let (picture, gap) = if is_low { (56.0, 8.0) } else { (100.0, 18.0) };
    ui.vertical_centered(|ui| {
        ui.add_space((height * 0.5 - 188.0).max(gap - 6.0));
        let (rect, _) = ui.allocate_exact_size(vec2(420.0_f32.min(ui.available_width()), picture), Sense::hover());
        let p = ui.painter();
        for (r, alpha) in [(54.0, 0.05), (42.0, 0.07)].into_iter().filter(|_| !is_low) {
            p.circle_filled(rect.center(), r, t.accent.gamma_multiply(alpha));
        }
        logo(p, rect.center(), 34.0);
        // Everything the program knows: a waystone, and the tablets going away on both sides of it.
        for (i, tablet) in table::types().iter().enumerate() {
            let step = (i / 2) as f32;
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let center = rect.center() + vec2(side * (70.0 + step * (41.0 - step * 2.0)), step * 3.0);
            orbs::tablet(p, center, 44.0 - step * 6.0, tablet.name(), tablet.name(), 1.0 - step * 0.2);
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Nothing to price yet").font(semibold(20.0)).color(t.text));
        ui.add_space(2.0);
        note(ui, "One press adds a waystone, a tablet, currency, a rare or a unique item.", t.dim);
        let s = &state.settings;
        // One with Shift or Alt adds a single item for every press.
        if Hotkey::parse(&s.hotkey_add).is_ok_and(|hotkey| hotkey.modifiers & (SHIFT | ALT) == 0) {
            note(ui, "Hold the hotkey and move over waystones and tablets to price all of them.", t.dim);
        }
        ui.add_space(gap);
        let keys = [
            (&s.hotkey_add, "price the item under the cursor"),
            (&s.hotkey_total, "add up the prices in the inventory"),
            (&s.hotkey_toggle, "show or hide this panel"),
        ];
        for (hotkey, what) in keys.into_iter().filter(|(hotkey, _)| !hotkey.is_empty()) {
            ui.allocate_ui_with_layout(vec2(380.0, 30.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(vec2(380.0, 30.0));
                // The keys end where the descriptions begin.
                ui.allocate_ui_with_layout(vec2(140.0, 30.0), Layout::right_to_left(Align::Center), |ui| {
                    ui.set_min_width(140.0);
                    key_caps(ui, hotkey);
                });
                ui.add_space(4.0);
                ui.label(RichText::new(what).size(13.5).color(t.dim));
            });
        }
        ui.add_space(gap);
        let (color, text) =
            if state.game_found { (t.good, "Path of Exile 2 is running") } else { (t.faint, "Waiting for Path of Exile 2") };
        let galley = ui.painter().layout_no_wrap(text.into(), regular(12.5), t.dim);
        let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(16.0, 4.0), Sense::hover());
        ui.painter().circle_filled(rect.left_center() + vec2(4.0, 0.0), 3.5, color);
        put(ui.painter(), rect.right_center(), Align2::RIGHT_CENTER, galley);
        // The prices and this panel would be behind the game otherwise.
        note(ui, "The game has to be in Windowed Fullscreen.", t.faint);
    });
}

pub fn list(ui: &mut Ui, state: &State, scroll_to: Option<u64>, actions: &mut Vec<Action>) {
    ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = if state.settings.compact { 2.0 } else { 4.0 };
        for entry in state.shown() {
            // The id belongs to the item, not to the place: the list may change under the mouse.
            let response = ui.push_id(entry.id, |ui| row(ui, entry, state)).inner;
            if scroll_to == Some(entry.id) {
                // At once: rows on the move are hard to click.
                response.scroll_to_me_animation(None, ScrollAnimation::none());
            }
            if response.clicked() {
                let is_open = state.settings.details_open && state.selected == Some(entry.id);
                actions.push(if is_open { Action::CloseDetails } else { Action::Pick(entry.id) });
            }
            if response.middle_clicked() {
                actions.push(Action::Remove(entry.id));
            }
        }
        ui.add_space(4.0);
    });
}

fn row(ui: &mut Ui, entry: &Entry, state: &State) -> Response {
    let t = theme();
    let compact = state.settings.compact;
    let height = if compact { COMPACT_HEIGHT } else { ROW_HEIGHT };
    let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    follow_keyboard(&response);
    if !ui.is_rect_visible(full) {
        return response;
    }
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    let selected = state.selected == Some(entry.id);
    let fill = if selected {
        t.selected
    } else if response.hovered() {
        t.hover
    } else {
        t.surface
    };
    let p = ui.painter();
    p.rect_filled(rect, ROUND, fill);
    if selected || response.has_focus() {
        p.rect_stroke(rect, ROUND, stroke(1.0, t.accent.gamma_multiply(0.8)), StrokeKind::Inside);
    }
    let item = &entry.item;
    let rarity = rarity_color(item.rarity);
    let bar = Rect::from_min_size(rect.min + vec2(5.0, 7.0), vec2(3.0, rect.height() - 14.0));
    p.rect_filled(bar, 1, rarity.gamma_multiply(0.85));

    let badge_right = badge(p, item, pos2(rect.left() + 33.0, rect.center().y), compact);

    let right = rect.right() - 12.0;
    let (price_left, below_left) = price_column(ui, entry, state, rect.with_max_x(right), compact);
    if let Status::Failed(why) = &entry.status {
        let place = rect.with_min_x(price_left.min(below_left));
        // Senses only hovering, so clicks still go to the row.
        ui.interact(place, response.id.with("failure"), Sense::hover()).on_hover_text(format::capitalized(why));
    }
    let price_starts = price_left;
    let (price_left, below_left) = (price_left.min(right - PRICE_WIDTH), below_left.min(right - RANGE_WIDTH));

    let left = badge_right + 10.0;
    let mut right = price_left - 12.0;
    let dangers: Vec<&str> = state.settings.dangers(item).collect();
    if !dangers.is_empty() {
        let center = if compact { pos2(right - 5.0, rect.center().y) } else { pos2(left + 5.0, rect.bottom() - 16.5) };
        icon(ui.painter(), Icon::Warning, center, 5.5, t.bad);
        // Senses only hovering, so clicks still go to the row.
        ui.interact(Rect::from_center_size(center, vec2(18.0, 18.0)), response.id.with("dangers"), Sense::hover()).on_hover_ui(|ui| {
            for line in &dangers {
                note(ui, *line, t.bad);
            }
        });
        if compact {
            right -= 18.0;
        }
    }
    let p = ui.painter();
    // The price is that of all of them, so on one line how many there are has to stand beside the longest name too.
    let beside = |[count, _]: [String; 2]| 10.0 + p.layout_no_wrap(format!("{count} ×…"), regular(12.0), t.dim).size().x;
    let kept = if compact { count(entry, state).map_or(0.0, beside) } else { 0.0 };
    let name = elided(p, item.title(), semibold(14.5), rarity, right - left - kept);
    if compact {
        let name = put(p, pos2(left, rect.center().y), Align2::LEFT_CENTER, name);
        // What is said about a stack changes with its price, so it may go up to it.
        let end = if kept > 0.0 { price_starts - 12.0 } else { right };
        let rest = end - name.right() - 10.0;
        // Many of the others have the same name, unlike waystones. Less than this has room for no word.
        if item.waystone().is_none() && rest > 24.0 {
            stats(ui, entry, state, pos2(name.right() + 10.0, name.bottom() - 1.0), rest);
        }
        return response;
    }
    put(p, pos2(left, rect.top() + 8.0), Align2::LEFT_TOP, name);
    let indent = if dangers.is_empty() { 0.0 } else { 15.0 };
    stats(ui, entry, state, pos2(left + indent, rect.bottom() - 9.0), below_left - 12.0 - left - indent);
    response
}

/// The tier of a waystone, or the picture of anything else. Returns where it ends.
pub(super) fn badge(p: &Painter, item: &Item, center: Pos2, compact: bool) -> f32 {
    let badge = Rect::from_center_size(center, vec2(36.0, 22.0));
    let tile = Rect::from_center_size(center, Vec2::splat(if compact { 28.0 } else { 40.0 }));
    match &item.kind {
        Kind::Waystone(stone) => {
            p.rect_filled(badge, 4, theme().inset);
            p.text(center, Align2::CENTER_CENTER, format!("T{}", stone.tier), semibold(13.0), theme().text);
        }
        Kind::Tablet(tablet) => tablet_tile(p, tile, tablet),
        Kind::Good(_) | Kind::Piece(_) => good_tile(p, tile, item),
        Kind::Gear(gear) => gear_tile(p, tile, gear),
    }
    badge.right()
}

/// What is said about how many there are: `340`, and the price of one when it is known.
fn count(entry: &Entry, state: &State) -> Option<[String; 2]> {
    let count = entry.item.count();
    if entry.item.good().is_none() && count == 1 {
        return None;
    }
    let one = entry.result.as_ref().and_then(|result| result.one(state.rates.as_ref()?, &state.settings));
    let one = one.filter(|_| count > 1).map(|one| format!(" × {} {}", one.text(), currency_names(&one.currency).0));
    Some([count.to_string(), one.unwrap_or_else(|| " in the stack".into())])
}

/// Returns the left edges of the upper and the lower line.
fn price_column(ui: &Ui, entry: &Entry, state: &State, area: Rect, compact: bool) -> (f32, f32) {
    let t = theme();
    let p = ui.painter();
    let (right, middle) = (area.right(), area.center().y);
    let say = |text: &str, color: Color32| {
        let left = p.text(pos2(right, middle), Align2::RIGHT_CENTER, text, regular(13.0), color).left();
        (left, left)
    };
    let priced = entry.result.as_ref().and_then(|r| Some((r, r.estimate.price.as_ref()?)));
    let Some((result, suggested)) = priced else {
        return match &entry.status {
            Status::Choosing => say("Not searched", t.faint),
            Status::Pending => say("Queued", t.faint),
            Status::Working => say("Searching…", t.dim),
            Status::Failed(_) => say("Failed", t.bad),
            Status::Done if entry.item.good().is_some() => say("Not exchanged", t.dim),
            Status::Done => say("No listings", t.dim),
        };
    };
    // An outdated price is dimmed until it is found again.
    let fresh = entry.status == Status::Done && !entry.is_outdated();
    let ink = if fresh { t.text } else { t.faint };
    let y = if compact { middle } else { area.top() + 19.0 };
    // One line has no place for the words "Likely more".
    let sign = if compact && result.estimate.from_weaker { "~" } else { "" };
    let amount = format!("{sign}{}", suggested.text());
    let main = price(p, pos2(right, y), Align2::RIGHT_CENTER, 17.0, &amount, &suggested.currency, ink);
    let is_quote = result.estimate.is_quote;
    let left = if is_quote {
        // Nothing was concluded, so there is nothing to be sure about.
        p.text(pos2(main.left() - 5.0, main.center().y + 1.0), Align2::RIGHT_CENTER, "from", regular(12.0), t.faint).left()
    } else {
        let bars = pos2(main.left() - 21.0, main.center().y + 5.0);
        confidence_bars(p, bars, 10.0, if fresh { result.estimate.confidence } else { Confidence::None });
        bars.x
    };
    if compact {
        return (left, left);
    }
    let (text, color) = match &entry.status {
        Status::Failed(_) => ("Could not refresh".into(), t.bad),
        Status::Pending | Status::Working | Status::Choosing => ("Updating…".into(), t.dim),
        Status::Done if !fresh => ("Outdated".into(), t.warn),
        Status::Done if is_quote => (listed(result.total), t.faint),
        // This is the price of weaker ones.
        Status::Done if result.estimate.from_weaker => ("Likely more".into(), t.warn),
        Status::Done if result.stack.is_some() || result.count > 1 => {
            let same = format::same(suggested, entry.item.count(), &state.rates.unwrap_or_default());
            (same.map(|same| format!("≈ {same}")).unwrap_or_default(), t.faint)
        }
        Status::Done => (format::range_of(suggested, state.rates.as_ref()), t.faint),
    };
    let below = p.text(pos2(right, area.bottom() - 9.0), Align2::RIGHT_BOTTOM, text, regular(12.0), color);
    (left, below.left())
}

/// How many similar ones there are.
fn listed(total: Option<u64>) -> String {
    match total {
        Some(MOST_COUNTED..) => format!("{}k+ listed", MOST_COUNTED / 1000),
        Some(total) => format!("{total} listed"),
        None => String::new(),
    }
}

fn stats(ui: &Ui, entry: &Entry, state: &State, left_bottom: Pos2, width: f32) {
    let item = &entry.item;
    let t = theme();
    let p = ui.painter();
    let mut measures = item.measures();
    // The line may be cut, so what the price comes from stands first, and what nobody pays for last.
    measures.sort_by_cached_key(|(measure, _)| item.role(*measure) as u8);
    let values: Vec<(String, String)> = measures
        .into_iter()
        .filter_map(|(measure, value)| match measure {
            Measure::Property(_) if value == 0 => None,
            Measure::Property(_) => Some((format!("{} ", measure.code()), format!("{value}  "))),
            Measure::Uses => Some((String::new(), format!("{}  ", plural(value.max(0) as usize, "use")))),
            Measure::Points => Some((String::new(), format!("{}  ", plural(value.max(0) as usize, "Ascendancy Point")))),
            Measure::Trait(_) | Measure::Far(_) | Measure::Present(_) => None,
            Measure::Modifier(_) if measure.is_flag() => Some((format!("{}  ", measure.label()), String::new())),
            Measure::Modifier(_) => Some((format!("{} ", measure.label()), format!("{}  ", format::measure(measure, value)))),
        })
        .collect();
    let mut parts: Vec<(&str, Color32)> = Vec::new();
    if item.unidentified {
        parts.push(("Unidentified  ", t.warn));
    }
    for (label, value) in &values {
        parts.push((label, t.faint));
        parts.push((value, t.dim));
    }
    if item.corrupted {
        parts.push(("Corrupted", t.bad));
    }
    if let Some(gear) = item.gear() {
        // Its name says nothing, and what it has is told in the words of the game. That of a magic one is its type too.
        let base = Some((gear.base.as_str(), t.dim)).filter(|(base, _)| *base != item.name);
        let signs = [(item.unidentified, "Unidentified", t.warn), (item.corrupted, "Corrupted", t.bad)];
        let signs = signs.into_iter().filter(|(on, ..)| *on).map(|(_, text, color)| (text, color));
        let affixes = gear.modifiers.iter().filter(|modifier| modifier.source.is_affix());
        let own = affixes.flat_map(|modifier| &modifier.stats).map(|stat| (stat.text.as_str(), t.faint));
        let all = base.into_iter().chain(signs).chain(own);
        parts = all.flat_map(|piece| [("  ·  ", t.faint), piece]).skip(1).collect();
    }
    let count = count(entry, state);
    if let Some([count, each]) = &count {
        parts.extend([(count.as_str(), t.dim), (each.as_str(), t.faint)]);
    }
    if parts.is_empty() {
        let nothing = match item.class() {
            Class::Gear => "No modifiers",
            Class::Piece => "Sold only on the trade site",
            _ => "No bonuses",
        };
        parts.push((nothing, t.faint));
    }
    let line = pieces(p, regular(12.0), &parts, width);
    let cut = line.elided;
    let place = put(p, left_bottom, Align2::LEFT_BOTTOM, line);
    if cut {
        // Senses only hovering, so clicks still go to the row.
        let whole: String = parts.iter().map(|(text, _)| *text).collect();
        ui.interact(place, ui.scope_id().with("values"), Sense::hover()).on_hover_text(whole.trim_end());
    }
}
