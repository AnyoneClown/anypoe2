//! Going over the items while the hotkey is held: when the next one is copied, and what was copied where.
//!
//! The cursor goes on while the game answers, and the game may be a moment behind it. A price over the wrong item would
//! be worse than none, so only one press waits for its answer at a time, and an answer counts only if it cannot be about
//! anything else than the item under the cursor. Otherwise the item is asked again: the answer proves that the game has
//! caught up, so the next one is certain.
//!
//! This is only bookkeeping, like `copying`.

#[cfg(test)]
mod tests;

use crate::answers::Item;
use crate::copying::Point;
use crate::layout::{apart, Area, Layout, Tab, Target};
use crate::tracker::SAME_CELL;
use std::time::{Duration, Instant};

/// A shorter press is about one item only, even if the cursor is already on its way to another one.
const HELD: Duration = Duration::from_millis(150);
/// The cursor has not only crossed the corner of a cell. The game has mostly noticed by then too that it is over something
/// else, and if not, the answer tells.
const SETTLED: Duration = Duration::from_millis(10);
/// Without an answer until then, nothing lies under the cursor, and the next item may be asked.
const IN_VAIN: Duration = Duration::from_millis(60);
/// Unless the game was busy. Then it may answer until now,
const LATE: Duration = Duration::from_millis(500);
/// and the answer to the next press comes together with that one.
const TOGETHER: Duration = Duration::from_millis(15);
/// How often the same item is asked while the cursor is on it.
const TRIES: u8 = 3;
/// Where the cells are not known, the cursor has not left the item within this distance, in units of the layout.
const STILL: f32 = 20.0;
/// There may have been an item between two places of the cursor that are farther from each other than this. The smallest
/// cells have a side of 39 units.
const JUMP: f32 = 35.0;

/// What to do now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Wait,
    /// Copy what is under the cursor.
    Press,
    /// The hotkey has been released, and probably nothing lay under the last press. So the player gets the clipboard back
    /// at once, but if the game was only busy, its answer still counts.
    Listen,
    /// The hotkey has been released, and nothing is on its way any more.
    End,
}

#[derive(Clone, Copy)]
struct Asked {
    point: Point,
    at: Instant,
    /// How many items the cursor had come over by then, see [`Sweep::passed`].
    passed: u32,
}

pub struct Sweep {
    begun: Instant,
    is_released: bool,
    /// Where the cursor was at the last look.
    cursor: Point,
    /// It has not left this place since then, and so many presses were made here.
    here: Point,
    since: Instant,
    tries: u8,
    /// Over how many items the cursor has been since the game certainly knew where it was. The first of them and the
    /// one under the cursor count too, and that one was reached here.
    passed: u32,
    spot: Point,
    /// The last answer. If `is_first`, it was about the first of those items.
    last: Option<Item>,
    is_first: bool,
    asked: Option<Asked>,
    /// An earlier press got no answer, and may still get one until then.
    late: Option<Instant>,
    /// Nothing is pressed until then.
    quiet: Option<Instant>,
    /// Where something has been copied.
    done: Vec<Point>,
}

impl Sweep {
    /// The hotkey has been pressed here, and this press is answered elsewhere: see [`Self::skip`].
    pub fn begin(point: Point, now: Instant) -> Self {
        Self {
            begun: now,
            is_released: false,
            cursor: point,
            here: point,
            since: now,
            tries: 0,
            passed: 1,
            spot: point,
            last: None,
            is_first: false,
            asked: Some(Asked { point, at: now, passed: 1 }),
            late: None,
            quiet: None,
            done: Vec::new(),
        }
    }

    /// The same where nothing can be copied, such as over the panel. So nothing has been pressed yet.
    pub fn beside(point: Point, now: Instant) -> Self {
        Self { asked: None, ..Self::begin(point, now) }
    }

    /// The first press has got this answer.
    pub fn skip(&mut self, item: Item) {
        (self.last, self.is_first) = (Some(item), true);
        self.done.extend(self.asked.take().map(|asked| asked.point));
    }

    pub fn release(&mut self) {
        self.is_released = true;
    }

    pub fn is_released(&self) -> bool {
        self.is_released
    }

    /// The last press, if its answer may still come. That is not one to whatever is pressed after it. The first press does
    /// not count, because it is answered elsewhere.
    pub fn unanswered(&self) -> Option<(Point, Instant)> {
        self.asked.filter(|asked| asked.at > self.begun).map(|asked| (asked.point, asked.at))
    }

    /// Changes of the clipboard are of interest only while this is so.
    pub fn is_waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// The game has copied this, and the cursor is here now. Returns where it lies, if that is certain.
    pub fn answer(&mut self, item: Item, cursor: Point, now: Instant, cells: &Cells) -> Option<Point> {
        let asked = self.asked.take()?;
        if self.late.take().is_some_and(|until| now < until) {
            self.quiet = Some(now + TOGETHER); // this may be the answer to the earlier press, and another one comes
        }
        let has_stayed = asked.at >= self.since && cells.are_same(asked.point, cursor, STILL);
        let is_certain = match self.passed {
            1 => true,
            2 => self.is_first && self.last != Some(item),
            _ => false,
        };
        // Whatever it was about, the game has seen the cursor where the key was pressed.
        self.passed -= asked.passed - 1;
        (self.last, self.is_first) = (Some(item), has_stayed && is_certain && item != Item::Unread);
        self.is_first.then(|| {
            self.done.push(asked.point);
            asked.point
        })
    }

    /// Call it many times a second, and after every answer. `may_press`: an item may lie under the cursor.
    pub fn step(&mut self, cursor: Point, may_press: bool, now: Instant, cells: &Cells) -> Step {
        let before = std::mem::replace(&mut self.cursor, cursor);
        if !cells.are_same(self.here, cursor, STILL) {
            (self.here, self.since, self.tries) = (cursor, now, 0);
        }
        if !cells.are_same(self.spot, cursor, SAME_CELL) {
            self.spot = cursor;
            self.passed += if apart(cells.game, before, cursor) > JUMP { 2 } else { 1 };
        }
        if self.asked.is_some_and(|asked| now.duration_since(asked.at) < IN_VAIN) {
            return Step::Wait;
        }
        if self.is_released {
            let may_come = self.unanswered().is_some_and(|(_, at)| now.duration_since(at) < LATE);
            return if may_come { Step::Listen } else { Step::End };
        }
        // An item that has not answered is asked again when the cursor comes back: the game may have missed the key.
        let in_vain = self.asked.filter(|asked| asked.at >= self.since).map(|asked| asked.point);
        let is_known = self.done.iter().copied().chain(in_vain).any(|point| cells.are_same(point, cursor, SAME_CELL));
        let is_soon = now.duration_since(self.begun) < HELD
            || now.duration_since(self.since) < SETTLED
            || self.quiet.is_some_and(|until| now < until);
        if !may_press || is_known || is_soon || self.tries == TRIES {
            return Step::Wait;
        }
        if let Some(asked) = self.asked {
            self.late = Some(asked.at + LATE);
        }
        self.asked = Some(Asked { point: cursor, at: now, passed: self.passed });
        self.tries += 1;
        Step::Press
    }
}

/// Tells one item from the next one by the place of the cursor.
pub struct Cells {
    game: Area,
    /// Of every tab that may be open.
    layouts: Vec<Layout>,
    /// Of the tabs with the waystones and the tablets, while stacks were priced in what may be one of them. Such stacks do not
    /// always tell that the tab is in no folder, and then its first row seems to have the names of tabs.
    beside: Vec<Layout>,
}

impl Cells {
    pub(crate) fn of(game: Area, tabs: impl Iterator<Item = Tab>) -> Self {
        Self { game, layouts: tabs.map(|tab| Layout::of(game, tab)).collect(), beside: Vec::new() }
    }

    pub(crate) fn with_beside(self, tabs: impl Iterator<Item = Tab>) -> Self {
        Self { beside: tabs.map(|tab| Layout::of(self.game, tab)).collect(), ..self }
    }

    /// The inventory or a tab of the stash may show an item here.
    pub fn may_hold(&self, (x, y): Point) -> bool {
        self.layouts.iter().any(|layout| matches!(layout.target(x, y), Target::Cell(..)) || layout.is_in_tab(x, y))
    }

    /// The same for a click, which would do something else on the name of a tab or on a button of the waystone tab.
    pub fn may_click(&self, (x, y): Point) -> bool {
        let is_beside = self.beside.iter().any(|layout| matches!(layout.target(x, y), Target::Cell(..)));
        is_beside
            || self.layouts.iter().any(|layout| match layout.target(x, y) {
                Target::Cell(..) => true,
                Target::Tabs => false,
                _ => layout.is_in_tab(x, y),
            })
    }

    /// The two points are in the same cell, whichever tab is open. Where there are no known cells, they are not farther
    /// from each other than this.
    fn are_same(&self, a: Point, b: Point, reach: f32) -> bool {
        self.layouts.iter().all(|layout| {
            let cell = |(x, y): Point| match layout.target(x, y) {
                Target::Cell(container, cell) => Some((container, cell)),
                _ => None,
            };
            match (cell(a), cell(b)) {
                (None, None) => apart(self.game, a, b) <= reach,
                (a, b) => a == b,
            }
        })
    }
}
