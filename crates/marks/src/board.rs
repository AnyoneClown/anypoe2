//! Which item lies in which cell, on every page of the stash and in the inventory.

use super::layout::{Cell, Container, Layout, Spot, Tab, Target};
use super::Known;
use app::State;

/// The program cannot see which tab of the stash is open, so it calls everything that was priced
/// between two changes of the tab a page. The shop counts as one more place in the stash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    Inventory,
    Page(u32),
}

#[cfg(test)]
impl Place {
    pub fn page(self) -> u32 {
        let Self::Page(page) = self else { panic!("not in the stash") };
        page
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Mark {
    pub place: Place,
    pub cell: Cell,
    pub item: Known,
    /// The entry was removed from the list, but can still be brought back.
    pub removed: bool,
    pub spot: Spot,
}

#[derive(Default)]
pub(super) struct Board {
    pub marks: Vec<Mark>,
    /// In which tab the page with each number was; the numbers begin with 1.
    pub pages: Vec<Tab>,
}

impl Board {
    pub fn new_page(&mut self, tab: Tab) -> u32 {
        self.pages.push(tab);
        self.pages.len() as u32
    }

    pub fn tab_of(&self, page: u32) -> Tab {
        self.pages[page as usize - 1]
    }

    fn pages_of(&self, tab: Tab) -> impl DoubleEndedIterator<Item = u32> + '_ {
        (1..=self.pages.len() as u32).filter(move |page| self.tab_of(*page) == tab)
    }

    pub fn put(&mut self, mark: Mark) {
        self.remove(mark.place, mark.cell);
        self.marks.push(mark);
    }

    pub fn has(&self, place: Place, cell: Cell) -> bool {
        self.marks.iter().any(|m| (m.place, m.cell) == (place, cell))
    }

    /// The item in this cell of a page.
    fn stored(&self, page: u32, cell: Cell) -> Option<u64> {
        self.marks.iter().find(|m| (m.place, m.cell) == (Place::Page(page), cell) && !m.removed).map(|m| m.item.id)
    }

    /// Nothing is known to lie in this cell of a page.
    pub fn is_free(&self, page: u32, cell: Cell) -> bool {
        self.stored(page, cell).is_none()
    }

    pub fn marks_of(&self, page: u32) -> impl Iterator<Item = &Mark> {
        self.marks.iter().filter(move |m| m.place == Place::Page(page) && !m.removed)
    }

    /// A known item in its place tells which page of the tab this is, unless there may be more of the
    /// same. `shown` is the page that seems to be open.
    pub fn recognise(&self, tab: Tab, shown: Option<u32>, cell: Cell, item: Known) -> Option<u32> {
        let pages = self.pages_of(tab).rev().filter(|_| item.is_distinct);
        shown.into_iter().chain(pages).find(|page| self.stored(*page, cell) == Some(item.id))
    }

    /// Something new may be priced in a tab before it is recognised. Then it has two pages, and they
    /// become one. When they contradict each other, something has happened unnoticed, and the newer
    /// page is more likely to be right. Returns whether they are one now.
    pub fn join(&mut self, new: u32, known: u32) -> bool {
        let differs = |m: &Mark| self.stored(new, m.cell).is_some_and(|id| id != m.item.id);
        let outdated: Vec<Cell> = self.marks_of(known).filter(|m| differs(m)).map(|m| m.cell).collect();
        self.marks.retain(|m| m.place != Place::Page(known) || !outdated.contains(&m.cell));
        if outdated.is_empty() {
            let cells: Vec<Cell> = self.marks_of(new).map(|m| m.cell).collect();
            self.marks.retain(|m| m.place != Place::Page(known) || !cells.contains(&m.cell));
            self.marks.iter_mut().filter(|m| m.place == Place::Page(new)).for_each(|m| m.place = Place::Page(known));
        }
        outdated.is_empty()
    }

    /// Different items lie in the same cell of the two pages, so these are two tabs.
    fn contradict(&self, a: u32, b: u32) -> bool {
        self.marks_of(a).any(|m| self.stored(b, m.cell).is_some_and(|id| id != m.item.id))
    }

    pub fn remove(&mut self, place: Place, cell: Cell) {
        self.marks.retain(|m| (m.place, m.cell) != (place, cell));
    }

    /// Something was done with this cell of a page. Its tab may have more pages, but not one that
    /// contradicts this one.
    pub fn remove_from_page(&mut self, page: u32, cell: Cell) {
        let same: Vec<u32> = self.pages_of(self.tab_of(page)).filter(|other| !self.contradict(page, *other)).collect();
        self.remove_from(&same, cell);
    }

    /// The same when nobody knows which page of the tab this was.
    pub fn remove_from_tab(&mut self, tab: Tab, cell: Cell) {
        let pages: Vec<u32> = self.pages_of(tab).collect();
        self.remove_from(&pages, cell);
    }

    fn remove_from(&mut self, pages: &[u32], cell: Cell) {
        self.marks.retain(|m| m.cell != cell || !matches!(m.place, Place::Page(page) if pages.contains(&page)));
    }

    /// Takes the newest mark of this item off the shop, or off the stash. Returns whether there was one.
    pub fn take_back(&mut self, id: u64, spot: Spot, in_shop: bool) -> bool {
        let is_there = |place| matches!(place, Place::Page(page) if self.tab_of(page).in_shop == in_shop);
        let mark = self.marks.iter().rposition(|m| (m.item.id, m.spot) == (id, spot) && is_there(m.place));
        mark.map(|i| self.marks.remove(i)).is_some()
    }

    /// Forgets the items that cannot be brought back to the list any more.
    pub fn tidy(&mut self, state: &State) {
        self.marks.retain_mut(|m| {
            m.removed = state.find(m.item.id).is_none();
            !m.removed || state.remembers(m.item.id)
        });
    }

    /// Moves every item to its new tab, which `home` tells by the item and the tab it was in. Those
    /// under which that tab has no cells are forgotten.
    ///
    /// Returns the old number and the new tab of every page, in the order of the new numbers. What
    /// seemed to lie in one tab may turn out to lie in two, and then its page becomes two as well.
    pub fn rearrange(&mut self, home: impl Fn(&Mark, Tab) -> Tab, layout: impl Fn(Tab) -> Option<Layout>) -> Vec<(u32, Tab)> {
        let old = std::mem::take(&mut self.pages);
        let tab_was = |page: u32| old[page as usize - 1];
        let mut pages: Vec<(u32, Tab)> = Vec::new();
        self.marks.retain_mut(|mark| {
            let Place::Page(page) = mark.place else { return true };
            let tab = home(mark, tab_was(page));
            if tab != tab_was(page) {
                let target = layout(tab).map(|l| l.target_of(mark.spot));
                let Some(Target::Cell(Container::Stash, cell)) = target else { return false };
                mark.cell = cell;
            }
            if !pages.contains(&(page, tab)) {
                pages.push((page, tab));
            }
            true
        });
        pages.sort_by_key(|(page, _)| *page); // the newer ones still come last
        for mark in &mut self.marks {
            if let Place::Page(page) = mark.place {
                mark.place = Place::Page(new_number(&pages, page, home(mark, tab_was(page))).unwrap_or_default());
            }
        }
        // Two of the old cells may be one now. What was priced there last is what lies there.
        let cells: Vec<(Place, Cell)> = self.marks.iter().map(|m| (m.place, m.cell)).collect();
        let mut later = cells.iter().enumerate().map(|(i, cell)| cells[i + 1..].contains(cell));
        self.marks.retain(|_| !later.next().unwrap_or_default());
        self.pages = pages.iter().map(|(_, tab)| *tab).collect();
        pages
    }
}

/// The new number of a page after [`Board::rearrange`].
pub(super) fn new_number(pages: &[(u32, Tab)], page: u32, tab: Tab) -> Option<u32> {
    pages.iter().position(|known| *known == (page, tab)).map(|i| i as u32 + 1)
}
