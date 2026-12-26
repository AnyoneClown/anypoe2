//! What a similar item must have: everything the item has in lines, and the few things all items have in chips. A click chooses one,
//! and − and + tell how much of it is enough.

use crate::format;
use crate::theme::{regular, semibold, theme};
use crate::widgets::{icon, stroke, Icon, ROUND};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, StrokeKind, Ui};
use item::gear::{digits, Own, Source};
use item::{Limits, Measure};
use pricing::usual_limit;

/// How high a chip is.
pub(super) const CHIP: f32 = 26.0;
/// The room for − and + at both ends of a chip. It is there also when nothing is chosen: a click moves nothing.
const SIGN: f32 = 20.0;

const ROW: f32 = 25.0;
/// Between two kinds of modifiers.
const SPACE: f32 = 9.0;
/// The room for the limit and its − and +, which is always there: a click moves nothing.
const LIMIT: f32 = 106.0;
/// How far from the ends of that room a click still moves the limit.
const REACH: f32 = 30.0;
/// The room at the end of a line for how good the modifier is.
const TIER: f32 = 28.0;

/// What is chosen now, and what the last search has asked for.
pub(super) struct Choice<'a> {
    pub(super) searched: &'a Limits,
    pub(super) chosen: &'a mut Limits,
    /// How much of its own values the usual limits ask for.
    pub(super) similarity: i32,
}

/// Where somebody has clicked.
enum Hit {
    Less,
    More,
    /// Between them, on the number.
    Limit,
    Rest,
}

impl Choice<'_> {
    fn limit(&self, what: Measure) -> Option<i32> {
        limit_in(self.chosen, what)
    }

    /// Like in the tiles of a waystone: what would be searched for otherwise than the last time stands out.
    fn ink(&self, what: Measure) -> Color32 {
        if self.limit(what) == limit_in(self.searched, what) {
            theme().dim
        } else {
            theme().accent
        }
    }

    /// The last search has asked for it, and the next one would not.
    fn is_left_out(&self, what: Measure) -> bool {
        self.limit(what).is_none() && limit_in(self.searched, what).is_some()
    }

    fn click(&mut self, own: &Own, what: Measure, hit: Hit) {
        let next = match (self.limit(what), hit) {
            (None, _) => Some(usual_limit(what, own.value, self.similarity)),
            (Some(limit), Hit::Less) => Some(moved(step_of(own, what), own.value, limit, -1)),
            (Some(limit), Hit::More) => Some(moved(step_of(own, what), own.value, limit, 1)),
            // Whoever misses a sign does not want to lose the limit.
            (Some(limit), Hit::Limit) => Some(limit),
            (Some(_), Hit::Rest) => None,
        };
        self.chosen.retain(|(known, _)| *known != what);
        self.chosen.extend(next.map(|limit| (what, limit)));
        self.chosen.sort_unstable();
    }
}

fn limit_in(limits: &Limits, what: Measure) -> Option<i32> {
    limits.iter().find(|(known, _)| *known == what).map(|(_, limit)| *limit)
}

fn told(what: Measure, limit: i32) -> String {
    format!("{} {}", if what.lower_is_better() { "≤" } else { "≥" }, format::measure(what, limit))
}

/// The words of the game with the numbers in bold, so that they are found at a glance. The words get their colour later.
fn emphasized(text: &str, size: f32, ink: Color32) -> LayoutJob {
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
        add(&rest[..start], regular(size), Color32::PLACEHOLDER);
        add(&rest[start..end], semibold(size), ink);
        rest = &rest[end..];
    }
    add(rest, regular(size), Color32::PLACEHOLDER);
    job
}

/// What every item has and hardly anybody looks for: the level, the sockets, the quality. They need little room beside the
/// picture.
pub(super) fn chips<'a>(ui: &mut Ui, all: impl Iterator<Item = &'a Own>, choice: &mut Choice) {
    ui.spacing_mut().item_spacing.x = 5.0;
    let mut all: Vec<(&Own, Measure)> = all.filter_map(|own| Some((own, own.what?))).collect();
    // The level is asked for most.
    all.sort_by_key(|(_, what)| what.key() != "ilvl");
    for (own, what) in all {
        chip(ui, own, what, choice);
    }
}

fn chip(ui: &mut Ui, own: &Own, what: Measure, choice: &mut Choice) {
    let t = theme();
    let limit = choice.limit(what);
    let name = own.text.split(':').next().unwrap_or(&own.text);
    let galley = |text: &str, ink: Color32| ui.painter().layout_job(emphasized(text, 12.0, ink));
    // The place is as wide as the longer of the two texts, or a click would move the next chip.
    let widest = galley(&format!("{name} {}", told(what, own.value)), t.text).size().x;
    let text = match limit {
        Some(limit) => galley(&format!("{name} {}", told(what, limit)), choice.ink(what)),
        None => galley(&own.text, t.text),
    };
    let (rect, response) = ui.allocate_exact_size(vec2(widest + 2.0 * SIGN, CHIP), Sense::click());
    let p = ui.painter();
    let (fill, border, ink) = match (limit.is_some(), response.hovered()) {
        (true, _) => (t.selected, t.accent.gamma_multiply(0.75), t.text),
        (false, true) => (t.hover, t.line, t.text),
        (false, false) => (t.inset, if choice.is_left_out(what) { t.accent } else { t.line }, t.dim),
    };
    p.rect(rect, ROUND, fill, stroke(1.0, border), StrokeKind::Inside);
    p.galley(rect.center() - text.size() / 2.0, text, ink);
    let (less, more) = (rect.with_max_x(rect.left() + SIGN + 2.0), rect.with_min_x(rect.right() - SIGN - 2.0));
    let pointer = response.hover_pos();
    let is_over = |area: Rect| limit.is_some() && pointer.is_some_and(|at| area.contains(at));
    if limit.is_some() {
        for (area, kind, x) in [(less, Icon::Minus, rect.left() + 11.0), (more, Icon::Plus, rect.right() - 11.0)] {
            icon(p, kind, pos2(x, rect.center().y), 4.0, if is_over(area) { t.text } else { t.dim });
        }
    }
    if response.clicked() {
        choice.click(
            own,
            what,
            if is_over(less) {
                Hit::Less
            } else if is_over(more) {
                Hit::More
            } else {
                Hit::Rest
            },
        );
    }
}

/// Everything else the item has, in the words of the game: its numbers first, and then its modifiers.
pub(super) fn lines<'a>(ui: &mut Ui, all: impl Iterator<Item = &'a Own>, choice: &mut Choice) {
    ui.spacing_mut().item_spacing.y = 1.0;
    let mut last = None;
    for (i, own) in all.enumerate() {
        let group = group(own.source);
        if last.is_some_and(|last| last != group) {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SPACE), Sense::hover());
            ui.painter().hline(rect.x_range(), rect.center().y, stroke(1.0, theme().line));
        }
        last = Some(group);
        line(ui, i, own, choice);
    }
}

/// The numbers with the sums, the prefixes and suffixes, and what the item has from somewhere else.
fn group(source: Source) -> u8 {
    match source {
        Source::Property | Source::Sum => 0,
        Source::Modifier | Source::Relic => 1,
        Source::Implicit | Source::Skill | Source::Rune | Source::Enchant => 2,
    }
}

/// What has to be known about a line besides its words: where it comes from, and what its value is if there are two.
fn remark(own: &Own) -> Option<String> {
    if let Some(quality) = own.at_quality {
        return Some(format!("at\u{a0}{quality}%\u{a0}quality"));
    }
    let source = match own.source {
        Source::Implicit => Some("implicit"),
        Source::Rune => Some("rune"),
        Source::Enchant => Some("enchant"),
        _ => None,
    };
    let is_range = own.what.and_then(Measure::of_gear).is_some_and(|known| known.text.contains("# to #"));
    let average = is_range.then(|| format!("average {}", digits(own.value)));
    let all: Vec<String> = source.map(String::from).into_iter().chain(average).collect();
    // It is not torn apart at the end of a line.
    (!all.is_empty()).then(|| all.join(" · ").replace(' ', "\u{a0}"))
}

fn line(ui: &mut Ui, id: usize, own: &Own, choice: &mut Choice) {
    let t = theme();
    let width = ui.available_width();
    // Whoever chooses a modifier has to read all of it. What has no colour yet gets it below.
    let mut text = emphasized(&own.text, 13.0, if own.what.is_some() { t.text } else { t.faint });
    text.wrap.max_width = width - 30.0 - LIMIT - TIER;
    if let Some(remark) = remark(own) {
        text.append(&remark, 8.0, TextFormat::simple(regular(11.5), t.faint));
    }
    let text = ui.painter().layout_job(text);
    let (rect, _) = ui.allocate_exact_size(vec2(width, ROW.max(text.size().y + 9.0)), Sense::hover());
    let place = pos2(rect.left() + 30.0, rect.center().y - text.size().y / 2.0);
    let Some(what) = own.what else {
        ui.painter().text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, "not on trade", regular(11.5), t.faint);
        ui.painter().galley(place, text, t.faint);
        return;
    };
    let response = ui.interact(rect, ui.id().with(("choice", id)), Sense::click());
    let limit = choice.limit(what);
    let on = limit.is_some();
    let p = ui.painter();
    let fill = match (on, response.hovered()) {
        (true, _) => t.selected,
        (false, true) => t.hover,
        (false, false) => Color32::TRANSPARENT,
    };
    p.rect_filled(rect, ROUND, fill);
    let mark = Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(14.0, 14.0));
    let border = if on || choice.is_left_out(what) { t.accent } else { t.line };
    p.rect(mark, 3, if on { t.accent } else { t.inset }, stroke(1.0, border), StrokeKind::Inside);
    if on {
        icon(p, Icon::Check, mark.center(), 4.0, t.on_accent);
    }

    let has_value = !what.is_flag();
    let room = Rect::from_min_max(pos2(rect.right() - TIER - LIMIT, rect.top()), pos2(rect.right() - TIER, rect.bottom()));
    let (less, more) = (room.with_max_x(room.left() + REACH), room.with_min_x(room.right() - REACH));
    let pointer = response.hover_pos();
    let is_over = |area: Rect| on && has_value && pointer.is_some_and(|at| area.contains(at));
    if let Some(limit) = limit.filter(|_| has_value) {
        p.text(room.center(), Align2::CENTER_CENTER, told(what, limit), semibold(12.5), choice.ink(what));
        for (area, kind, x) in [(less, Icon::Minus, room.left() + 15.0), (more, Icon::Plus, room.right() - 15.0)] {
            icon(p, kind, pos2(x, room.center().y), 4.0, if is_over(area) { t.text } else { t.dim });
        }
    }
    if let Some(tier) = own.tier {
        p.text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, format!("T{tier}"), regular(11.5), t.faint);
    }
    p.galley(place, text, if on || response.hovered() { t.text } else { t.dim });
    if response.clicked() {
        let hit = match () {
            _ if is_over(less) => Hit::Less,
            _ if is_over(more) => Hit::More,
            _ if is_over(room) => Hit::Limit,
            _ => Hit::Rest,
        };
        choice.click(own, what, hit);
    }
    if own.at_quality.is_some() {
        response.on_hover_text("Trade counts with the quality an item gets before somebody uses it, so this is more than yours shows.");
    }
}

/// What a limit is moved by, and whether by more of it where there is much.
#[derive(Clone, Copy)]
struct Step {
    least: i32,
    grows: bool,
}

fn step_of(own: &Own, what: Measure) -> Step {
    // Whole numbers stay whole, and hundredths are only for what has them.
    let least = if own.value % 100 == 0 { 100 } else { 1 };
    Step { least, grows: !what.of_gear().is_some_and(|known| known.is_threshold()) }
}

/// The limit some steps away. A step is about a twentieth of what the item has, and a round number.
fn moved(Step { least, grows }: Step, own: i32, limit: i32, steps: i32) -> i32 {
    let mut step = least;
    while let Some(next) = [2, 5, 10].iter().map(|n| step * n).filter(|next| grows && *next <= own.abs() / 20).max() {
        step = next;
    }
    // Onto the round numbers, whatever the limit is now.
    let to = if steps > 0 { limit.div_euclid(step) + 1 } else { (limit - 1).div_euclid(step) };
    let limit = to * step;
    if own < 0 {
        limit.min(-least)
    } else {
        limit.max(least)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_moves_in_round_steps() {
        // 137 of 152 Life, 8 of 9%, 4.91 of 5.45%, 1357 of 1508 damage and −23 of −25%.
        for (own, limit, less, more) in [
            (15_200, 13_700, 13_500, 14_000),
            (900, 800, 700, 900),
            (545, 491, 480, 500),
            (150_800, 135_700, 135_000, 140_000),
            (-2_500, -2_300, -2_400, -2_200),
            (100, 100, 100, 200),
        ] {
            let step = Step { least: if own % 100 == 0 { 100 } else { 1 }, grows: true };
            assert_eq!((moved(step, own, limit, -1), moved(step, own, limit, 1)), (less, more), "{own}");
        }
        // Every level counts.
        let step = Step { least: 100, grows: false };
        assert_eq!((moved(step, 8_200, 8_200, -1), moved(step, 8_200, 8_200, 1)), (8_100, 8_300));
    }

    #[test]
    fn only_the_numbers_are_in_bold() {
        let bold = |text: &str| -> Vec<String> {
            let job = emphasized(text, 13.0, Color32::WHITE);
            assert_eq!(job.text, text);
            let numbers = job.sections.iter().filter(|part| part.format.color == Color32::WHITE);
            numbers.map(|part| job.text[part.byte_range.clone()].into()).collect()
        };
        assert_eq!(bold("+38% to Fire Resistance"), ["+38%"]);
        assert_eq!(bold("Adds 1,043.5 to 94, or 5. Then −3"), ["1,043.5", "94", "5", "3"]);
        assert_eq!(bold("의식 검 -12.5%"), ["-12.5%"]);
        assert!(bold("Loads an additional bolt").is_empty());
    }
}
