//! What similar items cost: the button that searches, and after it who sells such ones and for how much. No price is
//! suggested, because only the player knows how much the rest of the item is worth.

use crate::theme::{rarity_color, regular, semibold, theme};
use crate::widgets::{flat, flat_width, icon, link, note, stroke, Icon, FLAT};
use crate::{format, place, Action};
use app::{Entry, State, Status};
use eframe::egui::{
    pos2, vec2, Align, Align2, Color32, CursorIcon, Frame, Layout, Popup, PopupCloseBehavior, Pos2, Rect, RichText, ScrollArea, Sense,
    StrokeKind, Ui, Vec2,
};
use item::gear::{trait_of, Gear, Ink, Look};
use item::{Item, Limits, Measure, Rarity};
use pricing::{Choice, Comparable, PriceResult, QuerySpec, Shown, Terms};
use settings::{Choice as _, Settings};
use trade::{search_page_url, unix_now, Presence, Rates, MOST_COUNTED};

/// A row of the table, and its head.
const ROW: f32 = 22.0;
const HEAD: f32 = 21.0;
/// So many rows are always there. The empty ones wait for the answer.
const ROWS: usize = 20;
/// With more rows than this and fewer usual currencies than that, most of them are hardly meant to be sold.
const MANY: usize = 15;
const USUAL: usize = 5;
const TOO_MUCH: &str = "Nobody sells anything with all of that. Choose less, or lower a limit";
/// Room for a dot in the last column.
const DOT: f32 = 14.0;

/// Before the search. Returns whether the player wants it.
pub(super) fn search_row(ui: &mut Ui, rest: Rect, item: &Item, limits: &Limits, state: &State, actions: &mut Vec<Action>) -> bool {
    let search = Rect::from_min_size(rest.min, vec2(80.0, FLAT));
    let is_clicked = flat(ui, search, "Search", None, true).clicked();
    trade_button(ui, rest.right_top(), actions, || page_of(item, limits.clone(), state));
    is_clicked
}

/// The same search on the trade site.
fn page_of(item: &Item, limits: Limits, state: &State) -> String {
    let shown = Shown { one_per_seller: true, up_to: None };
    let query = QuerySpec::with_limits(item, limits, &state.settings).to_json(&state.settings, shown);
    search_page_url(&state.settings.league, &query)
}

fn trade_button(ui: &mut Ui, corner: Pos2, actions: &mut Vec<Action>, url: impl FnOnce() -> String) {
    let width = flat_width(ui, "Trade", true);
    let place = Rect::from_min_size(corner - vec2(width, 0.0), vec2(width, FLAT));
    if flat(ui, place, "Trade", Some(Icon::Open), true).on_hover_text("Open this search on the trade site").clicked() {
        actions.push(Action::Open(url()));
    }
}

/// After the search: how many there are, on what terms, and the table.
pub(super) fn offers(ui: &mut Ui, rest: Rect, entry: &Entry, gear: &Gear, choice: &mut Choice, state: &State, actions: &mut Vec<Action>) {
    if let Status::Failed(why) = &entry.status {
        let bottom = failed(ui, rest, entry, why, state, actions);
        // The older prices are still worth more than none, as they are in the list. What was found for another choice says
        // nothing about this one.
        let is_answer = |result: &&PriceResult| entry.has_same_choice(&state.settings) && !result.estimate.comparables.is_empty();
        let result = entry.result.as_ref().filter(is_answer);
        let area = Rect::from_min_max(pos2(rest.left(), bottom + 6.0), pos2(rest.right(), rest.bottom() - 6.0));
        if result.is_some() && area.height() >= HEAD + ROW {
            table(ui, area, entry, gear, choice, result, state);
        }
        return;
    }
    // While another search is on its way, the older answer says nothing about it.
    let result = entry.result.as_ref().filter(|_| !(entry.is_queued() && entry.is_outdated()));
    let t = theme();
    let middle = rest.top() + FLAT / 2.0;
    let total = result.map_or("...".to_string(), |result| match result.total {
        Some(MOST_COUNTED..) => format!("{MOST_COUNTED}+"),
        Some(total) => total.to_string(),
        None => "?".into(),
    });
    let matched =
        ui.painter().text(pos2(rest.left() + 8.0, middle), Align2::LEFT_CENTER, format!("Matched: {total}"), regular(14.0), t.faint);
    if let Some(result) = result {
        let end = online(ui, pos2(matched.right() + 14.0, rest.top()), choice, state);
        trade_button(ui, rest.right_top(), actions, || result.url.clone());
        if entry.needs_search() {
            // It is only told when it matters, and beside it nothing else can be there.
            let hint =
                if entry.is_outdated() { "The settings have changed since then" } else { "These were found more than 10 minutes ago" };
            let again = place(ui, pos2(end + 10.0, rest.top() + 1.0), vec2(100.0, FLAT), Layout::left_to_right(Align::Center), |ui| {
                link(ui, "Search again").on_hover_text(hint).clicked()
            });
            if again {
                actions.push(Action::Search(entry.id, entry.custom.clone()));
            }
        }
    }
    let below = Rect::from_min_max(pos2(rest.left(), rest.top() + FLAT + 6.0), pos2(rest.right(), rest.bottom() - 6.0));
    let all = result.map_or(&[][..], |result| &result.estimate.comparables);
    // Whoever asks for something that hardly anybody pays with does not want to sell it.
    let is_unusual = all.len() > MANY && all.iter().filter(|c| is_usual(c)).count() < USUAL;
    let notice = if is_unusual { 44.0 } else { 0.0 };
    let area = below.with_max_y(below.bottom() - notice);
    table(ui, area, entry, gear, choice, result, state);
    if is_unusual {
        let bar = Rect::from_min_max(pos2(below.left(), area.bottom() + 6.0), below.max);
        ui.painter().rect_stroke(bar, 4, stroke(1.5, t.line), StrokeKind::Inside);
        let text = "Mostly non-standard currency";
        ui.painter().text(pos2(bar.left() + 9.0, bar.center().y), Align2::LEFT_CENTER, text, regular(14.0), t.dim);
        let width = flat_width(ui, "Filter by Exalt/Divine", false);
        let button = Rect::from_center_size(pos2(bar.right() - 8.0 - width / 2.0, bar.center().y), vec2(width, FLAT));
        if flat(ui, button, "Filter by Exalt/Divine", None, true).clicked() {
            choice.terms.currency = Some("exalted_divine");
        }
    }
}

fn is_usual(c: &Comparable) -> bool {
    let currency = c.listing.currency.as_str();
    let is_small = matches!(currency, "aug" | "regal" | "transmute") && c.listing.amount < 30.0;
    is_small || ["chaos", "exalted", "divine"].iter().any(|usual| currency.contains(usual))
}

/// Trade has refused, or could not be reached. Returns where that ends. The buttons stand beside its name and not below it, so
/// that there is room for the older prices in a low window too.
fn failed(ui: &mut Ui, rest: Rect, entry: &Entry, why: &str, state: &State, actions: &mut Vec<Action>) -> f32 {
    let t = theme();
    let left = rest.left() + 14.0;
    let mut job =
        eframe::egui::text::LayoutJob::simple(format!("Error: {}", format::capitalized(why)), regular(14.0), t.text, rest.width() - 28.0);
    job.wrap.max_rows = 4;
    let text = ui.painter().layout_job(job);
    let height = 36.0 + text.size().y + 10.0;
    let area = Rect::from_min_size(rest.min, vec2(rest.width(), height));
    ui.painter().rect_stroke(area, 4, stroke(1.0, t.bad), StrokeKind::Inside);
    ui.painter().text(pos2(left, area.top() + 18.0), Align2::LEFT_CENTER, "Trade site request failed", regular(14.0), t.bad);
    ui.painter().galley(pos2(left, area.top() + 36.0), text, t.text);
    let browser = Rect::from_min_size(pos2(area.right() - 8.0 - 74.0, area.top() + 7.0), vec2(74.0, FLAT));
    let retry = browser.translate(vec2(-78.0, 0.0));
    if flat(ui, retry, "Retry", None, true).clicked() {
        actions.push(Action::Search(entry.id, entry.custom.clone()));
    }
    if flat(ui, browser, "Browser", None, true).on_hover_text("Open this search on the trade site").clicked() {
        let limits = entry.custom.clone().unwrap_or_default();
        actions.push(Action::Open(page_of(&entry.item, limits, state)));
    }
    area.bottom()
}

// ---------- on what terms ----------

const STATUS: [(&str, &str); 4] =
    [("available", "Instant or Online"), ("securable", "Instant"), ("online", "Online"), ("any", "Offline & Online")];
const LISTED: [(&str, &str); 7] = [
    ("any", "Listed: Any Time"),
    ("1day", "1 Day Ago"),
    ("3days", "3 Days Ago"),
    ("1week", "1 Week Ago"),
    ("2weeks", "2 Weeks Ago"),
    ("1month", "1 Month Ago"),
    ("2months", "2 Months Ago"),
];
const CURRENCIES: [(&str, &str); 5] = [
    ("", "Any Currency"),
    ("exalted", "Exalted Orbs"),
    ("chaos", "Chaos Orb"),
    ("divine", "Divine Orb"),
    ("exalted_divine", "Ex/Div Orbs"),
];

/// The settings know a few terms that are not in these lists, and without them nothing would be marked there.
fn with_usual(all: &[(&'static str, &'static str)], id: &'static str, text: &'static str) -> Vec<(&'static str, &'static str)> {
    let missing = all.iter().all(|(known, _)| *known != id).then_some((id, text));
    missing.into_iter().chain(all.iter().copied()).collect()
}

/// How the sellers sell it and how long ago it was listed: as it was chosen here, or as the settings say.
fn status_and_age(terms: Terms, settings: &Settings) -> (&'static str, &'static str) {
    (terms.status.unwrap_or(settings.listing_status.id()), terms.listed.unwrap_or(settings.listed_within.id()))
}

/// What stands on the button for the terms.
fn word_of(status: &str) -> &'static str {
    match status {
        "securable" => "Instant",
        "available" => "Instant or Online",
        "any" => "Offline",
        "onlineleague" => "Online in league",
        _ => "Online",
    }
}

/// The button that tells how the sellers sell it, and what can be chosen instead. Returns where it ends.
fn online(ui: &mut Ui, at: Pos2, choice: &mut Choice, state: &State) -> f32 {
    let t = theme();
    let Settings { listing_status, listed_within, .. } = &state.settings;
    let usual = (listing_status.id(), listed_within.id());
    let ((status, listed), currency) = (status_and_age(choice.terms, &state.settings), choice.terms.currency);
    let all_status = with_usual(&STATUS, usual.0, listing_status.label());
    let all_listed = with_usual(&LISTED, usual.1, listed_within.label());
    let is_narrow = matches!(listed, "1hour" | "3hours" | "12hours" | "1day" | "3days" | "1week") || currency.is_some();
    let ink = if is_narrow { t.warn } else { t.faint };
    let galley = ui.painter().layout_no_wrap(word_of(status).into(), regular(14.0), ink);
    let rect = Rect::from_min_size(at, vec2(galley.size().x + 32.0, FLAT));
    let response = ui.interact(rect, ui.scope_id().with("online"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(rect, 4, t.hover);
    }
    icon(ui.painter(), Icon::Clock, pos2(rect.left() + 13.0, rect.center().y), 6.0, ink);
    ui.painter().galley(pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, ink);

    let frame = Frame::popup(ui.style()).fill(t.surface).inner_margin(12);
    let popup = Popup::from_toggle_button_response(&response).close_behavior(PopupCloseBehavior::CloseOnClickOutside).frame(frame);
    popup.show(|ui| {
        ui.spacing_mut().item_spacing = vec2(28.0, 4.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                for &(id, text) in &all_status {
                    if radio(ui, text, status == id) {
                        choice.terms.status = Some(id).filter(|id| *id != usual.0);
                    }
                }
                ui.add_space(8.0);
                for &(id, text) in &all_listed {
                    if radio(ui, text, listed == id) {
                        choice.terms.listed = Some(id).filter(|id| *id != usual.1);
                    }
                }
            });
            ui.vertical(|ui| {
                for (id, text) in CURRENCIES {
                    if radio(ui, text, currency.unwrap_or_default() == id) {
                        choice.terms.currency = Some(id).filter(|id| !id.is_empty());
                    }
                }
            });
        });
    });
    let name = |all: &[(&str, &'static str)], id: &str| all.iter().find(|(known, _)| *known == id).map_or("", |(_, text)| *text);
    let (status, age) = (name(&all_status, status), name(&all_listed, listed).trim_start_matches("Listed: "));
    let currency = name(&CURRENCIES, currency.unwrap_or_default());
    let hint = "Who sells it, when it was listed and for which currency";
    response.on_hover_text(format!("{hint}\n{status}  ·  Listed: {age}  ·  {currency}"));
    rect.right()
}

/// Returns whether it was chosen just now.
fn radio(ui: &mut Ui, text: &str, is_on: bool) -> bool {
    let t = theme();
    let galley = ui.painter().layout_no_wrap(text.into(), regular(14.0), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, 20.0), Sense::click());
    let ink = if is_on || response.hovered() { t.text } else { t.dim };
    let center = pos2(rect.left() + 7.0, rect.center().y);
    ui.painter().circle_stroke(center, 6.0, stroke(1.3, if is_on { t.accent } else { t.faint }));
    if is_on {
        ui.painter().circle_filled(center, 3.2, t.accent);
    }
    let place = pos2(rect.left() + 20.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley_with_override_text_color(place, galley, ink);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !is_on
}

// ---------- the table ----------

/// A column after the price: what it is called, and what it says about a listing.
struct Column {
    name: &'static str,
    text: fn(&Comparable) -> String,
}

fn number_of(c: &Comparable, id: &str) -> String {
    let value = trait_of(id).and_then(|place| c.listing.value(Measure::Trait(place)));
    value.map(item::gear::digits).unwrap_or_default()
}

fn columns(gear: &Gear, choice: &Choice) -> Vec<Column> {
    let chip = |id: &str| gear.checks[choice.check].chips.iter().position(|chip| Some(chip.place) == trait_of(id));
    let mut all = Vec::new();
    if chip("ilvl").is_some() {
        all.push(Column { name: "iLvl", text: |c| number_of(c, "ilvl") });
    }
    if matches!(gear.class.category, "weapon.wand" | "weapon.staff" | "weapon.sceptre") {
        let text = |c: &Comparable| if c.listing.gem_sockets > 0 { c.listing.gem_sockets.to_string() } else { String::new() };
        all.push(Column { name: "Gem Sockets", text });
    }
    if chip("quality").is_some_and(|i| choice.picks().chips[i].is_on) {
        let text = |c: &Comparable| {
            Some(number_of(c, "quality")).filter(|text| !text.is_empty()).map(|text| format!("+{text}%")).unwrap_or_default()
        };
        all.push(Column { name: "Quality", text });
    }
    all
}

/// `40 exalted`, and what that is in Exalted or Divine Orbs if it is neither.
fn price_text(c: &Comparable, rates: Option<&Rates>) -> String {
    let currency = c.listing.currency.as_str();
    let name = match currency {
        "greater-orb-of-transmutation" => "G. transmute",
        "perfect-orb-of-transmutation" => "P. transmute",
        "greater-orb-of-augmentation" => "G. aug",
        "perfect-orb-of-augmentation" => "P. aug",
        "greater-chaos-orb" => "G. chaos",
        "perfect-chaos-orb" => "P. chaos",
        "greater-regal-orb" => "G. regal",
        "perfect-regal-orb" => "P. regal",
        "greater-exalted-orb" => "G. exalted",
        "perfect-exalted-orb" => "P. exalted",
        other => other,
    };
    let same = match currency {
        "exalted" | "divine" => String::new(),
        _ if c.ex > 0.0 => format!(" ({})", format::value(c.ex, rates)),
        _ => String::new(),
    };
    format!("{} {name}{same}", c.listing.amount)
}

fn table(ui: &mut Ui, area: Rect, entry: &Entry, gear: &Gear, choice: &Choice, result: Option<&PriceResult>, state: &State) {
    let t = theme();
    let all = result.map_or(&[][..], |result| &result.estimate.comparables);
    let columns = columns(gear, choice);
    let rates = state.rates.as_ref();
    // Every column is as wide as its widest text.
    let width = |text: &str, is_bold: bool| {
        let font = if is_bold { semibold(14.0) } else { regular(14.0) };
        ui.painter().layout_no_wrap(text.into(), font, t.text).size().x
    };
    let badge = |c: &Comparable| match c.count {
        3.. => width(&format!("× {}", c.count), false) + 12.0,
        _ if c.listing.of_tab => 10.0,
        _ => 0.0,
    };
    let prices = all.iter().map(|c| width(&price_text(c, rates), false) + badge(c)).fold(width("Price", true), f32::max);
    let mut edges = vec![area.left() + 8.0 + prices.max(72.0) + 8.0];
    for column in &columns {
        let widest = all.iter().map(|c| width(&(column.text)(c), false)).fold(width(column.name, true), f32::max);
        edges.push(edges[edges.len() - 1] + widest + 16.0);
    }
    let last = edges[edges.len() - 1] + 8.0;

    let head = area.with_max_y(area.top() + HEAD);
    let title = |x: f32, text: &str| ui.painter().text(pos2(x, head.center().y - 1.0), Align2::LEFT_CENTER, text, semibold(14.0), t.text);
    title(area.left() + 8.0, "Price");
    for (column, edge) in columns.iter().zip(&edges) {
        title(edge + 8.0, column.name);
    }
    title(last + DOT, "Listed");
    ui.painter().hline(head.x_range(), head.bottom() - 0.5, stroke(1.0, t.line));

    let body = area.with_min_y(head.bottom());
    // There is a word for it, because an empty table looks like one that is still waiting.
    let is_empty = result.is_some() && all.is_empty();
    place(ui, body.min, body.size(), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut scroll = ScrollArea::vertical().id_salt(("offers", entry.id)).auto_shrink([false; 2]).min_scrolled_height(0.0);
        if result.is_none() {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, ROW, all.len().max(ROWS), |ui, rows| {
            for i in rows {
                let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                if i % 2 == 0 {
                    ui.painter().rect_filled(row, 0, t.surface);
                }
                let Some(c) = all.get(i) else { continue };
                offer(ui, row, c, &columns, &edges, last, rates);
                response.on_hover_ui(|ui| tooltip(ui, c, rates));
            }
        });
        if is_empty {
            let (status, listed) = status_and_age(choice.terms, &state.settings);
            let is_everybody = status == "any" && listed == "any" && choice.terms.currency.is_none();
            let word = word_of(status);
            // Without anything chosen there is nothing to choose less of. And the terms may leave out everybody who has one.
            let (text, way) = match (choice.count(), is_everybody) {
                (0, true) => ("Nobody sells one like it right now", None),
                (0, false) => ("Nobody sells one like it on these terms", Some(format!("Click \u{201c}{word}\u{201d} to change them"))),
                (_, true) => (TOO_MUCH, None),
                (_, false) => (TOO_MUCH, Some(format!("Or click \u{201c}{word}\u{201d} and change the terms"))),
            };
            for (line, text) in [Some(text.to_string()), way].into_iter().flatten().enumerate() {
                let at = body.center_top() + vec2(0.0, (1.5 + line as f32) * ROW);
                ui.painter().text(at, Align2::CENTER_CENTER, text, regular(13.0), t.dim);
            }
        }
    });
}

fn offer(ui: &Ui, row: Rect, c: &Comparable, columns: &[Column], edges: &[f32], last: f32, rates: Option<&Rates>) {
    let (t, p, y) = (theme(), ui.painter(), row.center().y);
    let price = p.text(pos2(row.left() + 8.0, y), Align2::LEFT_CENTER, price_text(c, rates), regular(14.0), t.text);
    if c.count > 2 {
        sign(ui, price.right() + 6.0, y, &format!("× {}", c.count), t.dim, t.background);
    } else if c.listing.of_tab {
        p.text(pos2(price.right() + 2.0, y), Align2::LEFT_CENTER, "?", regular(14.0), t.faint);
    }
    for (column, edge) in columns.iter().zip(&edges[1..]) {
        let ink = if column.name == "Quality" { t.accent } else { t.text };
        p.text(pos2(edge - 8.0, y), Align2::RIGHT_CENTER, (column.text)(c), regular(14.0), ink);
    }
    // Whoever sells it right away need not be there.
    let dot = match c.listing.presence {
        _ if c.listing.instant => None,
        Presence::Online => Some(t.good),
        Presence::Away => Some(t.warn),
        Presence::Offline => Some(t.bad),
    };
    if let Some(color) = dot {
        p.circle_filled(pos2(last + 4.0, y), 3.0, color);
    }
    let age = c.listing.indexed.map(|at| format::listed_ago(unix_now() - at)).unwrap_or_default();
    let mut x = p.text(pos2(last + DOT, y), Align2::LEFT_CENTER, age, regular(12.5), t.text).right() + 6.0;
    if c.is_own {
        x = sign(ui, x, y, "You", t.dim, t.background) + 4.0;
    }
    if c.listing.in_demand {
        sign(ui, x, y, "in demand", t.warn, t.on_accent);
    }
}

/// A word in a box. Returns where it ends.
fn sign(ui: &Ui, x: f32, y: f32, text: &str, fill: Color32, ink: Color32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.into(), regular(12.5), ink);
    let place = Rect::from_min_size(pos2(x, y - 8.0), vec2(galley.size().x + 8.0, 16.0));
    ui.painter().rect_filled(place, 4, fill);
    ui.painter().galley(place.center() - galley.size() / 2.0, galley, ink);
    place.right()
}

/// The item of a listing as the game would show it, and who sells it.
fn tooltip(ui: &mut Ui, c: &Comparable, rates: Option<&Rates>) {
    let t = theme();
    let l = &c.listing;
    ui.set_max_width(400.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if let Some(look) = &l.look {
            item_look(ui, look);
            ui.separator();
        }
        let how = match l.presence {
            _ if l.instant => "instant buyout",
            Presence::Online => "in person, online",
            Presence::Away => "in person, away",
            Presence::Offline => "in person, offline",
        };
        note(ui, format!("{}  ·  {}  ·  {how}", price_text(c, rates), l.seller), t.dim);
        if c.count > 2 {
            note(ui, format!("The seller has at least {} like it, and asks this for one of them", c.count), t.faint);
        }
        if l.of_tab {
            note(ui, "The price is that of the whole tab", t.faint);
        }
        if l.in_demand {
            note(ui, "The trade site marks it as in demand: many players want it", t.faint);
        }
    });
}

fn item_look(ui: &mut Ui, look: &Look) {
    let t = theme();
    let rarity = match look.rarity.as_str() {
        "Magic" => Rarity::Magic,
        "Rare" => Rarity::Rare,
        "Unique" => Rarity::Unique,
        _ => Rarity::Normal,
    };
    for name in &look.names {
        ui.label(RichText::new(name).font(semibold(15.0)).color(rarity_color(rarity)));
    }
    for section in &look.sections {
        ui.separator();
        for told in section {
            let ink = match told.ink {
                Ink::Plain => t.text,
                Ink::Better | Ink::Added => t.accent,
                Ink::Fractured => t.warn,
                Ink::Desecrated => t.good,
                Ink::Bad => t.bad,
            };
            let mut job = super::rows::emphasized(&told.text, 13.0, ink, ink);
            if !told.tier.is_empty() {
                let format = eframe::egui::text::TextFormat::simple(regular(11.5), t.faint);
                job.append(&told.tier, 8.0, format);
            }
            job.halign = Align::Center;
            ui.label(job);
        }
    }
}
