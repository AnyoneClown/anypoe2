//! The prices of the currency in the stash.
//!
//! All that is known about a stack is the point where it was copied. Usually this tells its cell, see `slots`, and the
//! price is written there. Otherwise it hangs at the point. Nothing tells later which tab this was, so the prices are not
//! kept for the next time it is opened. Whatever may open another tab, close the stash or change a stack takes them away:
//! no price is better than a wrong one.

use super::{Marks, Placed, Stash};
use crate::board::Place;
use crate::label::{Label, Stamp};
use crate::layout::{apart, Area, Cell, Container, Layout, Tab, Tabs, Target};
use crate::slots::{find, Kind, Stack};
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
    pub stack: Stack,
    pub id: u64,
    /// Its cell on the screen, if that is known.
    pub cell: Option<Area>,
}

impl Loose {
    fn is_at(&self, game: Area, point: (i32, i32)) -> bool {
        self.cell.map_or_else(|| apart(game, self.stack.point, point) <= SAME_CELL, |cell| cell.has(point))
    }
}

impl Marks {
    /// A stack was copied at this point outside the inventory.
    pub(super) fn put_loose(&mut self, game: Area, tabs: &Tabs, point: (i32, i32), item: Known, is_aimed: bool) -> Placed {
        if !Layout::of(game, Tab::GOODS).is_in_tab(point.0, point.1) {
            return Placed::Nowhere;
        }
        self.follow_game(game);
        if !self.needs_keys() {
            // The keys were not followed until now.
            (self.typing, self.dialog) = (false, None);
        }
        self.settle_doubts();
        if !self.may_lie_here(game, point) {
            self.change_tab();
            (self.tab, self.stash) = (Tab::GOODS, Stash::Goods);
        }
        self.loose.push(Loose { stack: Stack { point, good: item.good, is_aimed }, id: item.id, cell: None });
        self.find_cells(game, tabs);
        let Some(mut new) = self.loose.pop() else { return Placed::Nowhere };
        if new.cell.is_some() {
            self.loose.retain(|loose| loose.cell != new.cell);
        } else {
            // A cursor that goes over a stack may copy it near two of its edges. Then its price hangs between them.
            let at = &mut new.stack.point;
            let is_same = |loose: &Loose| loose.cell.is_none() && loose.id == item.id && apart(game, loose.stack.point, point) <= ACROSS;
            if let Some(i) = self.loose.iter().position(is_same).filter(|_| !is_aimed) {
                let other = self.loose.remove(i).stack.point;
                *at = ((point.0 + other.0) / 2, (point.1 + other.1) / 2);
            }
        }
        self.loose.retain(|loose| !loose.is_at(game, new.stack.point));
        self.loose.push(new);
        self.hidden = false;
        self.prove_open(); // the stash opens the inventory too
        Placed::Over
    }

    /// Every stack may tell more about which tab is open, and so where the cells of all of them are.
    fn find_cells(&mut self, game: Area, tabs: &Tabs) {
        if self.stash.page().is_some() {
            // Waystones lie in the same tab, so its cells are known.
            let layout = Layout::of(game, self.tab);
            let grid = layout.grid(Container::Stash);
            self.loose.iter_mut().for_each(|loose| loose.cell = grid.and_then(|grid| grid.cell_around(loose.stack.point)));
            return;
        }
        let stacks: Vec<Stack> = self.loose.iter().map(|loose| loose.stack).collect();
        let found = find(game, &stacks, tabs.waystones.in_folder && tabs.tablets.in_folder);
        self.loose.iter_mut().zip(found.cells).for_each(|(loose, cell)| loose.cell = cell);
        (self.tab, self.kind) = (Tab { in_folder: !found.is_outside, ..Tab::GOODS }, found.kind);
    }

    /// The stacks, if a waystone or a tablet of this tab may lie beside them, so that they stay when it is opened. In a
    /// normal tab everything lies together.
    pub(super) fn take_stacks_beside(&mut self, game: Area, tab: Tab) -> Vec<Loose> {
        self.follow_game(game);
        let is_same = self.is_in_normal_tab() && matches!(tab.kind, StashTab::Normal | StashTab::Quad) && !tab.in_shop;
        if is_same {
            std::mem::take(&mut self.loose)
        } else {
            Vec::new()
        }
    }

    /// Something has just been priced in a tab, and these stacks have been found beside it. They were in another tab after
    /// all if one of them lies where something else does.
    pub(super) fn put_stacks_beside(&mut self, stacks: Vec<Loose>, game: Area, tabs: &Tabs) {
        if !stacks.is_empty() {
            self.loose = stacks;
            self.find_cells(game, tabs);
        }
        if !self.loose.iter().all(|loose| self.may_lie_here(game, loose.stack.point)) {
            self.loose.clear();
        }
    }

    /// What lies in the stash at this point, if it has a price.
    pub(super) fn stack_under(&self, game: Area, point: (i32, i32)) -> Option<usize> {
        self.loose.iter().find(|loose| loose.is_at(game, point))?.stack.good
    }

    fn is_in_normal_tab(&self) -> bool {
        self.stash == Stash::Goods && matches!(self.kind, Some(Kind::Normal))
    }

    /// A tab with cells of one size may be open, for all that the stacks tell.
    pub(super) fn may_be_normal(&self) -> bool {
        self.stash == Stash::Goods && !matches!(self.kind, Some(Kind::Special(_)))
    }

    /// While the stash shows currency, a waystone may have been clicked in this cell of this tab.
    pub(super) fn may_hold_waystone(&self, tab: Tab, cell: Cell) -> bool {
        let layout = Layout::of(self.game, tab);
        let is_there = |loose: &Loose| layout.target(loose.stack.point.0, loose.stack.point.1) == Target::Cell(Container::Stash, cell);
        self.may_be_normal() && matches!(tab.kind, StashTab::Normal | StashTab::Quad) && !tab.in_shop && !self.loose.iter().any(is_there)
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

    /// Something that is no currency was copied here, so this is another tab, unless it may lie beside the stacks.
    pub(super) fn put_other_loose(&mut self, game: Area, point: (i32, i32)) {
        let is_on_stack = self.loose.iter().any(|loose| loose.is_at(game, point));
        let is_other = is_on_stack || self.stash == Stash::Goods && !self.is_in_normal_tab();
        if is_other && Layout::of(game, Tab::GOODS).is_in_tab(point.0, point.1) {
            self.change_tab();
        }
    }

    pub(super) fn shows_loose(&self, game: Area, point: (i32, i32), id: u64) -> bool {
        !self.hidden && self.loose.iter().any(|loose| loose.id == id && loose.is_at(game, point))
    }

    /// The stack under this point, and the middle of its cell, or else where its price hangs.
    pub fn stack_at(&self, game: Area, point: (i32, i32)) -> Option<((i32, i32), u64)> {
        let shown = || self.loose.iter().filter(|_| !self.hidden);
        if let Some((cell, id)) = shown().filter_map(|loose| Some((loose.cell?, loose.id))).find(|(cell, _)| cell.has(point)) {
            return Some((cell.middle(), id));
        }
        let far = |loose: &&Loose| apart(game, loose.stack.point, point);
        let nearest = shown().filter(|loose| loose.cell.is_none()).min_by(|a, b| far(a).total_cmp(&far(b)))?;
        (far(&nearest) <= ON_IT).then_some((nearest.stack.point, nearest.id))
    }

    /// A click with any button. A stack under it is taken or used. Elsewhere a plain left click may press a button of the
    /// tab, which shows other stacks then.
    pub fn on_loose_click(&mut self, game: Area, point: (i32, i32), is_plain: bool) {
        if self.loose.is_empty() || !Layout::of(game, Tab::GOODS).is_in_tab(point.0, point.1) {
            return;
        }
        let before = self.loose.len();
        self.loose.retain(|loose| !loose.is_at(game, point));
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

    /// The prices in cells, and the part of the screen where they are.
    pub fn stack_stamps(&self, state: &State) -> (Area, Vec<Stamp>) {
        let stamp = |loose: &Loose| Some(Stamp { area: loose.cell?, label: Label::of(state.find(loose.id)?, state), taken: false });
        gathered(self.loose.iter().filter(|_| !self.hidden).filter_map(stamp).collect())
    }

    /// The same for those that hang where their stacks were copied.
    pub fn loose_stamps(&self, state: &State, game: Area) -> (Area, Vec<Stamp>) {
        let (whole, unit) = Layout::of(game, Tab::GOODS).tab_area();
        let (width, height) = ((PLACE.0 * unit).round() as i32, (PLACE.1 * unit).round() as i32);
        let stamp = |loose: &Loose| {
            let (x, y) = loose.stack.point;
            let left = (x - width / 2).clamp(whole.left, whole.left + (whole.width - width).max(0));
            let top = (y + (BELOW * unit).round() as i32 - height / 2).clamp(whole.top, whole.top + (whole.height - height).max(0));
            let label = Label::of(state.find(loose.id)?, state);
            Some(Stamp { area: Area { left, top, width, height }, label, taken: false })
        };
        gathered(self.loose.iter().filter(|loose| !self.hidden && loose.cell.is_none()).filter_map(stamp).collect())
    }
}

/// The part of the screen where these are, no larger than it has to be, and their places in it.
fn gathered(mut stamps: Vec<Stamp>) -> (Area, Vec<Stamp>) {
    let area = Area::around(stamps.iter().map(|stamp| stamp.area));
    for stamp in &mut stamps {
        (stamp.area.left, stamp.area.top) = (stamp.area.left - area.left, stamp.area.top - area.top);
    }
    (area, stamps)
}
