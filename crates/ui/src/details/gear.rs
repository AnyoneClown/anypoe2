//! The popup of something to wear or to hold. It takes the whole panel, so that everything the item has is seen at once: the
//! player chooses what a similar one must have, and then sees what such ones cost. It is built like the price check of
//! Exiled Exchange 2, in our colours.

use super::offers::{offers, search_row};
use super::rows::{rows, Done};
use super::Details;
use crate::theme::{rarity_color, regular, theme};
use crate::widgets::{elided, flat, gear_tile, icon, pieces, small_switch, stroke, Icon, NumberField, FLAT};
use crate::{footer, Action, SIDE};
use app::{Entry, State};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Frame, Margin, Mesh, Rect, ScrollArea, Sense, Shape, StrokeKind, Ui,
    UiBuilder, Vec2,
};
use item::gear::{digits, traits, Check, Chip, Gear, Preset, Row};
use item::{Item, Limits, Rarity};
use net::encode;
use pricing::{slack_of, Choice, Picked, QuerySpec, Terms};
use settings::Settings;

/// Space on both sides of the page, and on top of it.
const EDGE: i8 = 16;
const TOP: i8 = 12;
/// Between the chips, and between them and the line with the name.
const GAP: f32 = 8.0;
/// How wide the picture is. It is as high as what is beside it.
const PICTURE: f32 = 46.0;
/// The line with the button that folds the rows up, and the space below it.
const FOLD: f32 = 28.0;
/// The buttons to other sites at the bottom.
const LINKS: f32 = 30.0;
/// However many modifiers there are, the head of the table and a few listings are in sight.
const TABLE: f32 = 150.0;
/// The scroll bar of the rows, which has its place in the space beside the page.
const BAR: f32 = 9.0;

/// What the player has chosen on an item, and may not have searched for yet.
pub(super) struct Draft {
    /// The conditions of the last search.
    searched: Option<Limits>,
    choice: Choice,
    /// How much less than its own values was good enough when it was begun, in percent.
    percent: i32,
}

/// The rows of the check that is open, and what is chosen in them.
pub(super) struct Parts<'a> {
    pub(super) rows: &'a [Row],
    pub(super) picked: &'a mut [Picked],
    /// How much less than its own values the settings allow.
    pub(super) percent: i32,
}

/// How the page is looked at. It says nothing about what is searched for.
#[derive(Default)]
pub(super) struct View {
    /// The item it is about. The next one begins anew.
    item: Option<u64>,
    is_folded: bool,
    /// There was a table below the rows already, and its place stays free.
    has_table: bool,
    /// The rows that hardly ever matter are shown instead of the others.
    with_hidden: bool,
    /// Whoever points at a row sees its modifiers. This one stays for the next item.
    with_parts: bool,
    /// The type of the last item, and what its sellers had to be paid in.
    last: Option<(String, Terms)>,
}

impl Draft {
    /// What was not touched follows the settings.
    fn renewed(mut self, gear: &Gear, percent: i32) -> Self {
        if self.percent != percent {
            for (check, picks) in gear.checks.iter().zip(&mut self.choice.picks) {
                for (row, picked) in check.rows.iter().zip(&mut picks.rows) {
                    let usual = |percent: i32| Picked { is_on: picked.is_on, ..Picked::usual(row, picked.way, percent) };
                    if *picked == usual(self.percent) {
                        *picked = usual(percent);
                    }
                }
            }
            self.percent = percent;
        }
        self
    }
}

impl Details {
    /// Returns the place of the line with the messages.
    pub(crate) fn popup(&mut self, ui: &mut Ui, entry: &Entry, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let Some(gear) = entry.item.gear() else { return Rect::NOTHING };
        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 7));
        let bottom = egui::Panel::bottom("popup messages").frame(chrome).show_separator_line(false);
        let line = bottom.show(ui, |ui| footer::messages(ui, state, "Esc or × closes this", actions)).inner;
        let page = Frame::new().fill(t.background).inner_margin(Margin { left: EDGE, right: EDGE, top: TOP, bottom: 6 });
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            // Every item keeps its own scroll position, and what is clicked on one says nothing about the next.
            ui.push_id(entry.id, |ui| self.show_gear(ui, entry, gear, state, actions));
        });
        line
    }

    /// What is chosen on this item now: by the player, by the last search, or from the beginning.
    fn draft(&mut self, entry: &Entry, gear: &Gear, state: &State) -> Draft {
        let percent = slack_of(&state.settings);
        if let Some(draft) = self.choices.remove(&entry.id).filter(|draft| draft.searched == entry.custom) {
            return draft.renewed(gear, percent);
        }
        let mut choice = match &entry.custom {
            Some(limits) => Choice::of(gear, limits, &state.settings),
            None => Choice::usual(gear, &state.settings),
        };
        // Whoever looks at one after another of the same type wants to see all of them in the same currency.
        if let Some((_, terms)) = self.view.last.as_ref().filter(|(last, _)| entry.custom.is_none() && last == name_of(gear)) {
            choice.terms.currency = terms.currency;
        }
        Draft { searched: entry.custom.clone(), choice, percent }
    }

    fn show_gear(&mut self, ui: &mut Ui, entry: &Entry, gear: &Gear, state: &State, actions: &mut Vec<Action>) {
        let mut draft = self.draft(entry, gear, state);
        let view = &mut self.view;
        if view.item != Some(entry.id) {
            *view = View { item: Some(entry.id), with_parts: view.with_parts, last: view.last.take(), ..View::default() };
        }
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let page = ui.max_rect();
        self.typing = false;

        let count = draft.choice.count();
        let done = head(ui, &entry.item, gear, &mut draft.choice, count, view, &state.settings);
        self.typing |= done.has_focus;
        let mut is_entered = done.is_entered;
        let has_rows = has_rows(gear);
        let is_folded = view.is_folded || !has_rows;
        if !is_folded {
            ui.add_space(4.0);
            if gear.checks.len() > 1 {
                tabs(ui, gear, &mut draft.choice);
            }
            // All of them are there at once, unless the window is very low.
            let is_answered = entry.custom.is_some() && Some(draft.choice.limits(gear)) == entry.custom;
            view.has_table |= is_answered;
            let below = FOLD + GAP + LINKS + if view.has_table { TABLE } else { FLAT + 16.0 };
            let most = (page.bottom() - ui.cursor().top() - below).max(64.0);
            let check = &gear.checks[draft.choice.check];
            let picks = &mut draft.choice.picks[draft.choice.check];
            let mut parts = Parts { rows: &check.rows, picked: &mut picks.rows, percent: draft.percent };
            // A check without hidden rows has no switch for them.
            let with_hidden = view.with_hidden && check.rows.iter().any(|row| row.hidden.is_some());
            // The bar of a low window stands beside the fields and not on them.
            let place = Rect::from_min_max(ui.cursor().min, pos2(page.right() + BAR, page.bottom()));
            let mut inside = ui.new_child(UiBuilder::new().max_rect(place));
            let list = ScrollArea::vertical().id_salt(("modifiers", draft.choice.check, with_hidden)).max_height(most);
            let list = list.auto_shrink([false, true]).show(&mut inside, |ui| {
                ui.set_max_width(page.width());
                rows(ui, gear, &mut parts, with_hidden, view.with_parts)
            });
            let height = list.inner_rect.height().min(list.content_size.y);
            ui.advance_cursor_after_rect(Rect::from_min_size(place.min, vec2(page.width(), height)));
            let done = list.inner;
            self.typing |= done.has_focus;
            is_entered |= done.is_entered;
            fold(ui, check, view);
            ui.add_space(GAP);
        } else {
            ui.add_space(4.0);
        }

        let limits = draft.choice.limits(gear);
        // Whatever is changed hides the answer: it is no answer to that any more.
        let is_searched = entry.custom.as_ref() == Some(&limits);
        let rest = Rect::from_min_max(ui.cursor().min, page.max);
        // In a very low window what matters more takes their place.
        let has_links = rest.height() >= LINKS + if is_searched { TABLE - 38.0 } else { FLAT };
        let rest = if has_links { rest.with_max_y(page.bottom() - LINKS) } else { rest };
        let terms = draft.choice.terms;
        if is_searched {
            offers(ui, rest, entry, gear, &mut draft.choice, state, actions);
        } else if search_row(ui, rest, &entry.item, &limits, state, actions) || is_entered {
            // Even while an older search is on its way: nobody waits for its answer any more.
            draft.searched = Some(limits.clone());
            actions.push(Action::Search(entry.id, Some(limits.clone())));
        }
        // Who sells it and for what is no choice between modifiers, so it is searched for at once.
        if draft.choice.terms != terms {
            view_terms(view, gear, draft.choice.terms);
            draft.searched = Some(draft.choice.limits(gear));
            actions.push(Action::Search(entry.id, draft.searched.clone()));
        }
        if has_links {
            links(ui, page, &entry.item, gear, actions);
        }

        self.choices.retain(|id, _| state.remembers(*id));
        self.choices.insert(entry.id, draft);
    }
}

/// What similar ones are told by: the own name of a unique item, and the type of anything else.
fn name_of(gear: &Gear) -> &str {
    gear.unique_name().unwrap_or(&gear.base)
}

/// There is something to fold up, on this tab or on the other one.
fn has_rows(gear: &Gear) -> bool {
    gear.checks.iter().any(|check| !check.rows.is_empty()) || !gear.unknown.is_empty()
}

fn view_terms(view: &mut View, gear: &Gear, terms: Terms) {
    view.last = Some((name_of(gear).to_string(), terms));
}

// ---------- the head ----------

/// The line with what is searched for, and the chips below it. The picture stands beside both. Returns what somebody does in
/// the fields of the chips.
fn head(ui: &mut Ui, item: &Item, gear: &Gear, choice: &mut Choice, count: usize, view: &mut View, settings: &Settings) -> Done {
    let page = ui.max_rect();
    let top = ui.cursor().top();
    let left = page.left() + PICTURE + GAP;
    let bar = Rect::from_min_max(pos2(left, top), pos2(page.right(), top + FLAT));
    name_bar(ui, bar, item, gear, choice, settings);
    let start = pos2(left, bar.bottom() + GAP);
    let (mut bottom, done) = chips(ui, start, page.right(), gear, choice, count, view);
    if let Some(notice) = notice(gear, choice) {
        let text = ui.painter().layout(notice.into(), regular(13.0), theme().warn, page.right() - left);
        let height = text.size().y;
        ui.painter().galley(pos2(left, bottom + GAP), text, theme().warn);
        bottom += GAP + height;
    }
    let picture = Rect::from_min_max(pos2(page.left(), top), pos2(page.left() + PICTURE, bottom));
    gear_tile(ui.painter(), picture, gear);
    ui.interact(picture, ui.scope_id().with("picture"), Sense::hover()).on_hover_text(whole_name(item, gear));
    ui.allocate_rect(Rect::from_min_max(page.min, pos2(page.right(), bottom + 12.0)), Sense::hover());
    done
}

fn whole_name(item: &Item, gear: &Gear) -> String {
    if item.name == gear.base {
        gear.base.clone()
    } else {
        format!("{}\n{}", item.name, gear.base)
    }
}

/// Without its name a unique item is compared with others that may have nothing in common with it.
fn notice(gear: &Gear, choice: &Choice) -> Option<&'static str> {
    let is_unnamed = gear.unique.is_some() && gear.unique_name().is_none();
    let chips = gear.checks[choice.check].chips.iter().zip(&choice.picks().chips);
    let is_unidentified = chips.into_iter().any(|(chip, picked)| chip.name == "Unidentified" && picked.is_on);
    is_unnamed.then_some(match (is_unidentified, gear.kind.is_some()) {
        (true, true) => "Compared with other unidentified unique ones of its type",
        (true, false) => "Compared with other unidentified unique ones",
        (false, true) => "Compared with other unique ones of its type",
        (false, false) => "Compared with other unique ones",
    })
}

/// What the label about the corruption does. Of most items corrupted ones are searched for together with the others, so its
/// words alone would promise too much.
fn corruption_hint(item: &Item, gear: &Gear, choice: &Choice, settings: &Settings) -> &'static str {
    let asked = |choice: &Choice| QuerySpec::with_limits(item, choice.limits(gear), settings).corrupted;
    let other = Choice { other_corruption: !choice.other_corruption, ..choice.clone() };
    match (asked(choice), asked(&other)) {
        (Some(false), None) => "Click to find corrupted ones too",
        (None, Some(_)) => "Finds others too. Click to leave out the corrupted ones",
        (Some(false), Some(_)) => "Click to find only corrupted ones",
        (Some(true), _) => "Click to find only ones that are not corrupted",
        (None, None) => "Finds corrupted ones and others, because yours is sanctified",
    }
}

/// `Category: Boots`, or the type alone when only the same will do, or the name of a unique item with its type. And whether it
/// may be corrupted.
fn name_bar(ui: &mut Ui, bar: Rect, item: &Item, gear: &Gear, choice: &mut Choice, settings: &Settings) {
    let t = theme();
    ui.painter().rect_filled(bar, 4, t.inset);
    let facts = &gear.facts;
    let mut right = bar.right();
    if !facts.unmodifiable {
        let is_corrupted = facts.corrupted != choice.other_corruption;
        let text = match () {
            _ if !is_corrupted => "Not Corrupted",
            _ if facts.twice_corrupted && !choice.other_corruption => "Twice Corrupted",
            _ => "Corrupted",
        };
        let galley = ui.painter().layout_no_wrap(text.into(), regular(14.0), Color32::PLACEHOLDER);
        let place = Rect::from_min_max(pos2(right - galley.size().x - 16.0, bar.top()), bar.max);
        let response = ui.interact(place, ui.scope_id().with("corrupted"), Sense::CLICK).on_hover_cursor(CursorIcon::PointingHand);
        let ink = match (is_corrupted, response.hovered()) {
            (true, _) => t.bad,
            (false, true) => t.text,
            (false, false) => t.faint,
        };
        ui.painter().galley_with_override_text_color(place.center() - galley.size() / 2.0, galley, ink);
        if response.clicked() {
            choice.other_corruption = !choice.other_corruption;
        }
        response.on_hover_ui(|ui| {
            ui.label(corruption_hint(item, gear, choice, settings));
        });
        right = place.left();
    }
    // A type that is too new for this version cannot be asked for.
    let is_exact = choice.picks().is_exact;
    let category = format!("Category: {}", class_name(gear.class.category));
    let is_unique = item.rarity == Rarity::Unique;
    let text = match () {
        _ if gear.unique_name().is_some() => item.name.as_str(),
        _ if gear.kind.is_some() && (is_exact || is_unique) => gear.base.as_str(),
        _ => category.as_str(),
    };
    let ink = if is_unique { rarity_color(Rarity::Unique) } else { t.text };
    let room = right - bar.left() - 18.0;
    let galley = if gear.unique_name().is_some() && gear.kind.is_some() {
        // Only this type is searched for, and most unique items have more than one.
        pieces(ui.painter(), regular(14.0), &[(text, ink), ("  ·  ", t.dim), (&gear.base, t.dim)], room)
    } else {
        elided(ui.painter(), text, regular(14.0), ink, room)
    };
    let is_cut = galley.elided;
    let place = Rect::from_min_size(bar.min, vec2(galley.size().x + 18.0, bar.height()));
    let is_choice = gear.kind.is_some() && !gear.has_only_type() && !is_unique;
    let sense = if is_choice { Sense::CLICK } else { Sense::hover() };
    let response = ui.interact(place, ui.scope_id().with("type"), sense);
    if is_exact {
        ui.painter().rect_stroke(place, 4, stroke(1.0, t.accent), StrokeKind::Inside);
    } else if response.hovered() && is_choice {
        ui.painter().rect_stroke(place, 4, stroke(1.0, t.line), StrokeKind::Inside);
    }
    ui.painter().galley(pos2(place.left() + 9.0, place.center().y - galley.size().y / 2.0), galley, ink);
    if is_choice {
        let hint = if is_exact { "Click to search for everything of its class" } else { "Click to search for this type only" };
        if response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(hint).clicked() {
            choice.picks_mut().is_exact = !is_exact;
        }
    } else if is_cut {
        response.on_hover_text(whole_name(item, gear));
    }
}

/// What trade calls the class.
fn class_name(category: &str) -> &str {
    match category {
        "accessory.amulet" => "Amulet",
        "accessory.belt" => "Belt",
        "accessory.ring" => "Ring",
        "armour.chest" => "Body Armour",
        "armour.boots" => "Boots",
        "armour.buckler" => "Buckler",
        "armour.crestshield" => "Crest Shield",
        "armour.focus" => "Focus",
        "armour.gloves" => "Gloves",
        "armour.helmet" => "Helmet",
        "armour.quiver" => "Quiver",
        "armour.targe" => "Targe",
        "armour.towershield" => "Tower Shield",
        "flask.charm" => "Charm",
        "flask.life" => "Life Flask",
        "flask.mana" => "Mana Flask",
        "jewel" => "Jewel",
        "sanctum.relic" => "Relic",
        "weapon.bow" => "Bow",
        "weapon.claw" => "Claw",
        "weapon.crossbow" => "Crossbow",
        "weapon.dagger" => "Dagger",
        "weapon.flail" => "Flail",
        "weapon.oneaxe" => "One-Handed Axe",
        "weapon.onemace" => "One-Handed Mace",
        "weapon.onesword" => "One-Handed Sword",
        "weapon.rod" => "Fishing Rod",
        "weapon.sceptre" => "Sceptre",
        "weapon.spear" => "Spear",
        "weapon.staff" => "Staff",
        "weapon.talisman" => "Talisman",
        "weapon.trap" => "Trap",
        "weapon.wand" => "Wand",
        "weapon.warstaff" => "Quarterstaff",
        "weapon.twoaxe" => "Two-Handed Axe",
        "weapon.twomace" => "Two-Handed Mace",
        "weapon.twosword" => "Two-Handed Sword",
        other => other,
    }
}

/// Puts the chips beside each other, in as many lines as they need. Returns where the last line ends, and what somebody does in
/// their fields.
fn chips(ui: &mut Ui, start: egui::Pos2, right: f32, gear: &Gear, choice: &mut Choice, count: usize, view: &mut View) -> (f32, Done) {
    let mut at = start;
    let mut done = Done::default();
    let mut place = |width: f32| {
        if at.x > start.x && at.x + width > right {
            at = pos2(start.x, at.y + FLAT + GAP);
        }
        let place = Rect::from_min_size(at, vec2(width, FLAT));
        at.x += width + GAP;
        place
    };
    let check = &gear.checks[choice.check];
    for (i, chip) in check.chips.iter().enumerate() {
        let picked = &mut choice.picks_mut().chips[i];
        let name = chip_name(chip, picked);
        let words = ui.painter().layout_no_wrap(name.into(), regular(14.0), theme().text);
        // Room for the number, and always for the one of the item: typing moves nothing.
        let own = chip.value.map(|value| digits(value).len().max(2));
        let field = own.map_or(0.0, |letters| (1.2 + letters as f32) * 8.4);
        let rect = place(words.size().x + 14.0 + field + if own.is_some() { 3.0 } else { 0.0 });
        let here = one_chip(ui, rect, (i, chip), picked, words, field);
        done.has_focus |= here.has_focus;
        done.is_entered |= here.is_entered;
    }
    let total = check.rows.len();
    if has_rows(gear) {
        let text = if count > 0 { format!("{count} of {total}, stats") } else { "Stats ignored".to_string() };
        let words = ui.painter().layout_no_wrap(text, regular(14.0), theme().text);
        let chevron = if view.is_folded { 18.0 } else { 0.0 };
        // As wide as it can get, so that a click on a row does not move it to another line.
        let widest = ui.painter().layout_no_wrap(format!("{total} of {total}, stats"), regular(14.0), theme().text).size().x;
        let rect = place(widest.max(words.size().x).max(86.0) + 14.0 + chevron);
        let t = theme();
        let response = ui.interact(rect, ui.scope_id().with("stats"), Sense::CLICK).on_hover_cursor(CursorIcon::PointingHand);
        let border = if count > 0 { t.accent } else { t.line };
        ui.painter().rect(rect, 4, t.inset, stroke(1.0, border), StrokeKind::Inside);
        let middle = rect.center() - vec2(chevron / 2.0, 0.0);
        ui.painter().galley(middle - words.size() / 2.0, words, t.text);
        if view.is_folded {
            icon(ui.painter(), Icon::Unfold, pos2(rect.right() - 13.0, rect.center().y), 4.5, t.dim);
        }
        if response.clicked() {
            view.is_folded = !view.is_folded;
        }
    }
    (at.y + FLAT, done)
}

/// One that counts when it is off says the opposite then.
fn chip_name(chip: &Chip, picked: &Picked) -> &'static str {
    match chip.name {
        "Mirrored" if !picked.is_on => "Not Mirrored",
        "Sanctified" if !picked.is_on => "Not Sanctified",
        name => name,
    }
}

fn one_chip(
    ui: &mut Ui,
    rect: Rect,
    (id, chip): (usize, &Chip),
    picked: &mut Picked,
    words: std::sync::Arc<egui::Galley>,
    field: f32,
) -> Done {
    let t = theme();
    let button = rect.with_max_x(rect.right() - field);
    let response = ui.interact(button, ui.scope_id().with(("chip", id)), Sense::CLICK).on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        picked.is_on = !picked.is_on;
    }
    let is_marked = picked.is_on || chip.counts_off;
    ui.painter().rect(rect, 4, t.inset, stroke(1.0, if is_marked { t.accent } else { t.line }), StrokeKind::Inside);
    ui.painter().galley(pos2(rect.left() + 7.0, rect.center().y - words.size().y / 2.0), words, t.text);
    if chip.value.is_none() {
        return Done::default();
    }
    // Of the level somebody needs less is better, and of everything else more.
    let is_most = traits()[chip.place].lower_is_better;
    let value = if is_most { &mut picked.most } else { &mut picked.least };
    let place = Rect::from_min_max(pos2(rect.right() - field - 3.0, rect.top()), pos2(rect.right() - 3.0, rect.bottom()));
    let number = NumberField {
        id: ui.scope_id().with(("number", id)),
        rect: place,
        value,
        usual: chip.value,
        step: 100,
        hint: "",
        corners: CornerRadius::same(3),
        fill: None,
    };
    let typed = number.show(ui);
    if typed.is_touched {
        picked.is_on = true;
    }
    // An empty one asks for nothing.
    if !typed.has_focus && value_of(picked, is_most).is_none() {
        picked.is_on = false;
        *(if is_most { &mut picked.most } else { &mut picked.least }) = chip.value;
    }
    Done { has_focus: typed.has_focus, is_entered: typed.is_entered }
}

fn value_of(picked: &Picked, is_most: bool) -> Option<i32> {
    if is_most {
        picked.most
    } else {
        picked.least
    }
}

// ---------- the rows ----------

/// `Pseudo` and `Base item`.
fn tabs(ui: &mut Ui, gear: &Gear, choice: &mut Choice) {
    let t = theme();
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), FLAT), Sense::hover());
    let bottom = line.bottom() - 0.5;
    let mut x = line.left() + 20.0;
    ui.painter().hline(line.left()..=x, bottom, stroke(1.0, t.line));
    for (i, check) in gear.checks.iter().enumerate() {
        let text = if check.preset == Preset::Base { "Base item" } else { "Pseudo" };
        let galley = ui.painter().layout_no_wrap(text.into(), regular(14.0), Color32::PLACEHOLDER);
        let place = Rect::from_min_max(pos2(x, line.top()), pos2(x + galley.size().x + 18.0, line.bottom()));
        let response = ui.interact(place, ui.scope_id().with(("tab", i)), Sense::CLICK).on_hover_cursor(CursorIcon::PointingHand);
        let is_open = choice.check == i;
        let first = i == 0;
        let last = i + 1 == gear.checks.len();
        let corners = CornerRadius { nw: if first { 4 } else { 0 }, ne: if last { 4 } else { 0 }, sw: 0, se: 0 };
        ui.painter().rect_filled(place, corners, if !is_open && response.hovered() { t.hover } else { t.background });
        if is_open {
            // Dark on top, and at the bottom a part of the page.
            let mut mesh = Mesh::default();
            let inside = place.shrink(1.0);
            for (corner, color) in [
                (inside.left_top(), t.inset),
                (inside.right_top(), t.inset),
                (inside.right_bottom(), t.background),
                (inside.left_bottom(), t.background),
            ] {
                mesh.colored_vertex(corner, color);
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(Shape::mesh(mesh));
        }
        ui.painter().rect_stroke(place, corners, stroke(1.0, t.line), StrokeKind::Inside);
        if is_open {
            ui.painter().hline(place.shrink(1.0).x_range(), bottom, stroke(1.5, t.background));
        }
        ui.painter().galley(place.center() - galley.size() / 2.0, galley, if is_open || response.hovered() { t.text } else { t.dim });
        if response.clicked() {
            choice.check = i;
        }
        x = place.right() - 1.0;
    }
    ui.painter().hline(x..=line.right(), bottom, stroke(1.0, t.line));
}

/// The button that folds the rows up, and the switches for what is shown in them.
fn fold(ui: &mut Ui, check: &Check, view: &mut View) {
    let t = theme();
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), FOLD), Sense::hover());
    let place = Rect::from_min_size(line.min, vec2(130.0, FOLD - 4.0));
    let response = ui.interact(place, ui.scope_id().with("fold"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let corners = CornerRadius { nw: 0, ne: 0, sw: 4, se: 4 };
    ui.painter().rect_filled(place, corners, if response.hovered() { t.line } else { t.hover });
    let ink = if response.hovered() { t.text } else { t.dim };
    let word = ui.painter().text(place.center() - vec2(8.0, 0.0), Align2::CENTER_CENTER, "Collapse", regular(14.0), ink);
    icon(ui.painter(), Icon::Fold, pos2(word.right() + 14.0, place.center().y), 4.5, ink);
    if response.clicked() {
        view.is_folded = true;
    }
    let middle = place.center().y + 2.0;
    if check.rows.iter().any(|row| row.hidden.is_some()) {
        let hint = "Shows what hardly ever matters, instead of the others";
        small_switch(ui, pos2(place.right() + 16.0, middle), false, "Hidden", &mut view.with_hidden, hint);
    }
    let hint = "Whoever points at a row sees the modifiers it comes from";
    small_switch(ui, pos2(line.right(), middle), true, "Mods", &mut view.with_parts, hint);
}

// ---------- other sites ----------

/// What other sites know about the item. They stand at the bottom, however much there is above them.
fn links(ui: &mut Ui, page: Rect, item: &Item, gear: &Gear, actions: &mut Vec<Action>) {
    // Without its English name nobody can find it there.
    let Some(name) = gear.unique_name().or(gear.kind) else { return };
    let text = encode(&item.identity);
    let wiki = format!("https://www.poe2wiki.net/wiki/{}", encode(&name.replace(' ', "_")));
    let database = format!("https://poe2db.tw/us/{}", encode(&name.replace(' ', "_").replace('\'', "")));
    let filter = format!("https://filterblade.xyz/?game=Poe2&importItem={text}");
    let craft = format!("https://craftofexile.com/?game=poe2&eimport={text}");
    let has_own_page = gear.unique_name().is_some();
    let hint = |of_item: &'static str, of_type: &'static str| if has_own_page { of_item } else { of_type };
    let all = [
        ("wiki", wiki, hint("Opens the item on poe2wiki.net", "Opens its type on poe2wiki.net"), true),
        ("poedb", database, hint("Opens the item on poe2db.tw", "Opens its type on poe2db.tw"), true),
        ("filter", filter, "Opens the item on filterblade.xyz", true),
        ("CoE", craft, "Opens the item on craftofexile.com", gear.facts.is_open() && item.rarity != Rarity::Unique),
    ];
    let shown: Vec<_> = all.into_iter().filter(|(.., is_there)| *is_there).collect();
    let width = (page.width() - 4.0 * (shown.len() - 1) as f32) / shown.len() as f32;
    for (i, (word, url, hint, _)) in shown.into_iter().enumerate() {
        let left = page.left() + i as f32 * (width + 4.0);
        let place = Rect::from_min_size(pos2(left, page.bottom() - FLAT), vec2(width, FLAT));
        if flat(ui, place, word, None, true).on_hover_text(hint).clicked() {
            actions.push(Action::Open(url));
        }
    }
}
