//! The new prices over a whole tab of the shop, after one of its items was copied.
//!
//! Trade tells in which tab and cell everything that is for sale lies, but not which tab is open in the game. One item
//! that was copied where trade says it lies tells that, so no other has to be copied. Only what needs another price
//! gets one here: there is nothing to do about the rest.

use super::{Marks, Stash};
use crate::board::Place;
use crate::label::{Label, Stamp};
use crate::layout::{Cell, Grid, Tab};
use app::{State, Verdict, Ware};
use item::Item;
use std::time::Duration;

/// The player moves and sells things, so an older check may tell the wrong cells.
const FRESH: Duration = Duration::from_secs(3600);

/// A tab of the shop that was recognised.
struct Open {
    page: u32,
    name: String,
    /// Where something lies in it.
    cells: Vec<Cell>,
}

/// What trade has told about the tab of the shop that is open.
#[derive(Default)]
pub(super) struct Shelf {
    tab: Option<Open>,
    /// What was taken away or got its price since the check, by the names of the tabs. Without a name nobody knows in
    /// which of them it was, so it counts for all: no price is better than a wrong one.
    done: Vec<(Option<String>, Cell)>,
    /// The cell whose price is being written in the game.
    pub asked: Option<Cell>,
    /// When the check was that this is about.
    checked_at: i64,
}

impl Shelf {
    /// The name of the tab, if this page is one that was recognised.
    fn name(&self, page: u32) -> Option<&str> {
        self.tab.as_ref().filter(|tab| tab.page == page).map(|tab| tab.name.as_str())
    }

    /// This page may have prices that end by themselves an hour after the check.
    pub fn shows(&self, page: u32) -> bool {
        self.name(page).is_some()
    }

    /// Trade has told that something else lies in this cell of the page, and it is probably still there.
    pub fn has(&self, page: u32, cell: Cell) -> bool {
        self.tab.as_ref().is_some_and(|tab| tab.page == page && tab.cells.contains(&cell) && !self.is_done(&tab.name, cell))
    }

    /// What trade has seen in this cell is not there any more, or has got its price.
    fn is_done(&self, name: &str, cell: Cell) -> bool {
        self.done.iter().any(|(tab, done)| *done == cell && tab.as_ref().is_none_or(|tab| tab == name))
    }

    /// The pages have got other numbers, or the check is too old.
    pub fn close(&mut self) {
        self.tab = None;
    }

    /// The player has done something with what lies here. `page` is that of the open tab, if it is known.
    pub fn finish(&mut self, page: Option<u32>, cell: Cell) {
        let done = (page.and_then(|page| self.name(page)).map(String::from), cell);
        if !self.done.contains(&done) {
            self.done.push(done);
        }
    }

    /// Everything is about the last check. A new one has seen all of it as it is now.
    fn follow(&mut self, checked_at: i64) {
        if self.checked_at != checked_at {
            self.done.clear();
            self.checked_at = checked_at;
        }
    }
}

/// Everything for sale that trade has seen in a cell.
fn placed(state: &State) -> impl Iterator<Item = (&str, Cell, &Ware)> {
    state.shop.wares.iter().filter_map(|ware| ware.offer.spot.as_ref().map(|spot| (spot.tab.as_str(), spot.cell, ware)))
}

/// The cells of this tab where something lies. `None` if two things lie in one, because then two tabs have this name,
/// or if one is no cell of the shop.
fn cells_of(state: &State, name: &str, grid: &Grid) -> Option<Vec<Cell>> {
    let mut cells: Vec<Cell> = placed(state).filter(|(tab, ..)| *tab == name).map(|(_, cell, _)| cell).collect();
    let count = cells.len();
    cells.sort_unstable();
    cells.dedup();
    (cells.len() == count && cells.iter().all(|cell| grid.has(*cell))).then_some(cells)
}

impl Marks {
    /// An item has just been copied, and its price put over it. In the shop it tells which tab this is.
    pub fn read_shelf(&mut self, state: &State, id: u64, grid: &Grid) {
        let (Stash::Page(page), Tab::SHOP) = (self.stash, self.tab) else { return };
        let mark = self.board.marks.iter().rfind(|mark| (mark.place, mark.item.id) == (Place::Page(page), id));
        let (Some(cell), Some(entry)) = (mark.map(|mark| mark.cell), state.find(id)) else { return };
        self.tidy_shelf(state);
        if state.shop.checked_within(FRESH).is_none() {
            return;
        }
        let here: Vec<(&str, &Item)> =
            placed(state).filter(|(_, at, _)| *at == cell).map(|(tab, _, ware)| (tab, &ware.entry.item)).collect();
        let is_same = |item: &Item| item.is_like(&entry.item);
        if let Some(name) = self.shelf.name(page) {
            let is_open = match here.iter().find(|(tab, _)| *tab == name) {
                Some((_, item)) if !self.shelf.is_done(name, cell) => is_same(item),
                // Something new may lie in a cell that was free or has been emptied. It is not new if trade has seen it
                // in this cell of another tab.
                _ => !here.iter().any(|(tab, item)| *tab != name && is_same(item)),
            };
            if is_open {
                return;
            }
            self.shelf.tab = None;
        }
        let mut names = here.iter().filter(|(_, item)| is_same(item)).map(|(tab, _)| *tab);
        if let (Some(name), None) = (names.next(), names.next()) {
            self.shelf.tab = cells_of(state, name, grid).map(|cells| Open { page, name: name.into(), cells });
        }
    }

    /// There may be a new check, or the tab stays open for longer than the last one is good for.
    pub(super) fn tidy_shelf(&mut self, state: &State) {
        match state.shop.checked_within(FRESH) {
            Some(checked_at) => self.shelf.follow(checked_at),
            None => self.shelf.close(),
        }
    }

    /// The prices of what was not copied in the open tab, where they should be others.
    pub(super) fn shelf_stamps(&self, state: &State, page: u32, grid: &Grid) -> Vec<Stamp> {
        let (Some(name), Some(rates)) = (self.shelf.name(page), &state.rates) else { return Vec::new() };
        let is_done = |cell: Cell| self.shelf.is_done(name, cell);
        let needs_another = |ware: &Ware| matches!(ware.verdict(rates, self.shelf.checked_at), Verdict::Cheap | Verdict::Dear);
        placed(state)
            .filter(|(tab, cell, _)| *tab == name && grid.has(*cell) && !is_done(*cell) && !self.board.has(Place::Page(page), *cell))
            .filter(|(.., ware)| needs_another(ware))
            .map(|(_, cell, ware)| Stamp { area: grid.place(cell), label: Label::of(&ware.entry, state), taken: false })
            .collect()
    }
}
