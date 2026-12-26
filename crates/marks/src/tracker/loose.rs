//! The prices in the tab of the currency.
//!
//! Its cells have many sizes and places, so all that is known about a stack is the point where it was copied, and its
//! price hangs there. Nothing tells later which tab this was, so the prices are not kept for the next time it is opened.
//! Whatever may open another tab, close the stash or change a stack takes them away: no price is better than a wrong one.

use super::{Marks, Placed, Stash};
use crate::board::Place;
use crate::label::{Label, Stamp};
use crate::layout::{apart, Area, Cell, Container, Layout, Tab, Target};
use crate::Known;
use app::State;
use item::Class;
use settings::StashTab;

/// Two points that are not farther from each other than this are in the same cell, in units of the layout. A normal
/// cell has a side of 78 of them.
pub(crate) const SAME_CELL: f32 = 60.0;
/// A cursor that is no farther from such a point is certainly on the stack: half of a normal cell. The stack beside it may
/// have no price, and must not seem to have this one.
const ON_IT: f32 = 40.0;
/// The diagonal of a normal cell.
const ACROSS: f32 = 110.0;
/// Where the price hangs: its size and how far its middle is below the point, so that it is in the lower part of the cell
/// and the number of things in the stack stays visible.
const PLACE: (f32, f32) = (130.0, 26.0);
const BELOW: f32 = 20.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct Loose {
    pub point: (i32, i32),
    pub id: u64,
}

impl Marks {
    /// A stack was copied at this point outside the inventory.
    pub(super) fn put_loose(&mut self, game: Area, mut point: (i32, i32), item: Known, is_aimed: bool) -> Placed {
        if !Layout::of(game, Tab::GOODS).is_in_tab(point.0, point.1) {
            return Placed::Nowhere;
        }
        self.follow_game(game);
        if !self.needs_keys() {
            // The keys were not followed until now.
            (self.typing, self.dialog) = (false, None);
        }
        if !self.may_lie_here(game, point) {
            self.change_tab();
            (self.tab, self.stash) = (Tab::GOODS, Stash::Goods);
        }
        // A cursor that goes over a stack may copy it near two of its edges. Then its price hangs between them.
        let is_same = |loose: &Loose| !is_aimed && loose.id == item.id && apart(game, loose.point, point) <= ACROSS;
        if let Some(i) = self.loose.iter().position(is_same) {
            let other = self.loose.remove(i).point;
            point = ((point.0 + other.0) / 2, (point.1 + other.1) / 2);
        }
        self.loose.retain(|loose| apart(game, loose.point, point) > SAME_CELL);
        self.loose.push(Loose { point, id: item.id });
        (self.open, self.hidden) = (true, false); // the stash opens the inventory too
        Placed::Over
    }

    /// The points are those of the screen, so other stacks are there once the game has moved or has got another size.
    pub fn follow_game(&mut self, game: Area) {
        if std::mem::replace(&mut self.game, game) != game {
            self.loose.clear();
        }
    }

    /// The tab that is open may have this stack at this point. A normal one may hold waystones and currency together.
    fn may_lie_here(&self, game: Area, (x, y): (i32, i32)) -> bool {
        match self.stash {
            Stash::Goods => true,
            Stash::Page(page) if matches!(self.tab.kind, StashTab::Normal | StashTab::Quad) => {
                let target = Layout::of(game, self.tab).target(x, y);
                matches!(target, Target::Cell(Container::Stash, cell) if self.board.is_free(page, cell))
            }
            _ => false,
        }
    }

    /// Something that is no currency was copied here, so this is another tab.
    pub(super) fn put_other_loose(&mut self, game: Area, (x, y): (i32, i32)) {
        if self.stash == Stash::Goods && Layout::of(game, Tab::GOODS).is_in_tab(x, y) {
            self.change_tab();
        }
    }

    pub(super) fn shows_loose(&self, game: Area, point: (i32, i32), id: u64) -> bool {
        !self.hidden && self.loose.iter().any(|loose| loose.id == id && apart(game, loose.point, point) <= SAME_CELL)
    }

    /// The stack under this point, and where its price hangs.
    pub fn stack_at(&self, game: Area, point: (i32, i32)) -> Option<((i32, i32), u64)> {
        let far = |loose: &&Loose| apart(game, loose.point, point);
        let nearest = self.loose.iter().filter(|_| !self.hidden).min_by(|a, b| far(a).total_cmp(&far(b)))?;
        (far(&nearest) <= ON_IT).then_some((nearest.point, nearest.id))
    }

    /// A click with any button. A stack under it is taken or used. Elsewhere a plain left click may press a button of the
    /// tab, which shows other stacks then.
    pub fn on_loose_click(&mut self, game: Area, point: (i32, i32), is_plain: bool) {
        if self.loose.is_empty() || !Layout::of(game, Tab::GOODS).is_in_tab(point.0, point.1) {
            return;
        }
        let before = self.loose.len();
        self.loose.retain(|loose| apart(game, loose.point, point) > SAME_CELL);
        if is_plain && self.loose.len() == before {
            self.loose.clear();
        }
    }

    /// Something goes from the inventory to the stash, and there it may join a stack that has a price.
    pub(super) fn on_sent_to_stash(&mut self, cell: Cell) {
        let mut marks = self.board.marks.iter();
        let is_no_currency = marks.any(|m| (m.place, m.cell) == (Place::Inventory, cell) && m.item.class != Class::Good);
        if !is_no_currency {
            self.loose.clear();
        }
    }

    pub(super) fn tidy_loose(&mut self, state: &State) {
        self.loose.retain(|loose| state.find(loose.id).is_some() || state.remembers(loose.id));
    }

    /// The part of the screen where these prices are, no larger than it has to be, and all of them.
    pub fn loose_stamps(&self, state: &State, game: Area) -> (Area, Vec<Stamp>) {
        let (whole, unit) = Layout::of(game, Tab::GOODS).tab_area();
        let (width, height) = ((PLACE.0 * unit).round() as i32, (PLACE.1 * unit).round() as i32);
        let stamp = |loose: &Loose| {
            let (x, y) = (loose.point.0 - whole.left, loose.point.1 - whole.top);
            let left = (x - width / 2).clamp(0, (whole.width - width).max(0));
            let top = (y + (BELOW * unit).round() as i32 - height / 2).clamp(0, (whole.height - height).max(0));
            let label = Label::of(state.find(loose.id)?, state);
            Some(Stamp { area: Area { left, top, width, height }, label, taken: false })
        };
        let mut stamps: Vec<Stamp> = self.loose.iter().filter(|_| !self.hidden).filter_map(stamp).collect();
        let Area { left, top, width, height } = Area::around(stamps.iter().map(|stamp| stamp.area));
        for stamp in &mut stamps {
            (stamp.area.left, stamp.area.top) = (stamp.area.left - left, stamp.area.top - top);
        }
        (Area { left: whole.left + left, top: whole.top + top, width, height }, stamps)
    }
}
