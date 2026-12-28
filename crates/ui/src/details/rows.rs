//! The rows of a rare item: what a similar one must have. They look and work like those of Exiled Exchange 2: a click on the
//! words chooses one, and the two fields hold the least and the most of it.

use super::gear::Parts;
use crate::theme::{regular, semibold, theme};
use crate::widgets::{icon, stroke, Icon, NumberField, FLAT};
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, LayerId, Order, Rect, Sense, StrokeKind, Ui, Vec2,
};
use item::gear::{digits, Affix, Badge, Extent, Gear, Modifier, Row, Source, Tag};
use pricing::Picked;
use std::sync::Arc;

/// Where the words begin: the box is before them.
const TEXT: f32 = 20.0;
const FIELD: Vec2 = vec2(48.0, FLAT);
/// Both fields, and what is between them.
pub(super) const FIELDS: f32 = FIELD.x * 2.0 + 1.0;
/// The first line of a row with the space above it, and the second one.
const FIRST: f32 = 31.0;
const SECOND: f32 = 12.0;
/// The buttons with the ways to search for it.
const WAYS: f32 = 20.0;
/// Below the last line, with the line that ends the row.
const BELOW: f32 = 9.0;

/// What the player has done in a row.
#[derive(Default)]
pub(super) struct Done {
    /// They type, so the panel needs the keyboard.
    pub(super) has_focus: bool,
    /// They have pressed Enter, which searches.
    pub(super) is_entered: bool,
}

/// How high a row is. That depends only on what it is about, so nothing moves when it is clicked.
pub(super) fn height(row: &Row) -> f32 {
    let is_empty = row.tag == Tag::Empty;
    let second = if word(row.tag).is_some() || !row.badges.is_empty() || is_empty { SECOND } else { 0.0 };
    let ways = match row.ways.len() {
        0 | 1 => 0.0,
        // They stand in the place of the second line.
        _ if is_empty => WAYS - SECOND,
        _ => WAYS + 4.0,
    };
    FIRST + second + ways + BELOW
}

/// What a tag says.
fn word(tag: Tag) -> Option<&'static str> {
    Some(match tag {
        Tag::Property | Tag::Empty => return None,
        Tag::Pseudo => "pseudo",
        Tag::Explicit => "explicit",
        Tag::Fractured => "fractured",
        Tag::Desecrated => "desecrated",
        Tag::Crafted => "crafted",
        Tag::Incursion => "incursion",
        Tag::Mutated => "mutated",
        Tag::Relic => "sanctum",
        Tag::Implicit => "implicit",
        Tag::Skill => "skill",
        Tag::Rune => "augment",
        Tag::Enchant => "enchant",
        Tag::Corrupted => "corrupted",
        Tag::Variant => "variant",
        Tag::Not => "not",
    })
}

/// What fills a tag, and the ink on it. The usual ones are only written.
fn colors(tag: Tag) -> (Color32, Color32) {
    let t = theme();
    match tag {
        Tag::Explicit | Tag::Implicit | Tag::Skill | Tag::Incursion => (Color32::TRANSPARENT, t.faint),
        Tag::Pseudo => (t.line, t.text),
        Tag::Fractured | Tag::Variant => (t.warn, t.on_accent),
        Tag::Rune | Tag::Crafted => (t.selected, t.accent),
        Tag::Desecrated => (t.good.gamma_multiply(0.22), t.good),
        Tag::Corrupted | Tag::Mutated => (t.bad.gamma_multiply(0.25), t.bad),
        Tag::Not => (t.inset, t.warn),
        _ => (t.selected, t.text),
    }
}

/// The words of the game with the numbers in bold, so that they are found at a glance.
pub(super) fn emphasized(text: &str, size: f32, ink: Color32, bold: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut add = |part: &str, font: FontId, ink: Color32| {
        if !part.is_empty() {
            job.append(part, 0.0, TextFormat::simple(font, ink));
        }
    };
    let mut rest = text;
    while let Some(digit) = rest.find(|c: char| c.is_ascii_digit()) {
        let start = rest[..digit].strip_suffix(['+', '-']).map_or(digit, str::len);
        // `1,043.5%`, but not the point at the end of a sentence.
        let is_inside = |(at, c): (usize, char)| {
            c.is_ascii_digit() || matches!(c, '.' | ',') && rest[at + 1..].starts_with(|next: char| next.is_ascii_digit())
        };
        let length = rest[digit..].char_indices().take_while(|(at, c)| is_inside((digit + at, *c))).count();
        let end = digit + length + usize::from(rest[digit + length..].starts_with('%'));
        add(&rest[..start], regular(size), ink);
        add(&rest[start..end], semibold(size), bold);
        rest = &rest[end..];
    }
    add(rest, regular(size), ink);
    job
}

/// Everything the item has, or what of it hardly matters. `with_parts`: whoever points at one sees where it comes from.
pub(super) fn rows(ui: &mut Ui, gear: &Gear, parts: &mut Parts, is_hidden: bool, with_parts: bool) -> Done {
    let mut done = Done::default();
    let (rows, percent) = (parts.rows, parts.percent);
    for (i, row) in rows.iter().enumerate().filter(|(_, row)| row.hidden.is_some() == is_hidden) {
        let here = one(ui, gear, (i, row), &mut parts.picked[i], percent, with_parts);
        done.has_focus |= here.has_focus;
        done.is_entered |= here.is_entered;
    }
    if !is_hidden {
        gear.unknown.iter().for_each(|(source, text)| unknown(ui, *source, text));
    }
    if !is_hidden && gear.unknown.is_empty() && rows.iter().all(|row| row.hidden.is_some()) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 37.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, "No relevant stats were found", regular(14.0), theme().dim);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, stroke(1.0, theme().line));
    }
    done
}

fn one(ui: &mut Ui, gear: &Gear, (id, row): (usize, &Row), picked: &mut Picked, percent: i32, with_parts: bool) -> Done {
    let t = theme();
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height(row)), Sense::hover());
    let middle = area.top() + 8.0 + FLAT / 2.0;
    ui.painter().hline(area.x_range(), area.bottom() - 0.5, stroke(1.0, t.line));

    // From the right: the fields, and how much quality the number is about.
    let extent = row.ways[picked.way].extent;
    let mut right = area.right();
    let mut done = Done::default();
    if let Some(extent) = &extent {
        done = fields(ui, id, row, picked, extent, percent, pos2(right - FIELDS, middle - FLAT / 2.0));
        right -= FIELDS + 4.0;
    } else if row.tag != Tag::Not {
        right -= FIELDS + 4.0; // the words of all rows end at the same place
    }
    if let Some(quality) = row.quality {
        let text = ui.painter().layout_no_wrap(format!("Q {quality}%"), regular(14.0), t.faint);
        let place = Rect::from_min_size(pos2(right - text.size().x - 18.0, middle - FLAT / 2.0), vec2(text.size().x + 18.0, FLAT));
        ui.painter().rect_stroke(place, 4, stroke(1.0, t.line), StrokeKind::Inside);
        ui.painter().galley(place.center() - text.size() / 2.0, text, t.faint);
        let hint = "Trade counts with the quality an item gets before somebody uses it, so this may be more than yours shows";
        ui.interact(place, ui.scope_id().with(("quality", id)), Sense::hover()).on_hover_text(hint);
        right = place.left() - 4.0;
    }

    // The box and the words are one button. A number that is another way to look at it is told instead of the usual one.
    let text = match (&extent, picked.way == row.way) {
        (Some(extent), false) => with_number(&row.text, extent.shown()),
        _ => row.text.clone(),
    };
    let left = area.left() + TEXT;
    let whole = |width: f32, rows: usize| {
        let mut job = emphasized(&text, 14.0, t.text, t.text);
        job.wrap = TextWrapping { max_width: width, max_rows: rows, break_anywhere: rows == 1, ..Default::default() };
        ui.painter().layout_job(job)
    };
    let line = whole(right - 4.0 - left, 1);
    let words = Rect::from_min_size(pos2(area.left(), middle - FLAT / 2.0), vec2(TEXT + line.size().x + 4.0, FLAT));
    let response = ui.interact(words, ui.scope_id().with(("row", id)), Sense::CLICK).on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        picked.is_on = !picked.is_on;
    }
    check_box(ui, pos2(area.left() + 6.5, middle), picked.is_on, response.hovered());
    let is_cut = line.elided;
    ui.painter().galley(pos2(left, middle - line.size().y / 2.0), line, t.text);
    if is_cut && response.hovered() {
        // All of it, over whatever is below.
        let all = whole(right - left, usize::MAX);
        let place = Rect::from_min_size(pos2(left, middle - 10.0), vec2(right - left, all.size().y + 5.0));
        let above = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, ui.scope_id().with(("whole", id))));
        above.rect_filled(place.expand2(vec2(4.0, 0.0)), 3, t.hover);
        above.galley(pos2(left, middle - 8.5), all, t.text);
    }

    let mut x = left;
    let line = area.top() + FIRST + SECOND / 2.0;
    if let Some(why) = row.hidden {
        let eye = pos2(area.left() + 6.5, line.min(area.bottom() - BELOW - 6.0));
        icon(ui.painter(), Icon::Hidden, eye, 5.5, t.faint);
        ui.interact(Rect::from_center_size(eye, vec2(16.0, 14.0)), ui.scope_id().with(("why", id)), Sense::hover()).on_hover_text(why);
    }
    if let Some(word) = word(row.tag) {
        let count = if row.parts.len() > 1 { format!(" x {}", row.parts.len()) } else { String::new() };
        x = tag(ui, x, line, &format!("{word}{count}"), colors(row.tag), None) + 8.0;
    }
    for (tier, badge) in &row.badges {
        let (colors, border) = match badge {
            Badge::Best => ((t.warn, t.on_accent), None),
            Badge::Good => ((Color32::TRANSPARENT, t.warn), Some(t.warn)),
            Badge::Plain => ((t.line, t.text), None),
        };
        x = tag(ui, x, line, &format!("Tier {tier}"), colors, border) + 4.0;
    }
    if row.ways.len() > 1 {
        let is_empty = row.tag == Tag::Empty;
        let top = if is_empty { area.top() + FIRST } else { area.bottom() - BELOW - WAYS };
        ways(ui, id, row, picked, percent, pos2(left, top));
    }

    let is_known = |modifier: &Modifier| !modifier.name.is_empty() || modifier.tier.is_some();
    let has_parts = row.tag == Tag::Pseudo && !row.parts.is_empty()
        || row.parts.len() > 1
        || row.parts.first().is_some_and(|part| is_known(&gear.modifiers[part.modifier]));
    if with_parts && has_parts && ui.rect_contains_pointer(area) {
        sources(ui, gear, row, extent.is_some_and(|extent| extent.is_reversed), area);
    }
    done
}

/// The words with another number in the place of the first one.
fn with_number(text: &str, value: i32) -> String {
    let Some(start) = text.find(|c: char| c.is_ascii_digit()) else { return text.into() };
    let length = text[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).count();
    format!("{}{}{}", &text[..start], digits(value), &text[start + length..])
}

fn check_box(ui: &Ui, center: eframe::egui::Pos2, is_on: bool, is_over: bool) {
    let t = theme();
    let place = Rect::from_center_size(center, vec2(13.0, 13.0));
    let (fill, border) = match (is_on, is_over) {
        (true, _) => (t.accent, t.accent),
        (false, true) => (t.inset, t.text),
        (false, false) => (t.inset, t.faint),
    };
    ui.painter().rect(place, 3, fill, stroke(1.2, border), StrokeKind::Inside);
    if is_on {
        icon(ui.painter(), Icon::Check, center, 4.0, t.on_accent);
    }
}

/// A word in a small box. Returns where it ends.
fn tag(ui: &Ui, x: f32, y: f32, text: &str, (fill, ink): (Color32, Color32), border: Option<Color32>) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.into(), regular(12.0), ink);
    // Without a box the words begin where those above them do.
    let is_plain = fill == Color32::TRANSPARENT && border.is_none();
    let space = if is_plain { 0.0 } else { 4.0 };
    let place = Rect::from_min_size(pos2(x, y - 7.0), vec2(galley.size().x + 2.0 * space, 14.0));
    ui.painter().rect_filled(place, 4, fill);
    if let Some(border) = border {
        ui.painter().rect_stroke(place, 4, stroke(1.0, border), StrokeKind::Inside);
    }
    ui.painter().galley(pos2(x + space, y - galley.size().y / 2.0), galley, ink);
    place.right()
}

/// The least and the most. What the game tells as less of something is typed as it is told, and trade counts it below zero.
fn fields(ui: &mut Ui, id: usize, row: &Row, picked: &mut Picked, extent: &Extent, percent: i32, at: eframe::egui::Pos2) -> Done {
    let turned = |value: Option<i32>| value.map(|value| -value);
    let (least, most) = extent.around(row.slack.percent(percent));
    let (mut values, usual) = if extent.is_reversed {
        ([turned(picked.most), turned(picked.least)], [-most, -least])
    } else {
        ([picked.least, picked.most], [least, most])
    };
    let mut done = Done::default();
    let mut is_touched = false;
    let corners = [CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }];
    for (i, (value, hint)) in values.iter_mut().zip(["min", "max"]).enumerate() {
        let field = NumberField {
            id: ui.scope_id().with(("field", id, i)),
            rect: Rect::from_min_size(at + vec2(i as f32 * (FIELD.x + 1.0), 0.0), FIELD),
            value,
            usual: Some(usual[i]),
            step: extent.step(),
            hint,
            corners: corners[i],
            fill: Some(theme().inset),
        };
        let typed = field.show(ui);
        done.has_focus |= typed.has_focus;
        done.is_entered |= typed.is_entered;
        is_touched |= typed.is_touched;
    }
    if is_touched {
        picked.is_on = true;
        let [first, second] = values;
        (picked.least, picked.most) = if extent.is_reversed { (turned(second), turned(first)) } else { (first, second) };
    }
    done
}

/// The ways to search for the same thing: one kind of damage, or room for one kind of modifiers.
fn ways(ui: &mut Ui, id: usize, row: &Row, picked: &mut Picked, percent: i32, at: eframe::egui::Pos2) {
    let t = theme();
    let mut x = at.x;
    for (i, way) in row.ways.iter().enumerate() {
        let ink = match way.name {
            "Fire" => Color32::from_rgb(0xff, 0x7a, 0x5c),
            "Cold" => Color32::from_rgb(0x7c, 0xc0, 0xff),
            "Lightning" => Color32::from_rgb(0xff, 0xe9, 0x5c),
            _ => t.text,
        };
        let galley = ui.painter().layout_no_wrap(way.name.into(), regular(13.0), ink);
        let place = Rect::from_min_size(pos2(x, at.y), vec2(galley.size().x + 18.0, WAYS));
        x = place.right() + 4.0;
        let response = ui.interact(place, ui.scope_id().with(("way", id, i)), Sense::CLICK).on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().rect_filled(place, 4, if response.hovered() { t.line } else { t.hover });
        if picked.way == i {
            ui.painter().rect_stroke(place, 4, stroke(1.0, if ink == t.text { t.accent } else { ink }), StrokeKind::Inside);
        }
        ui.painter().galley(place.center() - galley.size() / 2.0, galley, ink);
        let is_element = way.name != "Any" && row.tag == Tag::Property;
        if response.clicked() || response.secondary_clicked() {
            *picked = Picked { is_on: true, ..Picked::usual(row, i, percent) };
            // Then it only matters that there is nothing of the others.
            if response.secondary_clicked() && is_element {
                (picked.least, picked.most) = (None, None);
            }
        }
        if is_element {
            response.on_hover_text(format!("Only {} damage, and nothing of the others.\nRight-click: however much of it", way.name));
        }
    }
}

/// The modifiers a row is made of, over whatever is below it.
fn sources(ui: &Ui, gear: &Gear, row: &Row, is_reversed: bool, area: Rect) {
    let t = theme();
    let above = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, ui.scope_id().with("sources")));
    let layout = |job: LayoutJob| -> Arc<Galley> { above.layout_job(job) };
    // First how high all of it is, and then where it fits.
    let width = area.width() - TEXT - FIELD.x - 8.0;
    let mut lines: Vec<(Arc<Galley>, bool, Option<i32>)> = Vec::new();
    for part in &row.parts {
        let modifier = &gear.modifiers[part.modifier];
        let mut title = LayoutJob::default();
        title.append(&title_of(modifier), 0.0, TextFormat { italics: true, ..TextFormat::simple(regular(13.5), t.faint) });
        title.wrap.max_width = width;
        lines.push((layout(title), true, None));
        for (i, stat) in modifier.stats.iter().enumerate() {
            let counts = i == part.stat;
            let (ink, bold) = if counts { (t.text, t.text) } else { (t.faint, t.faint) };
            let mut job = emphasized(&stat.text, 13.5, ink, bold);
            job.wrap.max_width = width;
            if !counts {
                job.sections.iter_mut().for_each(|section| section.format.strikethrough = stroke(1.0, t.faint));
            }
            let gives = part.gives.filter(|_| counts).map(|gives| if is_reversed { -gives } else { gives });
            lines.push((layout(job), false, gives));
        }
    }
    let space = |is_title: bool| if is_title { 6.0 } else { 3.0 };
    let height = lines.iter().map(|(galley, is_title, _)| galley.size().y + space(*is_title)).sum::<f32>() + 12.0;
    let screen = ui.ctx().content_rect();
    let top = if area.bottom() + height > screen.bottom() { area.top() - height } else { area.bottom() };
    let place = Rect::from_min_size(pos2(screen.left(), top), vec2(screen.width(), height));
    above.rect_filled(place, 0, t.surface);
    above.rect_filled(place.with_min_y(place.bottom() - 3.0), 0, t.faint);
    above.hline(place.x_range(), place.top(), stroke(1.0, t.line));
    let mut y = place.top();
    for (galley, is_title, gives) in lines {
        y += space(is_title);
        let line = Rect::from_min_size(pos2(area.left() + TEXT, y), galley.size());
        above.galley(line.min, galley, t.text);
        if let Some(gives) = gives {
            let number = Rect::from_center_size(pos2(area.right() - FIELD.x / 2.0, line.center().y), vec2(FIELD.x, 19.0));
            above.rect_stroke(number, 4, stroke(1.0, t.line), StrokeKind::Inside);
            above.text(number.center(), Align2::CENTER_CENTER, digits(gives), regular(13.0), t.text);
        }
        y = line.bottom();
    }
}

/// `Fractured Suffix "of Infamy" (Tier: 1)`
fn title_of(modifier: &Modifier) -> String {
    let kind = match modifier.source {
        Source::Fractured => "Fractured",
        Source::Desecrated => "Desecrated",
        Source::Crafted => "Crafted",
        Source::Implicit => "Implicit",
        Source::Rune => "Augment",
        Source::Enchant if modifier.is_corruption => "Corrupted",
        Source::Enchant => "Enchant",
        Source::Skill => "Skill",
        Source::Relic => "Sanctum",
        _ => "",
    };
    let affix = match modifier.affix {
        Some(Affix::Prefix) => "Prefix",
        Some(Affix::Suffix) => "Suffix",
        None if kind.is_empty() => "Explicit",
        None => "",
    };
    let name = if modifier.name.is_empty() { String::new() } else { format!("\"{}\"", modifier.name) };
    let tier = modifier.tier.map(|tier| format!("(Tier: {tier})")).unwrap_or_default();
    [kind, affix, &name, &tier].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A modifier that trade does not know, or that is too new for this version.
fn unknown(ui: &mut Ui, source: Source, text: &str) {
    let t = theme();
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), FIRST + SECOND + BELOW), Sense::hover());
    ui.painter().hline(area.x_range(), area.bottom() - 0.5, stroke(1.0, t.line));
    let middle = area.top() + 8.0 + FLAT / 2.0;
    icon(ui.painter(), Icon::Warning, pos2(area.left() + 6.5, middle), 6.0, t.warn);
    let left = area.left() + TEXT;
    let mut job = emphasized(text, 14.0, t.text, t.text);
    job.wrap = TextWrapping { max_width: area.right() - left, max_rows: 1, break_anywhere: true, ..Default::default() };
    let line = ui.painter().layout_job(job);
    let is_cut = line.elided;
    let words = Rect::from_min_size(pos2(left, middle - line.size().y / 2.0), line.size());
    ui.painter().galley(words.min, line, t.text);
    if is_cut {
        ui.interact(words, ui.scope_id().with(("unknown", text)), Sense::hover()).on_hover_text(text);
    }
    let from =
        Modifier { source, is_corruption: false, is_mutated: false, affix: None, name: String::new(), tier: None, stats: Vec::new() };
    let y = area.top() + FIRST + SECOND / 2.0;
    let from =
        ui.painter().text(pos2(left, y), Align2::LEFT_CENTER, format!("{} — ", title_of(&from).to_lowercase()), regular(12.0), t.faint);
    ui.painter().text(pos2(from.right(), y), Align2::LEFT_CENTER, "not recognized modifier", regular(12.0), t.warn);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_numbers_are_in_bold() {
        let bold = |text: &str| -> Vec<String> {
            let job = emphasized(text, 13.0, Color32::BLACK, Color32::WHITE);
            assert_eq!(job.text, text);
            let numbers = job.sections.iter().filter(|part| part.format.color == Color32::WHITE);
            numbers.map(|part| job.text[part.byte_range.start.0..part.byte_range.end.0].into()).collect()
        };
        assert_eq!(bold("38% to Fire Resistance"), ["38%"]);
        assert_eq!(bold("Adds 1,043.5 to 94, or 5. Then −3"), ["1,043.5", "94", "5", "3"]);
        assert_eq!(bold("의식 검 -12.5%"), ["-12.5%"]);
        assert!(bold("Loads an additional bolt").is_empty());
    }

    #[test]
    fn another_way_has_another_number() {
        assert_eq!(with_number("Elemental DPS: 103", 3_750), "Elemental DPS: 37.5");
        assert_eq!(
            (with_number("4 Empty Modifier", 200), with_number("Blood Magic", 100)),
            ("2 Empty Modifier".into(), "Blood Magic".into())
        );
    }
}
