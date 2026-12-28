//! Concludes from keys and clicks what is open, and so where the prices have to be shown.
//!
//! What is known, and what can be seen because of it, is here. Three things change it, and each has a
//! file: keys and clicks (`keys`), copied items (`copied`), and corrected settings (`tabs`). Nobody
//! knows in which tab currency lies, so it is in a file of its own (`loose`), and so is what trade tells about the cells
//! of the shop (`shop`).

mod copied;
mod keys;
mod loose;
mod shop;
mod tabs;
#[cfg(test)]
mod tests;

use self::loose::Loose;
pub(super) use self::loose::SAME_CELL;
use self::shop::Shelf;
use super::board::{Board, Mark, Place};
use super::label::{Label, Stamp};
use super::layout::{Area, Cell, Container, Grid, Layout, Tab, Tabs, Target};
use super::slots::Kind;
use super::sweep::Cells;
use super::window::Trail;
use app::State;
use item::Class;
use settings::StashTab;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long the price stays after its item has been clicked: it is needed for the price dialog.
const TAKEN_TIME: Duration = Duration::from_secs(20);

/// What the player has just pressed in the game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pressed {
    pub inventory: bool,
    /// The key that closes all panels of the game. Usually it is Space, which is the dodge roll too.
    pub close: bool,
    pub escape: bool,
    pub enter: bool,
    /// Ctrl+F, which starts a search in the stash.
    pub search: bool,
    /// An arrow, which opens another tab of the stash.
    pub arrow: bool,
    /// A key that moves the character.
    pub walk: bool,
}

/// Where the price of a copied item has gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placed {
    /// Over the item.
    Over,
    /// The item lies in something else than the inventory, the stash or the shop, or the player wants no
    /// prices there.
    Nowhere,
    /// The item lies above the cells of its tab, so the player has chosen the wrong kind of tab.
    WrongTab,
}

/// The stash, as far as is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stash {
    #[default]
    Closed,
    /// It is open, but shows a tab that has not been recognised yet.
    Unknown,
    /// It shows currency. Which tab this is can only be guessed.
    Goods,
    Page(u32),
}

impl Stash {
    fn page(self) -> Option<u32> {
        match self {
            Self::Page(page) => Some(page),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Marks {
    board: Board,
    /// The prices of the currency in the stash.
    loose: Vec<Loose>,
    /// In what kind of tab they lie, while the stash shows only currency, as far as is known.
    kind: Option<Kind>,
    /// Where the game was at the last look, and when they were copied.
    game: Area,
    /// The last clicked cell of the inventory. Its item has probably left it.
    taken: Option<(Cell, Instant)>,
    /// What lies in the open tab of the shop, although it was not copied.
    shelf: Shelf,
    /// The inventory is open, as far as is known.
    open: bool,
    stash: Stash,
    /// Which tab was open the last time something was priced in the stash.
    tab: Tab,
    /// What has been copied in the window that is open instead of the world: the stash or the shop.
    trail: Trail,
    /// The cells clicked while the stash seemed to be closed, for every tab they may be in, and whether an earlier click
    /// may have opened it.
    doubtful: Vec<(Tab, Cell, bool)>,
    /// A click was made since everything was closed. The stash opens with nothing else, so the first one was on no item.
    clicked: bool,
    /// It is not certain any more whether the inventory is open: a click may have opened it unnoticed, together with the
    /// stash or a merchant, or the character has walked away from them.
    unsure: bool,
    /// The player has hidden the prices together with the panel.
    hidden: bool,
    /// A message or a search is being typed, so letters mean nothing.
    typing: bool,
    /// When something was done that asks for a price. The next Enter probably confirms it.
    dialog: Option<Instant>,
    /// Everything has been closed since the last press of the hotkey, so its answer must not bring the prices back.
    /// `None`: it has not been pressed yet.
    shut: Option<bool>,
    /// The second in which something was certainly open the last time, by the clock of the world.
    proven: i64,
    /// When the player has come to the area that is known, by the clock on the wall.
    moved: Option<i64>,
    /// The player is in a map, a tower, the arena of a boss or a trial, and there is no stash in it.
    in_map: bool,
}

impl Marks {
    /// There is something to show or to find out.
    pub fn needs_keys(&self) -> bool {
        !self.board.marks.is_empty() || self.stash != Stash::Closed
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A known tab of the stash is open, so it matters when it changes.
    pub fn is_stash_shown(&self) -> bool {
        matches!(self.stash, Stash::Page(_) | Stash::Goods)
    }

    /// The tab whose cells are looked at now.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The cells the cursor may be over now.
    pub fn cells(&self, game: Area, tabs: &Tabs) -> Cells {
        let others = tabs.all().filter(|_| !self.is_stash_shown());
        let is_mixed = |tab: &Tab| matches!(tab.kind, StashTab::Normal | StashTab::Quad) && !tab.in_shop;
        let beside = tabs.all().filter(|tab| is_mixed(tab) && self.may_be_normal());
        Cells::of(game, others.chain([self.tab])).with_beside(beside)
    }

    /// The price of this item is over this point of the screen now.
    pub fn shows(&self, game: Area, point: (i32, i32), id: u64) -> bool {
        if self.shows_loose(game, point, id) {
            return true;
        }
        let Target::Cell(container, cell) = Layout::of(game, self.tab).target(point.0, point.1) else { return false };
        let place = self.visible(container);
        self.board.marks.iter().any(|m| Some(m.place) == place && (m.cell, m.item.id) == (cell, id))
    }

    /// The cell at this point of the screen where a price is or may be, as far as it is known: that of a stack in the
    /// stash, or one of the inventory.
    pub fn cell_at(&self, game: Area, point: (i32, i32)) -> Option<Area> {
        let stack = self.loose.iter().filter_map(|loose| loose.cell).find(|cell| cell.has(point));
        stack.or_else(|| Layout::of(game, self.tab).grid(Container::Inventory)?.cell_around(point))
    }

    /// The waystones and tablets that have been priced in the inventory, whether it is open or not. The one that was
    /// clicked last has probably left it.
    pub fn inventory(&self) -> Vec<u64> {
        let taken = self.taken.map(|(cell, _)| cell);
        let is_there = |m: &&Mark| m.place == Place::Inventory && !m.removed && Some(m.cell) != taken;
        // The card that adds them up has a line for each of these two.
        let is_added = |m: &&Mark| Class::WITH_TAB.contains(&m.item.class);
        self.board.marks.iter().filter(is_there).filter(is_added).map(|m| m.item.id).collect()
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    fn forget_taken(&mut self) {
        if let Some((cell, _)) = self.taken.take() {
            self.board.remove(Place::Inventory, cell);
        }
    }

    /// Something here ends by itself after a while, even if nothing happens.
    pub fn is_waiting(&self) -> bool {
        self.taken.is_some() || self.dialog.is_some() || self.stash.page().is_some_and(|page| self.shelf.shows(page))
    }

    /// Drops the marks nobody needs any more.
    pub fn tidy(&mut self, state: &State, now: Instant) {
        self.follow_area(state);
        if self.taken.is_some_and(|(_, at)| now.duration_since(at) >= TAKEN_TIME) {
            self.forget_taken();
        }
        self.dialog = self.dialog.filter(|at| now.duration_since(*at) < TAKEN_TIME);
        self.board.tidy(state);
        self.tidy_loose(state);
        self.tidy_shelf(state);
    }

    /// The game closes everything on the way to another area, and its log tells a moment later that the player is there.
    fn follow_area(&mut self, state: &State) {
        let played = &state.maps.played;
        self.in_map = played.is_inside;
        if std::mem::replace(&mut self.moved, played.moved) == played.moved {
            return;
        }
        // The log knows only whole seconds. An area takes longer than one to load, so what was open in the same second was
        // open before that.
        if played.moved.is_some_and(|moved| self.proven + state.maps.ahead <= moved) {
            self.close_all();
        }
    }

    /// Something can be seen that is only there while the inventory is open.
    fn prove_open(&mut self) {
        (self.open, self.unsure) = (true, false);
        self.proven = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64);
    }

    /// What can be seen in this grid now, as far as is known.
    fn visible(&self, container: Container) -> Option<Place> {
        match (container, self.stash) {
            _ if self.hidden => None,
            (Container::Inventory, _) => self.open.then_some(Place::Inventory),
            (Container::Stash, Stash::Page(page)) => Some(Place::Page(page)),
            (Container::Stash, _) => None,
        }
    }

    /// Everything to draw now in one of the grids.
    pub fn stamps(&self, state: &State, container: Container, grid: &Grid) -> Vec<Stamp> {
        let place = self.visible(container);
        let stamp = |mark: &Mark| {
            let entry = state.find(mark.item.id)?;
            let taken = container == Container::Inventory && self.taken.is_some_and(|(cell, _)| cell == mark.cell);
            Some(Stamp { area: grid.place(mark.cell), label: Label::of(entry, state), taken })
        };
        let mut stamps: Vec<Stamp> = self.board.marks.iter().filter(|m| Some(m.place) == place).filter_map(stamp).collect();
        if let Some(Place::Page(page)) = place {
            stamps.extend(self.shelf_stamps(state, page, grid));
        }
        stamps
    }
}
