//! The tiles: what the item has, and the limit for it, which − and + move.

use crate::format;
use crate::theme::{regular, semibold, theme};
use crate::widgets::{elided, focus_ring, icon, note, pips, put, stroke, Icon, ROUND};
use app::plural;
use eframe::egui::{pos2, vec2, Align2, Rect, Sense, StrokeKind, Ui};
use item::piece::most_points;
use item::{Item, Measure, Role, PROPS};

/// The tiles with the limits.
const TILE: f32 = 46.0;
const GAP: f32 = 5.0;

/// How many lines the tiles take. The modifiers of a tablet stand in pairs.
fn tile_rows(item: &Item) -> usize {
    if !item.has_own_modifiers() {
        return 1;
    }
    item.measures().iter().filter(|(measure, _)| measure.is_modifier()).count().div_ceil(2).max(1)
}

/// How high all of them are together, if there are any.
pub(super) fn tiles_height(item: &Item) -> Option<f32> {
    let rows = tile_rows(item) as f32;
    (!item.measures().is_empty()).then_some(TILE * rows + GAP * (rows - 1.0))
}

/// Where the tile of each value is. Those of a waystone are in one line; the modifiers of a tablet have
/// long names, so they are in two columns beside the uses.
pub(super) fn places(area: Rect, measures: &[(Measure, i32)]) -> Vec<Rect> {
    if measures.iter().all(|(measure, _)| matches!(measure, Measure::Property(_))) || measures.len() == 1 {
        let count = measures.len() as f32;
        let width = (area.width() - GAP * (count - 1.0)) / count;
        let left = |i: usize| area.left() + (width + GAP) * i as f32;
        return (0..measures.len()).map(|i| Rect::from_min_size(pos2(left(i), area.top()), vec2(width, area.height()))).collect();
    }
    let mut places = Vec::new();
    let mut rest = area;
    if measures[0].0 == Measure::Uses {
        let uses = area.with_max_x(area.left() + 82.0);
        places.push(uses);
        rest.min.x = uses.right() + GAP;
    }
    let mods = measures.len() - places.len();
    let width = (rest.width() - GAP) / 2.0;
    for i in 0..mods {
        let min = rest.min + vec2((width + GAP) * (i % 2) as f32, (TILE + GAP) * (i / 2) as f32);
        // The last one takes the whole line when it is alone in it.
        let alone = i + 1 == mods && i % 2 == 0;
        places.push(Rect::from_min_size(min, vec2(if alone { rest.width() } else { width }, TILE)));
    }
    places
}

/// One value of the item and the limit for it.
pub(super) struct Tile<'a> {
    pub(super) item: &'a Item,
    pub(super) measure: Measure,
    pub(super) own: i32,
    pub(super) limit: Option<i32>,
    /// The limit of the search that has found this price.
    pub(super) was: Option<i32>,
    /// How many modifiers the listings may lack, if this may be one of them.
    pub(super) missing: usize,
}

impl Tile<'_> {
    /// Returns the limit as it is after the click, if there was any.
    pub(super) fn show(&self, ui: &mut Ui, rect: Rect) -> Option<i32> {
        let t = theme();
        let Self { measure, own, limit, .. } = *self;
        // Only a waystone shows what it does not have.
        let has = own != 0 || !matches!(measure, Measure::Property(_));
        let response = ui.interact(rect, ui.scope_id().with(("limit", measure)), if has { Sense::click() } else { Sense::hover() });
        let changed = limit != self.was;
        let border = if changed {
            t.accent
        } else if response.hovered() && has {
            t.faint
        } else {
            t.line
        };
        let p = ui.painter();
        p.rect(rect, ROUND, if limit.is_some() { t.surface } else { t.inset }, stroke(1.0, border), StrokeKind::Inside);
        let value = if has { format::measure(measure, own) } else { "–".into() };
        let ink = if has { t.text } else { t.faint };
        if measure == Measure::Uses && rect.height() > TILE {
            // The uses beside the modifiers of a tablet.
            let shift = (rect.height() - TILE * 2.0 - GAP) / 2.0;
            let line = |y: f32| pos2(rect.center().x, rect.top() + shift + y);
            p.text(line(14.0), Align2::CENTER_CENTER, measure.label(), regular(11.5), t.faint);
            p.text(line(36.0), Align2::CENTER_CENTER, value, semibold(22.0), ink);
            pips(p, line(53.0), own, 10);
        } else {
            let top = rect.top() + 14.0;
            let value = p.text(pos2(rect.right() - 8.0, top), Align2::RIGHT_CENTER, value, semibold(13.5), ink);
            let label = if matches!(measure, Measure::Property(_)) { measure.code() } else { measure.label() };
            let label = elided(p, label, regular(11.5), t.faint, value.left() - 6.0 - rect.left() - 8.0);
            put(p, pos2(rect.left() + 8.0, top), Align2::LEFT_CENTER, label);
        }

        let middle = pos2(rect.center().x, rect.bottom() - 14.0);
        let sign = if measure.lower_is_better() { "≤" } else { "≥" };
        let (text, ink) = match limit {
            Some(_) if measure.is_flag() => ("required".into(), if changed { t.accent } else { t.dim }),
            Some(limit) => (format!("{sign} {}", format::measure(measure, limit)), if changed { t.accent } else { t.dim }),
            None => ("any".into(), if changed { t.accent } else { t.faint }),
        };
        p.text(middle, Align2::CENTER_CENTER, text, regular(12.5), ink);
        let noun = self.item.noun();
        if !has {
            response.on_hover_text(format!("This {noun} has no {}", measure.label()));
            return limit;
        }
        // Clicks on the ends of the lower half move the limit, clicks anywhere else switch it. The ends reach the edges
        // of the tile, so that a click that just misses the sign does not switch the limit off.
        let half = rect.with_min_y(rect.bottom() - TILE / 2.0);
        let (less, more) = (half.with_max_x(rect.left() + 28.0), half.with_min_x(rect.right() - 28.0));
        let pointer = response.hover_pos();
        let is_over = |r: Rect| pointer.is_some_and(|pos| r.contains(pos));
        let has_ends = limit.is_some() && !measure.is_flag();
        if has_ends {
            for (area, kind, x) in [(less, Icon::Minus, rect.left() + 13.0), (more, Icon::Plus, rect.right() - 13.0)] {
                icon(p, kind, pos2(x, middle.y), 4.0, if is_over(area) { t.text } else { t.faint });
            }
        }
        // Inside the tile: the next one is close, and in a low panel the page may end at its edge.
        focus_ring(ui, rect.shrink(2.5), &response);
        let next = match limit {
            _ if !response.clicked() => limit,
            Some(limit) if has_ends && is_over(less) => Some(self.moved(limit, -1)),
            Some(limit) if has_ends && is_over(more) => Some(self.moved(limit, 1)),
            Some(_) => None,
            None => Some(self.moved(own, 0)),
        };
        response.on_hover_ui(|ui| {
            let name = match measure {
                Measure::Modifier(stat) => {
                    let lines = self.item.mod_lines.iter().filter(|line| line.stat.is_some_and(|(s, _)| s == stat));
                    lines.map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n")
                }
                _ if measure == Measure::Uses => format!("This tablet can be used for {}", plural(own.max(0) as usize, "more map")),
                Measure::Points => format!("{}: {own}", measure.label()),
                _ => format!("{}: this {noun} has {own}%", measure.label()),
            };
            note(ui, name, t.text);
            let compared = match limit {
                Some(_) if measure.is_flag() => format!("Compared with {noun}s that have it."),
                Some(limit) => {
                    let most = if measure.lower_is_better() { "at most" } else { "at least" };
                    // The tiles of the waystones have no place for the sign.
                    let percent = if matches!(measure, Measure::Property(_)) { "%" } else { "" };
                    format!("Compared with {noun}s that have {most} {}{percent}.", format::measure(measure, limit))
                }
                None => format!("Compared with {noun}s that have any value of it or none."),
            };
            note(ui, compared, t.dim);
            let role = self.item.role(measure);
            if limit.is_none() && role == Role::Idle {
                note(ui, format!("Hardly anybody pays for it on {}s of this type.", self.item.noun()), t.dim);
            }
            if self.missing > 0 && limit.is_some() && measure.stat().is_some() {
                note(ui, format!("They may lack {} of the modifiers.", self.missing), t.dim);
            }
            note(ui, format!("Click to turn the limit {}.", if limit.is_some() { "off" } else { "on" }), t.dim);
        });
        next
    }

    /// The limit some steps away, but still one that means something.
    fn moved(&self, limit: i32, steps: i32) -> i32 {
        let step = match self.measure {
            Measure::Property(i) => PROPS[i].step,
            _ if self.own.abs() > 60 => 5,
            _ if self.own.abs() > 15 => 2,
            _ => 1,
        };
        let limit = limit + steps * step;
        match self.measure {
            Measure::Uses => limit.clamp(1, self.own.max(10)),
            // Nobody sells a trial that gives more than the best one.
            Measure::Points => limit.clamp(1, self.item.piece().and_then(|piece| most_points(piece.what.name)).unwrap_or(self.own)),
            _ if self.own < 0 => limit.min(-1),
            _ => limit.max(1),
        }
    }
}
