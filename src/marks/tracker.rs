//! Remembers which item lies in which cell, and concludes what is open from keys and clicks.

use super::label::{Label, Stamp};
use super::layout::{Area, Cell, Container, Grid, Layout, Tab, Tabs, Target};
use super::window::{Copied, Trail};
use super::{Item, Known};
use crate::app::State;
use crate::settings::StashTab;
use std::time::{Duration, Instant};

/// How long the price stays after its item has been clicked: it is needed for the price dialog.
const TAKEN_TIME: Duration = Duration::from_secs(20);

/// What the player has just pressed in the game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pressed {
    pub inventory: bool,
    pub escape: bool,
    pub enter: bool,
    /// Ctrl+F, which starts a search in the stash.
    pub search: bool,
    /// An arrow, which opens another tab of the stash.
    pub arrow: bool,
    /// A key that moves the character.
    pub walk: bool,
}

/// The program cannot see which tab of the stash is open, so it calls everything that was priced
/// between two changes of the tab a page. The shop counts as one more place in the stash.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Inventory,
    Page(u32),
}

#[cfg(test)]
impl Place {
    fn page(self) -> u32 {
        let Self::Page(page) = self else { panic!("not in the stash") };
        page
    }
}

/// The stash, as far as is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stash {
    #[default]
    Closed,
    /// It is open, but shows a tab that has not been recognised yet.
    Unknown,
    Page(u32),
}

#[derive(Clone, Copy, Debug)]
struct Mark {
    place: Place,
    cell: Cell,
    /// The number of the entry.
    id: u64,
    is_tablet: bool,
    is_listed: bool,
    /// The entry was removed from the list, but can still be brought back.
    removed: bool,
    /// Where the cursor was.
    point: (i32, i32),
}

#[derive(Default)]
pub struct Marks {
    marks: Vec<Mark>,
    /// The last clicked cell of the inventory. Its item has probably left it.
    taken: Option<(Cell, Instant)>,
    /// The inventory is open, as far as is known.
    open: bool,
    stash: Stash,
    /// Which tab was open the last time something was priced in the stash.
    tab: Tab,
    /// In which tab the page with each number was; the numbers begin with 1.
    pages: Vec<Tab>,
    /// What has been copied in the window that is open instead of the world: the stash or the shop.
    trail: Trail,
    /// The cells clicked while the stash seemed to be closed, for every tab they may be in.
    doubtful: Vec<(Tab, Cell)>,
    /// The player has hidden the prices together with the panel.
    hidden: bool,
    /// A message or a search is being typed, so letters mean nothing.
    typing: bool,
    /// When something was done that asks for a price. The next Enter probably confirms it.
    dialog: Option<Instant>,
}

impl Marks {
    /// There is something to show or to find out.
    pub fn needs_keys(&self) -> bool {
        !self.marks.is_empty() || self.stash != Stash::Closed
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A known tab of the stash is open, so it matters when it changes.
    pub fn is_stash_shown(&self) -> bool {
        matches!(self.stash, Stash::Page(_))
    }

    /// The tab whose cells are looked at now.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Something that is kept in this tab was copied in the stash, so this tab is open.
    pub fn open_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.lose_page(); // it has changed unnoticed
            self.tab = tab;
        }
    }

    /// Something was copied at this point of the screen. Returns `false` when a waystone or a tablet
    /// lies above the cells of its tab: then the player has chosen the wrong kind of tab.
    pub fn put_at(&mut self, game: Area, tabs: &Tabs, point: (i32, i32), item: Item) -> bool {
        let target = |tab| Layout::of(game, tab).target(point.0, point.1);
        let known = match item {
            Item::Known(known) => known,
            Item::Other => {
                if let Target::Cell(container, cell) = target(self.tab) {
                    self.put_other(container, cell);
                }
                return true;
            }
            Item::Unread => return true,
        };
        let own = tabs.holding(known.is_tablet);
        let in_stash = target(own);
        if let Target::Cell(Container::Inventory, cell) = in_stash {
            self.put(Container::Inventory, cell, point, known);
            return true;
        }
        let miss = |tab| Layout::of(game, tab).grid(Container::Stash).and_then(|grid| grid.miss(point.0, point.1));
        let (shop, stash) = (if tabs.shop { miss(Tab::SHOP) } else { None }, miss(own));
        // Without a price, an item is only in the shop if that is open already.
        let maybe_shop = known.is_listed || (self.tab.in_shop && self.stash != Stash::Closed);
        if stash.is_none() && (shop.is_none() || !maybe_shop) {
            return in_stash != Target::Tabs;
        }
        let copied = Copied::new(point, known, shop, stash);
        let is_first = self.trail.is_empty();
        self.trail.push(copied);
        let mut in_shop = if is_first { maybe_shop && copied.is_for_shop() } else { self.tab.in_shop };
        let mut found = vec![copied];
        if let Some(misjudged) = self.trail.misjudged(in_shop).filter(|_| !is_first) {
            found = misjudged.to_vec();
            self.take_back(&mut found, in_shop);
            in_shop = !in_shop;
        }
        for Copied { point, item, .. } in found {
            let tab = if in_shop { Tab::SHOP } else { tabs.holding(item.is_tablet) };
            if let Target::Cell(Container::Stash, cell) = Layout::of(game, tab).target(point.0, point.1) {
                self.open_tab(tab);
                self.put(Container::Stash, cell, point, item);
            }
        }
        true
    }

    /// These items do not lie in the shop, or in the stash, where they were put. Those that have left it
    /// since then do not come back, and the last one has not been put anywhere yet.
    fn take_back(&mut self, copied: &mut Vec<Copied>, from_shop: bool) {
        let last = copied.pop();
        copied.retain(|c| {
            let is_same = |m: &Mark| {
                let is_there = matches!(m.place, Place::Page(page) if self.tab_of(page).in_shop == from_shop);
                is_there && (m.id, m.point) == (c.item.id, c.point)
            };
            let place = self.marks.iter().rposition(is_same);
            place.map(|i| self.marks.remove(i)).is_some()
        });
        copied.extend(last);
    }

    /// An item was copied in this cell, so what it lies in is certainly open. The stash opens the
    /// inventory too.
    pub fn put(&mut self, container: Container, cell: Cell, point: (i32, i32), item: Known) {
        if !self.needs_keys() {
            // The keys were not followed until now.
            (self.typing, self.dialog) = (false, None);
            self.doubtful.clear();
        }
        let place = match container {
            Container::Inventory => Place::Inventory,
            Container::Stash => {
                let page = self.find_page(cell, item);
                self.stash = Stash::Page(page);
                Place::Page(page)
            }
        };
        self.remove(place, cell);
        self.marks.push(Mark { place, cell, id: item.id, is_tablet: item.is_tablet, is_listed: item.is_listed, removed: false, point });
        if place == Place::Inventory && self.taken.is_some_and(|(c, _)| c == cell) {
            self.taken = None;
        }
        (self.open, self.hidden) = (true, false);
    }

    /// A known item in its place tells which page this is, unless there may be more of the same.
    /// Another one in that place tells that the tab has changed unnoticed: an item does not leave
    /// the stash without a click.
    fn find_page(&mut self, cell: Cell, item: Known) -> u32 {
        let shown = if let Stash::Page(page) = self.stash { Some(page) } else { None };
        // What lies in the cell now tells whether that click was a step.
        let spot = (self.tab, cell);
        let doubtful = self.doubtful.contains(&spot);
        self.doubtful.retain(|s| *s != spot);
        let pages = if item.is_distinct { self.pages_of(self.tab) } else { Vec::new() };
        let known = shown.into_iter().chain(pages.into_iter().rev()).find(|page| self.stored(*page, cell) == Some(item.id));
        let Some(known) = known else {
            if doubtful {
                self.remove_from_stash(self.tab, cell);
            }
            return shown.filter(|page| self.stored(*page, cell).is_none()).unwrap_or_else(|| {
                self.pages.push(self.tab);
                self.pages.len() as u32
            });
        };
        if let Some(shown) = shown.filter(|shown| *shown != known) {
            self.join(shown, known);
        }
        known
    }

    fn tab_of(&self, page: u32) -> Tab {
        self.pages[page as usize - 1]
    }

    fn pages_of(&self, tab: Tab) -> Vec<u32> {
        (1..=self.pages.len() as u32).filter(|page| self.tab_of(*page) == tab).collect()
    }

    /// The item in this cell of a page.
    fn stored(&self, page: u32, cell: Cell) -> Option<u64> {
        self.marks.iter().find(|m| (m.place, m.cell) == (Place::Page(page), cell) && !m.removed).map(|m| m.id)
    }

    /// Something new may be priced in a tab before it is recognised. Then it has two pages, and they
    /// become one. When they contradict each other, something has happened unnoticed, and the newer
    /// page is more likely to be right.
    fn join(&mut self, new: u32, known: u32) {
        let differs = |m: &Mark| self.stored(new, m.cell).is_some_and(|id| id != m.id);
        let outdated: Vec<Cell> = self.marks_of(known).filter(|m| differs(m)).map(|m| m.cell).collect();
        self.marks.retain(|m| m.place != Place::Page(known) || !outdated.contains(&m.cell));
        if outdated.is_empty() {
            let cells: Vec<Cell> = self.marks_of(new).map(|m| m.cell).collect();
            self.marks.retain(|m| m.place != Place::Page(known) || !cells.contains(&m.cell));
            self.marks.iter_mut().filter(|m| m.place == Place::Page(new)).for_each(|m| m.place = Place::Page(known));
        }
    }

    fn marks_of(&self, page: u32) -> impl Iterator<Item = &Mark> {
        self.marks.iter().filter(move |m| m.place == Place::Page(page) && !m.removed)
    }

    /// Different items lie in the same cell of the two pages, so these are two tabs.
    fn contradict(&self, a: u32, b: u32) -> bool {
        self.marks_of(a).any(|m| self.stored(b, m.cell).is_some_and(|id| id != m.id))
    }

    /// Something else lies in this cell.
    pub fn put_other(&mut self, container: Container, cell: Cell) {
        match (container, self.stash) {
            (Container::Inventory, _) => self.remove(Place::Inventory, cell),
            (Container::Stash, Stash::Page(page)) if self.has(Place::Page(page), cell) => self.change_tab(),
            _ => {}
        }
    }

    fn has(&self, place: Place, cell: Cell) -> bool {
        self.marks.iter().any(|m| (m.place, m.cell) == (place, cell))
    }

    fn remove(&mut self, place: Place, cell: Cell) {
        self.marks.retain(|m| (m.place, m.cell) != (place, cell));
    }

    /// Drops the marks in this cell of every page of the tab.
    fn remove_from_stash(&mut self, tab: Tab, cell: Cell) {
        let pages = self.pages_of(tab);
        self.marks.retain(|m| m.cell != cell || !pages.iter().any(|page| m.place == Place::Page(*page)));
    }

    /// The player has corrected what kinds of tabs there are, so the prices in the stash find new
    /// cells. `layout` is `None` when the game is not running.
    pub fn change_tabs(&mut self, old: Tabs, new: Tabs, layout: impl Fn(Tab) -> Option<Layout>) {
        self.doubtful.clear();
        self.trail.clear();
        // The shop stays where it is. What was put in the stash goes there only when the player says
        // that the shop is where listed items lie.
        let old_pages = std::mem::take(&mut self.pages);
        let tab_was = |page: u32| old_pages[page as usize - 1];
        let home = |mark: &Mark, page: u32| {
            let in_shop = tab_was(page).in_shop || (mark.is_listed && !old.shop);
            if new.shop && in_shop {
                Tab::SHOP
            } else {
                new.holding(mark.is_tablet)
            }
        };
        // What is known to lie in the open tab tells which one it is, unless it belongs to two.
        let shown = if let Stash::Page(page) = self.stash { Some(page) } else { None };
        let mut homes = shown.into_iter().flat_map(|page| {
            let marks = self.marks.iter().filter(move |m| m.place == Place::Page(page));
            marks.map(move |m| (m, page))
        });
        let first = homes.next().map(|(mark, page)| home(mark, page));
        let is_known = first.is_some() && homes.all(|(mark, page)| Some(home(mark, page)) == first);
        let likely = match first {
            Some(tab) if is_known => tab,
            _ if self.tab.in_shop && new.shop => Tab::SHOP,
            _ if self.tab == old.waystones => new.waystones,
            _ => new.tablets,
        };
        // The pages with prices and their new tabs. Waystones and tablets that seemed to lie in one
        // tab may turn out to lie in two, and then their page becomes two as well.
        let mut pages: Vec<(u32, Tab)> = Vec::new();
        self.marks.retain_mut(|mark| {
            let Place::Page(page) = mark.place else { return true };
            let tab = home(mark, page);
            if tab != tab_was(page) {
                let target = layout(tab).map(|l| l.target(mark.point.0, mark.point.1));
                let Some(Target::Cell(Container::Stash, cell)) = target else { return false };
                mark.cell = cell;
            }
            if !pages.contains(&(page, tab)) {
                pages.push((page, tab));
            }
            true
        });
        pages.sort_by_key(|(page, _)| *page); // the newer ones still come last
        let number = |page: u32, tab: Tab| pages.iter().position(|known| *known == (page, tab)).map(|i| i as u32 + 1);
        for mark in &mut self.marks {
            if let Place::Page(page) = mark.place {
                mark.place = Place::Page(number(page, home(mark, page)).unwrap_or_default());
            }
        }
        // Two of the old cells may be one now. What was priced there last is what lies there.
        let cells: Vec<(Place, Cell)> = self.marks.iter().map(|m| (m.place, m.cell)).collect();
        let mut later = cells.iter().enumerate().map(|(i, cell)| cells[i + 1..].contains(cell));
        self.marks.retain(|_| !later.next().unwrap_or_default());
        let mut followed = [likely, new.waystones, new.tablets].into_iter().filter(|tab| tab.kind != StashTab::Off);
        self.tab = followed.next().unwrap_or(likely);
        self.stash = match self.stash {
            Stash::Closed => Stash::Closed,
            _ if self.tab.kind == StashTab::Off => Stash::Closed,
            Stash::Page(page) if is_known => number(page, likely).map_or(Stash::Unknown, Stash::Page),
            // Any of the tabs may be open.
            _ => Stash::Unknown,
        };
        self.pages = pages.into_iter().map(|(_, tab)| tab).collect();
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    pub fn on_keys(&mut self, pressed: Pressed) {
        if pressed.escape {
            // It closes the inventory, the stash and the price dialog.
            (self.open, self.typing) = (false, false);
            self.close_stash();
            self.forget_taken();
        } else if pressed.enter {
            // It confirms a price, or opens the chat and sends the message.
            let dialog = self.dialog.take();
            self.typing = !self.typing && dialog.is_none();
        } else if pressed.search {
            self.typing = true;
        } else if self.typing {
            // Everything else belongs to the text.
        } else if pressed.inventory {
            self.open = !self.open;
            self.close_stash();
        } else if pressed.walk {
            self.leave_stash();
        } else if pressed.arrow {
            self.change_tab();
        }
    }

    pub fn on_click(&mut self, target: Target, ctrl: bool, now: Instant) {
        self.typing = false;
        match target {
            Target::Cell(Container::Inventory, cell) => self.on_inventory_click(cell, ctrl, now),
            Target::Cell(Container::Stash, cell) => {
                self.on_stash_click(cell, ctrl);
                if !ctrl {
                    self.on_shop_click(target, now); // an item is put there
                }
            }
            Target::Search => self.typing = true,
            Target::Tabs => self.change_tab(),
            Target::World => self.leave_stash(),
            Target::Nothing => {}
        }
    }

    /// Putting an item in the shop asks for its price, and so does a right click on one that is there.
    pub fn on_shop_click(&mut self, target: Target, now: Instant) {
        if self.tab.in_shop && self.stash != Stash::Closed && matches!(target, Target::Cell(Container::Stash, _)) {
            self.dialog = Some(now);
        }
    }

    /// The wheel over the names of the tabs, or with Ctrl anywhere, opens another tab.
    pub fn on_wheel(&mut self, target: Target, ctrl: bool) {
        if ctrl || target == Target::Tabs {
            self.change_tab();
        }
    }

    fn change_tab(&mut self) {
        self.trail.clear();
        self.lose_page();
    }

    fn lose_page(&mut self) {
        if self.stash != Stash::Closed {
            self.stash = Stash::Unknown;
        }
    }

    fn close_stash(&mut self) {
        self.doubtful.clear();
        self.trail.clear();
        (self.stash, self.dialog) = (Stash::Closed, None);
    }

    /// The game closes the stash when the character walks away, and the inventory with it.
    fn leave_stash(&mut self) {
        self.doubtful.clear();
        if self.stash != Stash::Closed {
            self.open = false;
            self.close_stash();
        }
    }

    /// The item is taken, goes to the inventory, or is changed by the orb in the hand.
    fn on_stash_click(&mut self, cell: Cell, ctrl: bool) {
        match self.stash {
            // This tab may have more pages, but not one that contradicts what is shown.
            Stash::Page(page) => {
                let same: Vec<u32> = self.pages_of(self.tab_of(page)).into_iter().filter(|other| !self.contradict(page, *other)).collect();
                self.marks.retain(|m| m.cell != cell || !same.iter().any(|page| m.place == Place::Page(*page)));
            }
            _ => self.on_unknown_click(self.tab, cell, ctrl),
        }
    }

    /// A click in a cell of the stash that may show this tab, or another one, or be closed.
    pub fn on_unknown_click(&mut self, tab: Tab, cell: Cell, ctrl: bool) {
        match self.stash {
            Stash::Page(_) => {}
            // This may be a step in the world.
            Stash::Closed if !ctrl => self.doubtful.push((tab, cell)),
            // Nobody knows in which tab this was, and no price is better than a wrong one.
            _ => self.remove_from_stash(tab, cell),
        }
    }

    /// A left click takes the item, and one with Ctrl sends it to the stash.
    fn on_inventory_click(&mut self, cell: Cell, ctrl: bool, now: Instant) {
        // A plain click does not end the dialog: this is how the currency is chosen in it. A tab of
        // the stash asks for no price, and one of the shop does.
        if ctrl && (self.tab.in_shop || !self.is_stash_shown()) {
            self.dialog = Some(now);
        }
        if !self.has(Place::Inventory, cell) {
            return;
        }
        // The stash and the merchants open the inventory without a key.
        self.open |= ctrl;
        if self.open && !self.hidden {
            if self.taken.is_none_or(|(c, _)| c != cell) {
                self.forget_taken();
                self.taken = Some((cell, now));
            }
        } else if self.open {
            self.remove(Place::Inventory, cell);
        }
    }

    fn forget_taken(&mut self) {
        if let Some((cell, _)) = self.taken.take() {
            self.remove(Place::Inventory, cell);
        }
    }

    /// Drops the marks nobody needs any more.
    pub fn tidy(&mut self, state: &State, now: Instant) {
        if self.taken.is_some_and(|(_, at)| now.duration_since(at) >= TAKEN_TIME) {
            self.forget_taken();
        }
        self.dialog = self.dialog.filter(|at| now.duration_since(*at) < TAKEN_TIME);
        self.marks.retain(|m| state.remembers(m.id));
        self.marks.iter_mut().for_each(|m| m.removed = state.find(m.id).is_none());
    }

    /// Everything to draw now in one of the grids.
    pub fn stamps(&self, state: &State, container: Container, grid: &Grid) -> Vec<Stamp> {
        let place = match (container, self.stash) {
            _ if self.hidden => None,
            (Container::Inventory, _) => self.open.then_some(Place::Inventory),
            (Container::Stash, Stash::Page(page)) => Some(Place::Page(page)),
            (Container::Stash, _) => None,
        };
        let stamp = |mark: &Mark| {
            let entry = state.find(mark.id)?;
            let taken = container == Container::Inventory && self.taken.is_some_and(|(cell, _)| cell == mark.cell);
            Some(Stamp { area: grid.place(mark.cell), label: Label::of(entry), taken })
        };
        self.marks.iter().filter(|m| Some(m.place) == place).filter_map(stamp).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::layout::tests::{layout, of, FULL_HD};
    use crate::marks::Area;
    use crate::settings::Settings;

    fn state(names: &[&str]) -> State {
        let mut state = State::default();
        for name in names {
            assert!(state.add(&format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nPack Size: +20%\n")));
        }
        state
    }

    const NOTHING: Pressed = Pressed { inventory: false, escape: false, enter: false, search: false, arrow: false, walk: false };
    const INVENTORY: Pressed = Pressed { inventory: true, ..NOTHING };
    const ESCAPE: Pressed = Pressed { escape: true, ..NOTHING };
    const ENTER: Pressed = Pressed { enter: true, ..NOTHING };
    const SEARCH: Pressed = Pressed { search: true, ..NOTHING };
    const ARROW: Pressed = Pressed { arrow: true, ..NOTHING };
    const WALK: Pressed = Pressed { walk: true, ..NOTHING };

    fn waystone(id: u64) -> Known {
        Known { id, is_tablet: false, is_distinct: true, is_listed: false }
    }

    fn tablet(id: u64) -> Known {
        Known { is_tablet: true, ..waystone(id) }
    }

    fn put(marks: &mut Marks, cell: Cell, id: u64) {
        marks.put(Container::Inventory, cell, (0, 0), waystone(id));
    }

    fn click(marks: &mut Marks, cell: Cell, ctrl: bool, now: Instant) {
        marks.on_click(Target::Cell(Container::Inventory, cell), ctrl, now);
    }

    fn click_elsewhere(marks: &mut Marks, now: Instant) {
        marks.on_click(Target::Nothing, false, now);
    }

    #[test]
    fn typing_does_not_hide_the_prices() {
        let (state, now) = (state(&["A"]), Instant::now());
        let mut marks = Marks::default();
        put(&mut marks, (0, 0), 1);
        // A message in the chat, a search ended with a click, and one ended with Enter.
        for (start, end) in [(ENTER, Some(ENTER)), (SEARCH, None)] {
            marks.on_keys(start);
            marks.on_keys(INVENTORY);
            assert_eq!(shown(&mut marks, &state, now).len(), 1);
            match end {
                Some(end) => marks.on_keys(end),
                None => click_elsewhere(&mut marks, now),
            }
            marks.on_keys(INVENTORY);
            assert_eq!(shown(&mut marks, &state, now), []);
            marks.on_keys(INVENTORY);
        }
        // Here Enter confirms the price of an item with no mark, and nothing is typed after it.
        click(&mut marks, (5, 0), true, now);
        click_elsewhere(&mut marks, now);
        marks.on_keys(ENTER);
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now), []);
        marks.on_keys(INVENTORY);
        // The same for a marked one, and then a message is written.
        put(&mut marks, (1, 0), 1);
        click(&mut marks, (0, 0), true, now);
        marks.on_keys(ENTER);
        for key in [ENTER, INVENTORY, ENTER] {
            marks.on_keys(key);
            assert_eq!(shown(&mut marks, &state, now).len(), 2);
        }
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now), []);
        marks.on_keys(INVENTORY);

        // Nobody follows the keys without marks, so the end of a search may be missed.
        marks.on_keys(SEARCH);
        [(0, 0), (1, 0)].into_iter().for_each(|cell| marks.put_other(Container::Inventory, cell));
        put(&mut marks, (0, 0), 1);
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now), []);
    }

    #[test]
    fn a_click_with_ctrl_tells_that_the_inventory_is_open() {
        let (state, now) = (state(&["A", "B", "C"]), Instant::now());
        let mut marks = Marks::default();
        (0..3).for_each(|i| put(&mut marks, (i, 0), i as u64 + 1));
        marks.on_keys(INVENTORY);
        // A merchant has opened it, and the program does not know that.
        click(&mut marks, (1, 0), false, now); // or this may be a step
        click(&mut marks, (7, 0), true, now);
        assert_eq!(shown(&mut marks, &state, now), []);
        click(&mut marks, (0, 0), true, now);
        assert_eq!(shown(&mut marks, &state, now), [(0, true), (1, false), (2, false)]);
        // While the prices are hidden by hand, a waystone that is sent away leaves none.
        marks.set_hidden(true);
        click(&mut marks, (1, 0), true, now);
        marks.set_hidden(false);
        assert_eq!(shown(&mut marks, &state, now), [(0, true), (2, false)]);
        marks.put_other(Container::Inventory, (0, 0));
        marks.put_other(Container::Inventory, (2, 0));
        assert!(marks.marks.is_empty());
    }

    /// The left edges of the marks, and which of them is taken.
    fn shown(marks: &mut Marks, state: &State, now: Instant) -> Vec<(i32, bool)> {
        shown_in(marks, state, now, Container::Inventory)
    }

    fn shown_in(marks: &mut Marks, state: &State, now: Instant, container: Container) -> Vec<(i32, bool)> {
        let layout = of(FULL_HD, StashTab::Waystones);
        let grid = layout.grid(container).unwrap();
        let column = |left: i32| (left as f32 / grid.cell).round() as i32;
        marks.tidy(state, now);
        marks.stamps(state, container, grid).iter().map(|s| (column(s.area.left), s.taken)).collect()
    }

    #[test]
    fn marks_are_shown_with_the_inventory() {
        let (state, now) = (state(&["A", "B"]), Instant::now());
        let mut marks = Marks::default();
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now), []);
        put(&mut marks, (0, 0), 1);
        put(&mut marks, (3, 1), 2);
        assert_eq!(shown(&mut marks, &state, now), [(0, false), (3, false)]);
        for closing in [INVENTORY, ESCAPE] {
            marks.on_keys(closing);
            assert_eq!(shown(&mut marks, &state, now), []);
            marks.on_keys(INVENTORY);
            assert_eq!(shown(&mut marks, &state, now).len(), 2);
        }
        // Hidden by hand, they come back only when the inventory is open.
        marks.set_hidden(true);
        assert_eq!(shown(&mut marks, &state, now), []);
        marks.on_keys(INVENTORY);
        marks.set_hidden(false);
        assert_eq!(shown(&mut marks, &state, now), []);
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now).len(), 2);
        // Another waystone in the same cell, and the same one in two cells.
        put(&mut marks, (0, 0), 2);
        assert_eq!(shown(&mut marks, &state, now), [(3, false), (0, false)]);
    }

    #[test]
    fn a_taken_waystone_keeps_its_price_for_the_dialog() {
        let (state, now) = (state(&["A", "B", "C"]), Instant::now());
        let mut marks = Marks::default();
        (0..3).for_each(|i| put(&mut marks, (i, 0), i as u64 + 1));
        click(&mut marks, (7, 3), false, now);
        click_elsewhere(&mut marks, now);
        assert!(shown(&mut marks, &state, now).iter().all(|(_, taken)| !taken));
        click(&mut marks, (0, 0), true, now);
        assert_eq!(shown(&mut marks, &state, now), [(0, true), (1, false), (2, false)]);
        // The next one takes its place, clicks elsewhere do not matter.
        click_elsewhere(&mut marks, now);
        click(&mut marks, (1, 0), false, now);
        assert_eq!(shown(&mut marks, &state, now), [(1, true), (2, false)]);
        assert_eq!(shown(&mut marks, &state, now + TAKEN_TIME), [(2, false)]);
        // Or it is gone when the dialog is closed.
        click(&mut marks, (2, 0), true, now);
        marks.on_keys(ESCAPE);
        assert!(marks.marks.is_empty());
    }

    #[test]
    fn marks_follow_the_list() {
        let (mut state, now) = (state(&["A", "B"]), Instant::now());
        let mut marks = Marks::default();
        put(&mut marks, (0, 0), 1);
        put(&mut marks, (1, 0), 2);
        state.clear();
        assert_eq!(shown(&mut marks, &state, now), []);
        state.undo();
        assert_eq!(shown(&mut marks, &state, now).len(), 2);
        state.remove(1);
        state.dismiss_notice();
        assert_eq!(shown(&mut marks, &state, now), [(1, false)]);
        assert_eq!(marks.marks.len(), 1);
    }

    #[test]
    fn prices_in_the_stash_are_shown_with_their_tab() {
        let (state, now) = (state(&["A", "B", "C"]), Instant::now());
        let mut marks = Marks::default();
        let store = |marks: &mut Marks, cell, id| marks.put(Container::Stash, cell, (0, 0), waystone(id));
        let columns = |marks: &mut Marks| shown_in(marks, &state, now, Container::Stash).iter().map(|(c, _)| *c).collect::<Vec<_>>();
        type Change = fn(&mut Marks, Instant);
        let other_tab: [(&str, Change); 8] = [
            ("a click on a tab", |m, now| m.on_click(Target::Tabs, false, now)),
            ("an arrow", |m, _| m.on_keys(ARROW)),
            ("the wheel over the tabs", |m, _| m.on_wheel(Target::Tabs, false)),
            ("the wheel with Ctrl", |m, _| m.on_wheel(Target::World, true)),
            ("Escape", |m, _| m.on_keys(ESCAPE)),
            ("the inventory key", |m, _| m.on_keys(INVENTORY)),
            ("a step", |m, _| m.on_keys(WALK)),
            ("a click in the world", |m, now| m.on_click(Target::World, false, now)),
        ];
        store(&mut marks, (0, 0), 1);
        store(&mut marks, (1, 0), 2);
        assert_eq!(columns(&mut marks), [0, 1]);
        for (name, change) in other_tab {
            change(&mut marks, now);
            assert!(columns(&mut marks).is_empty(), "{name}");
            assert!(!marks.is_stash_shown());
            // One waystone in its place is enough to recognise the tab.
            store(&mut marks, (1, 0), 2);
            assert_eq!(columns(&mut marks), [0, 1], "{name}");
        }
        // None of these change the tab.
        marks.on_wheel(Target::Nothing, false);
        marks.on_click(Target::Nothing, false, now);
        marks.on_click(Target::Search, false, now);
        [INVENTORY, WALK, ARROW].into_iter().for_each(|key| marks.on_keys(key));
        assert_eq!(columns(&mut marks), [0, 1]);
        marks.on_click(Target::Nothing, false, now);

        // Another tab has its own prices, and the first one is still known.
        marks.on_click(Target::Tabs, false, now);
        store(&mut marks, (0, 0), 3);
        store(&mut marks, (4, 2), 1);
        assert_eq!(columns(&mut marks), [0, 4]);
        store(&mut marks, (1, 0), 2);
        assert_eq!(columns(&mut marks), [1], "a change of the tab nobody noticed");
        store(&mut marks, (1, 0), 3);
        assert_eq!(columns(&mut marks), [1], "it was a third tab");
        marks.put_other(Container::Stash, (1, 0));
        assert!(columns(&mut marks).is_empty());
        marks.put_other(Container::Stash, (1, 0));

        // A clicked item is not there any more.
        store(&mut marks, (1, 0), 2);
        store(&mut marks, (0, 0), 1);
        marks.on_click(Target::Cell(Container::Stash, (0, 0)), true, now);
        assert_eq!(columns(&mut marks), [1]);
        store(&mut marks, (0, 0), 2);
        assert_eq!(columns(&mut marks), [1, 0]);
        marks.set_hidden(true);
        assert!(columns(&mut marks).is_empty());
        marks.clear();
        assert!(!marks.needs_keys());
    }

    /// Prices a waystone in the first row of the stash.
    fn store(marks: &mut Marks, column: i32, id: u64) {
        marks.put(Container::Stash, (column, 0), (0, 0), waystone(id));
    }

    fn stored(marks: &mut Marks, state: &State) -> Vec<i32> {
        let mut columns: Vec<i32> = shown_in(marks, state, Instant::now(), Container::Stash).iter().map(|(column, _)| *column).collect();
        columns.sort();
        columns
    }

    #[test]
    fn a_tab_priced_in_parts_gets_all_its_prices() {
        let (state, now) = (state(&["A", "B", "C", "D"]), Instant::now());
        let mut marks = Marks::default();
        store(&mut marks, 0, 1);
        store(&mut marks, 1, 2);
        marks.on_click(Target::Tabs, false, now);
        // Back again, but this is a waystone it does not know yet.
        store(&mut marks, 2, 3);
        assert_eq!(stored(&mut marks, &state), [2]);
        store(&mut marks, 0, 1);
        assert_eq!(stored(&mut marks, &state), [0, 1, 2]);
        marks.on_keys(ESCAPE);
        store(&mut marks, 2, 3);
        assert_eq!(stored(&mut marks, &state), [0, 1, 2]);

        // What was clicked before the tab was recognised has probably changed.
        marks.on_click(Target::Tabs, false, now);
        marks.on_click(Target::Cell(Container::Stash, (0, 0)), false, now);
        store(&mut marks, 3, 4);
        store(&mut marks, 1, 2);
        assert_eq!(stored(&mut marks, &state), [1, 2, 3]);
        // This was in an unknown tab, perhaps in this one: no price is better than a wrong one.
        marks.on_click(Target::Tabs, false, now);
        marks.on_click(Target::Cell(Container::Stash, (1, 0)), false, now);
        marks.on_click(Target::Tabs, false, now);
        store(&mut marks, 2, 3);
        assert_eq!(stored(&mut marks, &state), [2, 3]);
        // While the stash seems to be closed, a click may be a step, but not one with Ctrl.
        marks.on_keys(WALK);
        marks.on_click(Target::Cell(Container::Stash, (2, 0)), false, now);
        marks.on_click(Target::Cell(Container::Stash, (3, 0)), true, now);
        marks.on_keys(ESCAPE);
        store(&mut marks, 2, 3);
        assert_eq!(stored(&mut marks, &state), [2]);
    }

    /// The prices of the stash by columns: the number of the entry in each.
    fn entries(marks: &Marks) -> Vec<(i32, u64)> {
        let Stash::Page(page) = marks.stash else { return Vec::new() };
        let mut entries: Vec<_> = marks.marks.iter().filter(|m| m.place == Place::Page(page)).map(|m| (m.cell.0, m.id)).collect();
        entries.sort();
        entries
    }

    #[test]
    fn a_crafted_waystone_never_gets_its_old_price_back() {
        let now = Instant::now();
        let tabs = |marks: &mut Marks| marks.on_click(Target::Tabs, false, now);
        let craft = |marks: &mut Marks, column: i32| marks.on_click(Target::Cell(Container::Stash, (column, 0)), false, now);
        let priced = || {
            let mut marks = Marks::default();
            (0..3).for_each(|i| store(&mut marks, i, i as u64 + 1));
            marks
        };

        // The orb comes from another tab.
        let mut marks = priced();
        tabs(&mut marks);
        craft(&mut marks, 0);
        store(&mut marks, 0, 11);
        assert_eq!(entries(&marks), [(0, 11)]);
        store(&mut marks, 1, 2);
        assert_eq!(entries(&marks), [(0, 11), (1, 2), (2, 3)]);

        // The same, but something new was priced before.
        let mut marks = priced();
        tabs(&mut marks);
        store(&mut marks, 5, 6);
        craft(&mut marks, 0);
        store(&mut marks, 0, 11);
        store(&mut marks, 1, 2);
        assert_eq!(entries(&marks), [(0, 11), (1, 2), (2, 3), (5, 6)]);

        // It was priced again or taken, and the tab was left before it was recognised.
        for leave in [ESCAPE, WALK, ARROW] {
            for again in [true, false] {
                let mut marks = priced();
                marks.on_keys(ESCAPE);
                store(&mut marks, 5, 6);
                craft(&mut marks, 0);
                if again {
                    store(&mut marks, 0, 11);
                }
                marks.on_keys(leave);
                store(&mut marks, 1, 2);
                assert_eq!(entries(&marks), [(1, 2), (2, 3)]);
            }
        }

        // What is taken from another tab does not matter to this one.
        let mut marks = priced();
        tabs(&mut marks);
        (0..3).for_each(|i| store(&mut marks, i, i as u64 + 21));
        craft(&mut marks, 0);
        craft(&mut marks, 2);
        tabs(&mut marks);
        store(&mut marks, 1, 2);
        assert_eq!(entries(&marks), [(0, 1), (1, 2), (2, 3)]);

        // Two of them, with a visit to the orbs between.
        let mut marks = priced();
        for column in 0..2 {
            tabs(&mut marks);
            craft(&mut marks, column);
        }
        store(&mut marks, 2, 3);
        assert_eq!(entries(&marks), [(2, 3)]);

        // The orbs come from the inventory, and nobody has seen the stash open.
        for first in [0, 2] {
            let mut marks = priced();
            marks.on_keys(ESCAPE);
            (0..2).for_each(|column| craft(&mut marks, column));
            for column in [first, 0, 1, 2] {
                store(&mut marks, column, [11, 12, 3][column as usize]);
            }
            assert_eq!(entries(&marks), [(0, 11), (1, 12), (2, 3)], "{first}");
        }

        // These clicks were steps in the world.
        let mut marks = priced();
        marks.on_keys(ESCAPE);
        craft(&mut marks, 1);
        store(&mut marks, 1, 2);
        assert_eq!(entries(&marks), [(0, 1), (1, 2), (2, 3)]);
        for end in [ESCAPE, INVENTORY, WALK] {
            marks.on_keys(ESCAPE);
            craft(&mut marks, 1);
            marks.on_keys(end);
            assert!(marks.doubtful.is_empty());
        }
        craft(&mut marks, 1);
        marks.on_click(Target::World, false, now);
        assert!(marks.doubtful.is_empty());

        // This was the click that opened the stash.
        let mut marks = priced();
        marks.on_keys(ESCAPE);
        craft(&mut marks, 0);
        store(&mut marks, 0, 1);
        tabs(&mut marks);
        store(&mut marks, 0, 21);
        tabs(&mut marks);
        store(&mut marks, 1, 2);
        assert_eq!(entries(&marks), [(0, 1), (1, 2), (2, 3)]);

        // One was taken for a map, and another lies there now.
        let mut marks = priced();
        marks.on_keys(ESCAPE);
        marks.on_click(Target::Cell(Container::Stash, (0, 0)), true, now);
        marks.on_keys(ESCAPE);
        store(&mut marks, 1, 2);
        assert_eq!(entries(&marks), [(1, 2), (2, 3)]);
        store(&mut marks, 0, 11);
        assert_eq!(entries(&marks), [(0, 11), (1, 2), (2, 3)]);
    }

    /// Plays long sessions with three tabs of the stash, in which everything can be noticed.
    #[test]
    fn a_price_never_stands_over_another_waystone() {
        const CELLS: usize = 6;
        let now = Instant::now();
        let mut seed = 1u64;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        };
        let (mut drawn, mut known) = (0, 0);
        for session in 0..2000 {
            let mut marks = Marks::default();
            let mut last_id = 0;
            let mut new_id = || {
                last_id += 1;
                last_id
            };
            let mut tabs = [[None; CELLS]; 3];
            tabs.iter_mut().flat_map(|tab| tab.iter_mut().skip(1)).for_each(|cell| *cell = Some(new_id()));
            let (mut open, mut tab, mut bag, mut priced) = (false, 0, Vec::new(), Vec::new());
            let mut story = Vec::new();
            for _ in 0..60 {
                let column = random(CELLS);
                let cell = Target::Cell(Container::Stash, (column as i32, 0));
                let action = random(if open { 12 } else { 3 });
                story.push((open, tab, column, action));
                match (open, action) {
                    // A step, or the click that opens the stash.
                    (false, 0) => marks.on_click(cell, false, now),
                    (false, _) => open = true,
                    (true, 0) => {
                        open = false;
                        match random(4) {
                            0 => marks.on_click(Target::World, false, now),
                            i => marks.on_keys([ESCAPE, INVENTORY, WALK][i - 1]),
                        }
                    }
                    (true, 1..=2) => {
                        tab = random(3);
                        match random(3) {
                            0 => marks.on_click(Target::Tabs, false, now),
                            1 => marks.on_keys(ARROW),
                            _ => marks.on_wheel(Target::Tabs, false),
                        }
                    }
                    (true, 3) => {
                        bag.extend(tabs[tab][column].take());
                        marks.on_click(cell, true, now);
                    }
                    (true, 4) => {
                        if let (Some(free), Some(id)) = (tabs[tab].iter().position(|c| c.is_none()), bag.pop()) {
                            tabs[tab][free] = Some(id);
                            marks.on_click(Target::Cell(Container::Inventory, (0, 0)), true, now);
                        }
                    }
                    (true, 5) if tabs[tab][column].is_some() => {
                        let id = new_id();
                        tabs[tab][column] = Some(id);
                        let unseen = marks.stash == Stash::Closed;
                        marks.on_click(cell, false, now);
                        // Until this waystone is priced again, nobody can know that it was no step.
                        if unseen {
                            store(&mut marks, column as i32, id);
                            priced.push(id);
                        }
                    }
                    _ => {
                        if let Some(id) = tabs[tab][column] {
                            store(&mut marks, column as i32, id);
                            priced.push(id);
                            known += tabs[tab].iter().flatten().filter(|id| priced.contains(id)).count();
                            drawn += entries(&marks).len();
                        }
                    }
                }
                assert!(open || !marks.is_stash_shown(), "{session}: {story:?}");
                for (column, id) in entries(&marks) {
                    assert_eq!(tabs[tab][column as usize], Some(id), "{session}: {story:?}");
                }
            }
        }
        // Some prices are given up on purpose, but not many.
        assert!(drawn * 3 > known * 2, "{drawn} of {known}");
    }

    #[test]
    fn a_search_shows_no_prices_that_were_hidden() {
        let (state, now) = (state(&["A"]), Instant::now());
        let mut marks = Marks::default();
        put(&mut marks, (3, 0), 1);
        marks.on_keys(ESCAPE);
        marks.on_click(Target::Search, false, now);
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now), []);
    }

    #[test]
    fn a_waystone_removed_from_the_list_can_be_priced_again() {
        let mut state = state(&["A", "B"]);
        let mut marks = Marks::default();
        store(&mut marks, 0, 1);
        store(&mut marks, 1, 2);
        state.remove(1);
        assert_eq!(stored(&mut marks, &state), [1]);
        assert!(state.add("Item Class: Waystones\nRarity: Rare\nA\nWaystone (Tier 15)\n--------\nPack Size: +20%\n"));
        store(&mut marks, 0, state.selected.unwrap());
        assert_eq!(stored(&mut marks, &state), [0, 1], "it is the same tab");
    }

    #[test]
    fn the_stash_opens_and_closes_the_inventory() {
        let (state, now) = (state(&["A", "B"]), Instant::now());
        let mut marks = Marks::default();
        put(&mut marks, (3, 0), 1);
        // Without the stash one may walk with an open inventory.
        for key in [WALK, ARROW] {
            marks.on_keys(key);
            assert_eq!(shown(&mut marks, &state, now).len(), 1);
        }
        marks.on_click(Target::World, false, now);
        assert_eq!(shown(&mut marks, &state, now).len(), 1);
        marks.on_keys(ESCAPE);
        store(&mut marks, 0, 2);
        assert_eq!(shown(&mut marks, &state, now), [(3, false)]);
        // Another tab does not close it, but walking away does.
        marks.on_keys(ARROW);
        assert_eq!(shown(&mut marks, &state, now), [(3, false)]);
        marks.on_keys(WALK);
        assert_eq!(shown(&mut marks, &state, now), []);

        // The only waystone is taken out of the stash, which is still open.
        let mut marks = Marks::default();
        store(&mut marks, 0, 2);
        marks.on_click(Target::Cell(Container::Stash, (0, 0)), true, now);
        assert!(marks.marks.is_empty() && marks.needs_keys());
        marks.on_keys(WALK);
        assert!(!marks.needs_keys());
        put(&mut marks, (3, 0), 1);
        marks.on_keys(WALK);
        assert_eq!(shown(&mut marks, &state, now), [(3, false)]);
    }

    #[test]
    fn what_is_written_does_not_move_the_character() {
        let (state, now) = (state(&["A", "B"]), Instant::now());
        let mut marks = Marks::default();
        put(&mut marks, (3, 0), 1);
        let written = |marks: &mut Marks| [INVENTORY, WALK, ARROW].into_iter().for_each(|key| marks.on_keys(key));
        // The stash was opened, but nothing is priced in it.
        marks.on_click(Target::Search, false, now);
        written(&mut marks);
        assert_eq!(shown(&mut marks, &state, now).len(), 1);
        // No tab of the stash asks for a price, so Enter opens the chat.
        store(&mut marks, 0, 2);
        click(&mut marks, (7, 0), true, now);
        marks.on_keys(ENTER);
        written(&mut marks);
        marks.on_keys(ENTER);
        assert_eq!((shown(&mut marks, &state, now).len(), stored(&mut marks, &state)), (1, vec![0]));
        marks.on_keys(WALK);
        assert_eq!(shown(&mut marks, &state, now), []);

        // A dialog that did not appear is forgotten.
        put(&mut marks, (3, 0), 1);
        click(&mut marks, (7, 0), true, now);
        assert_eq!(shown(&mut marks, &state, now + TAKEN_TIME).len(), 1);
        marks.on_keys(ENTER);
        written(&mut marks);
        assert_eq!(shown(&mut marks, &state, now).len(), 1);
    }

    #[test]
    fn prices_move_when_the_kind_of_the_tab_is_corrected() {
        let (state, now) = (state(&["A", "B", "C"]), Instant::now());
        let normal = layout(FULL_HD, StashTab::Normal, false);
        let point = |cell| {
            let (whole, cell) = (normal.1.whole(), normal.1.place(cell));
            (whole.left + cell.left + cell.width / 2, whole.top + cell.top + cell.height / 2)
        };
        // They were put with the wrong setting. The last place has no cell in it at all.
        let wrong = layout(FULL_HD, StashTab::Waystones, false).0;
        let mut marks = Marks::default();
        for (id, cell) in [(1, (2, 6)), (2, (7, 9))] {
            let (x, y) = point(cell);
            let Target::Cell(container, cell) = wrong.target(x, y) else { panic!("{cell:?}") };
            marks.put(container, cell, (x, y), waystone(id));
        }
        put(&mut marks, (5, 0), 3);
        let tabs = |kind| Tabs { waystones: Tab::new(kind, false), tablets: Tab::new(StashTab::Quad, false), shop: false };
        let find = |tab| Some(Layout::of(FULL_HD, tab));
        marks.change_tabs(tabs(StashTab::Waystones), tabs(StashTab::Normal), find);
        let cells: Vec<_> = marks.marks.iter().map(|m| m.cell).collect();
        assert_eq!(cells, [(2, 6), (7, 9), (5, 0)]);
        marks.change_tabs(tabs(StashTab::Normal), tabs(StashTab::Off), find);
        assert_eq!(shown(&mut marks, &state, now), [(5, false)]);
        assert_eq!(marks.marks.len(), 1);
    }

    #[test]
    fn the_last_of_two_prices_stays_when_their_cells_become_one() {
        let tabs = |kind| Tabs { waystones: Tab::new(kind, false), tablets: Tab::new(StashTab::Off, false), shop: false };
        let quad = layout(FULL_HD, StashTab::Quad, false).0;
        let mut marks = Marks::default();
        // The second waystone has replaced the first one, but the cursor was over another part of it.
        for (id, (x, y)) in [(1, (25, 140)), (2, (60, 140)), (3, (90, 140))] {
            let Target::Cell(container, cell) = quad.target(x, y) else { panic!("{id}") };
            marks.put(container, cell, (x, y), waystone(id));
        }
        assert_eq!(marks.marks.len(), 3);
        marks.change_tabs(tabs(StashTab::Quad), tabs(StashTab::Normal), |tab| Some(Layout::of(FULL_HD, tab)));
        assert_eq!(entries(&marks), [(0, 2), (1, 3)]);
    }

    #[test]
    fn waystones_and_tablets_may_lie_in_different_tabs() {
        let now = Instant::now();
        let tabs = Tabs { waystones: Tab::new(StashTab::Waystones, false), tablets: Tab::new(StashTab::Normal, true), shop: true };
        assert_eq!(tabs, Tabs::of(&Settings { tablet_folder: true, ..Settings::default() }));
        let mut marks = Marks::default();
        let store = |marks: &mut Marks, item: Known, column: i32| {
            marks.open_tab(tabs.holding(item.is_tablet));
            marks.put(Container::Stash, (column, 0), (0, 0), item);
        };
        store(&mut marks, waystone(1), 0);
        store(&mut marks, waystone(2), 1);
        // Nobody has noticed how the tab was changed, but this one cannot hold a tablet.
        store(&mut marks, tablet(3), 1);
        store(&mut marks, tablet(4), 2);
        assert_eq!((marks.tab(), entries(&marks)), (tabs.tablets, vec![(1, 3), (2, 4)]));
        // The cells of one tab have nothing to do with those of the other.
        marks.on_click(Target::Cell(Container::Stash, (1, 0)), false, now);
        assert_eq!(entries(&marks), [(2, 4)]);
        store(&mut marks, waystone(1), 0);
        assert_eq!((marks.tab(), entries(&marks)), (tabs.waystones, vec![(0, 1), (1, 2)]));

        // While it is not known which tab is open, a click may be in either of them.
        marks.on_click(Target::Tabs, false, now);
        marks.on_unknown_click(tabs.tablets, (2, 0), false);
        marks.on_click(Target::Cell(Container::Stash, (0, 0)), false, now);
        store(&mut marks, tablet(5), 5);
        assert_eq!(entries(&marks), [(5, 5)]);
        store(&mut marks, waystone(2), 1);
        assert_eq!(entries(&marks), [(1, 2)]);

        // Both kinds are found to lie in one tab, and then again in two.
        let one = Tabs { tablets: tabs.waystones, ..tabs };
        let find = |tab| Some(Layout::of(FULL_HD, tab));
        marks.marks.iter_mut().for_each(|m| m.point = (100, 400));
        marks.change_tabs(tabs, one, find);
        assert_eq!((marks.marks.len(), marks.pages.clone()), (2, vec![tabs.waystones; 2]));
        marks.change_tabs(one, tabs, find);
        let kept = |marks: &Marks| marks.marks.iter().map(|m| (m.id, marks.tab_of(m.place.page()))).collect::<Vec<_>>();
        assert_eq!(kept(&marks), [(5, tabs.tablets), (2, tabs.waystones)]);
    }

    /// The middle of a cell in this tab.
    fn middle(tab: Tab, cell: Cell) -> (i32, i32) {
        let layout = Layout::of(FULL_HD, tab);
        let grid = layout.grid(Container::Stash).unwrap();
        let (whole, place) = (grid.whole(), grid.place(cell));
        (whole.left + place.left + place.width / 2, whole.top + place.top + place.height / 2)
    }

    fn listed(id: u64) -> Item {
        Item::Known(Known { is_listed: true, ..waystone(id) })
    }

    #[test]
    fn listed_items_get_their_prices_in_the_shop() {
        let (state, now) = (state(&["A", "B", "C", "D", "E"]), Instant::now());
        let tabs = Tabs::of(&Settings::default());
        let mut marks = Marks::default();
        // The first and the last cells, and those that lie in a cell of the waystone tab too.
        let cells = [(0, 0), (1, 3), (1, 4), (1, 7), (11, 11)];
        for (id, cell) in (1..).zip(cells) {
            assert!(marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, cell), listed(id)));
            let layout = Layout::of(FULL_HD, marks.tab());
            let grid = layout.grid(Container::Stash).unwrap();
            let stamps = marks.stamps(&state, Container::Stash, grid);
            assert_eq!(
                stamps.iter().map(|s| s.area).collect::<Vec<_>>(),
                cells[..id as usize].iter().map(|c| grid.place(*c)).collect::<Vec<_>>()
            );
        }
        assert_eq!((marks.tab(), marks.pages.len()), (Tab::SHOP, 1));

        // An item that has no price yet lies beside them. After the shop is closed, it is in the stash.
        let own = middle(tabs.waystones, (3, 3));
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 5)), Item::Known(waystone(1)));
        assert_eq!((marks.tab(), marks.pages.len()), (Tab::SHOP, 1));
        for close in [ESCAPE, INVENTORY, WALK] {
            marks.on_keys(close);
            assert!(!marks.is_stash_shown());
            marks.put_at(FULL_HD, &tabs, own, Item::Known(waystone(1)));
            assert_eq!((marks.tab(), entries(&marks)), (tabs.waystones, vec![(3, 1)]));
            // Both are recognised by one of their items.
            marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 4)), listed(3));
            assert_eq!((marks.tab(), entries(&marks).len()), (Tab::SHOP, 6));
        }
        // Another tab of the shop looks like a change of the tab in the stash.
        marks.on_click(Layout::of(FULL_HD, Tab::SHOP).target(300, 130), false, now);
        assert!(!marks.is_stash_shown() && marks.stash != Stash::Closed);
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 4)), listed(5));
        assert_eq!(entries(&marks), [(1, 5)]);

        // An item in the inventory stays there, and one in a place that is no cell of the shop is
        // in the stash.
        let inventory = *Layout::of(FULL_HD, Tab::SHOP).grid(Container::Inventory).unwrap();
        let (whole, cell) = (inventory.whole(), inventory.place((2, 1)));
        assert!(marks.put_at(FULL_HD, &tabs, (whole.left + cell.left + 9, whole.top + cell.top + 9), listed(2)));
        assert_eq!(marks.marks.last().map(|m| (m.place, m.cell)), Some((Place::Inventory, (2, 1))));
        let normal = Tabs { waystones: Tab::new(StashTab::Normal, false), ..tabs };
        assert!(marks.put_at(FULL_HD, &normal, (40, 130), listed(2)));
        assert_eq!((marks.tab(), entries(&marks)), (normal.waystones, vec![(0, 2)]));
        // Without a price nothing tells that this is not a tab with wrong settings.
        marks.on_keys(ESCAPE);
        assert!(!marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 1)), Item::Known(waystone(4))));
        assert!(marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 1)), Item::Unread));
    }

    /// The items whose prices are shown over the stash now, by their cells, and the tab they are in.
    fn seen(marks: &Marks) -> (Tab, Vec<(u64, Cell)>) {
        let Stash::Page(page) = marks.stash else { return (marks.tab(), Vec::new()) };
        let mut seen: Vec<_> = marks.marks_of(page).map(|m| (m.id, m.cell)).collect();
        seen.sort_unstable();
        (marks.tab_of(page), seen)
    }

    #[test]
    fn prices_in_the_stash_stay_in_its_cells_after_the_shop() {
        let tabs = Tabs::of(&Settings::default());
        let stash = tabs.waystones;
        let unlisted = |id| Item::Known(waystone(id));
        let in_shop = [(1, (0, 0)), (2, (1, 3)), (3, (1, 4))];
        let shop = || {
            let mut marks = Marks::default();
            for (id, cell) in in_shop {
                marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, cell), listed(id));
            }
            assert_eq!(seen(&marks), (Tab::SHOP, in_shop.to_vec()));
            marks
        };
        // What was taken back from the shop still has its price.
        let mut marks = shop();
        marks.on_keys(ESCAPE);
        for (id, item, cell) in [(4, listed(4), (0, 0)), (5, listed(5), (1, 0)), (6, unlisted(6), (6, 5)), (7, listed(7), (2, 2))] {
            marks.put_at(FULL_HD, &tabs, middle(stash, cell), item);
            let (tab, seen) = seen(&marks);
            assert_eq!((tab, seen.last()), (stash, Some(&(id, cell))));
        }
        assert_eq!(seen(&marks).1.len(), 4);

        // Here the cells of both are in the same place, so only the next item tells where the first one is.
        let mut marks = shop();
        marks.on_keys(ESCAPE);
        marks.put_at(FULL_HD, &tabs, middle(stash, (6, 5)), listed(4));
        marks.put_at(FULL_HD, &tabs, middle(stash, (7, 5)), unlisted(5));
        assert_eq!(seen(&marks), (stash, vec![(4, (6, 5)), (5, (7, 5))]));

        // Nobody has noticed how the shop was closed.
        let mut marks = shop();
        marks.put_at(FULL_HD, &tabs, middle(stash, (3, 1)), unlisted(4));
        marks.put_at(FULL_HD, &tabs, middle(stash, (4, 1)), unlisted(5));
        assert_eq!(seen(&marks), (stash, vec![(4, (3, 1)), (5, (4, 1))]));
        // The prices in the shop are still there.
        marks.on_keys(ESCAPE);
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 3)), listed(2));
        assert_eq!(seen(&marks), (Tab::SHOP, in_shop.to_vec()));
        // An item without a price beside them does not lead to the stash.
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (2, 5)), unlisted(6));
        assert_eq!(seen(&marks), (Tab::SHOP, [&in_shop[..], &[(6, (2, 5))]].concat()));
    }

    #[test]
    fn the_shop_asks_for_prices() {
        let (state, now) = (state(&["A", "B"]), Instant::now());
        let tabs = Tabs::of(&Settings::default());
        let mut marks = Marks::default();
        put(&mut marks, (3, 0), 1);
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (0, 0)), listed(2));
        // An item is sent to the shop or put there, or one that is there gets another price. Enter
        // ends all of them, so the next key means what it always does.
        type Ask = fn(&mut Marks, Instant);
        let asks: [Ask; 3] = [
            |m, now| click(m, (7, 0), true, now),
            |m, now| m.on_click(Target::Cell(Container::Stash, (5, 5)), false, now),
            |m, now| m.on_shop_click(Target::Cell(Container::Stash, (0, 0)), now),
        ];
        for ask in asks {
            ask(&mut marks, now);
            marks.on_keys(ENTER);
            assert_eq!((shown(&mut marks, &state, now).len(), entries(&marks)), (1, vec![(0, 2)]));
            marks.on_keys(WALK);
            assert_eq!((shown(&mut marks, &state, now).len(), entries(&marks)), (0, vec![]));
            marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (0, 0)), listed(2));
        }
        // Otherwise it opens the chat, and the letters of the message mean nothing.
        for key in [ENTER, WALK, INVENTORY, ENTER] {
            marks.on_keys(key);
            assert_eq!((shown(&mut marks, &state, now).len(), entries(&marks)), (1, vec![(0, 2)]));
        }
        assert!(!marks.typing);
        // There is nothing beside it but the world.
        marks.on_click(Layout::of(FULL_HD, marks.tab()).target(700, 300), false, now);
        assert_eq!(marks.stash, Stash::Closed);
        marks.on_shop_click(Target::Cell(Container::Stash, (0, 0)), now);
        assert!(marks.dialog.is_none(), "a step in the world");
    }

    #[test]
    fn prices_in_the_shop_do_not_depend_on_the_tabs_of_the_stash() {
        let tabs = Tabs::of(&Settings::default());
        let find = |tab| Some(Layout::of(FULL_HD, tab));
        let all = |marks: &Marks| marks.marks.iter().map(|m| (m.id, marks.tab_of(m.place.page()), m.cell)).collect::<Vec<_>>();
        let mut marks = Marks::default();
        marks.put_at(FULL_HD, &tabs, middle(tabs.waystones, (5, 1)), Item::Known(waystone(1)));
        marks.on_keys(ESCAPE);
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 4)), listed(2));
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 1)), Item::Known(waystone(3)));
        let in_shop = [(2, Tab::SHOP, (1, 4)), (3, Tab::SHOP, (1, 1))];

        // The tab in the stash is corrected while the shop is open.
        let quad = Tabs { waystones: Tab::new(StashTab::Quad, false), ..tabs };
        marks.change_tabs(tabs, quad, find);
        assert_eq!(all(&marks)[1..], in_shop);
        assert_eq!((all(&marks)[0].1, marks.tab(), marks.stash), (quad.waystones, Tab::SHOP, Stash::Page(2)));
        let off = Tabs { waystones: Tab::new(StashTab::Off, false), tablets: Tab::new(StashTab::Off, false), shop: true };
        marks.change_tabs(quad, off, find);
        assert_eq!((all(&marks), marks.tab(), marks.stash), (in_shop.to_vec(), Tab::SHOP, Stash::Page(1)));

        // It turns out that the player sells from the stash, and then that this was wrong.
        let stash = Tabs { shop: false, waystones: Tab::new(StashTab::Normal, false), ..off };
        marks.change_tabs(off, stash, find);
        assert_eq!(all(&marks), [(2, stash.waystones, (1, 5)), (3, stash.waystones, (1, 2))]);
        assert_eq!((marks.tab(), marks.stash), (stash.waystones, Stash::Page(1)));
        marks.put_at(FULL_HD, &stash, middle(stash.waystones, (4, 4)), listed(4));
        assert_eq!(marks.tab(), stash.waystones);
        // The first row of that tab is above the cells of the shop, but the player wants no prices in it.
        assert!(Marks::default().put_at(FULL_HD, &off, middle(stash.waystones, (3, 0)), listed(5)));
        marks.change_tabs(stash, off, find);
        assert_eq!(all(&marks).iter().map(|m| m.1).collect::<Vec<_>>(), [Tab::SHOP; 2]);
    }

    #[test]
    fn every_price_follows_the_tab_of_its_own_kind() {
        let tab = Tab::new;
        let normal = tab(StashTab::Normal, false);
        let both = Tabs { waystones: normal, tablets: normal, shop: true };
        let layout = |tab| Layout::of(FULL_HD, tab);
        let find = |tab| Some(layout(tab));
        let priced = |items: &[(Known, Cell)]| {
            let mut marks = Marks::default();
            marks.open_tab(normal);
            for (item, cell) in items {
                let layout = layout(normal);
                let grid = layout.grid(Container::Stash).unwrap();
                let (whole, place) = (grid.whole(), grid.place(*cell));
                marks.put(Container::Stash, *cell, (whole.left + place.left + 20, whole.top + place.top + 20), *item);
            }
            marks
        };
        let ids = |marks: &Marks| marks.marks.iter().map(|m| (m.id, m.cell)).collect::<Vec<_>>();

        // Only the tab of the waystones is corrected, and there are no tablets at all.
        let mut marks = priced(&[(waystone(1), (0, 1)), (waystone(2), (3, 4))]);
        marks.change_tabs(both, Tabs { waystones: tab(StashTab::Normal, true), ..both }, find);
        assert_eq!(ids(&marks), [(1, (0, 0)), (2, (3, 3))]);
        assert_eq!((marks.pages.clone(), marks.stash), (vec![tab(StashTab::Normal, true)], Stash::Page(1)));
        // The same with tablets only: it is their tab that is open.
        let mut marks = priced(&[(tablet(1), (0, 1))]);
        marks.change_tabs(both, Tabs { waystones: tab(StashTab::Quad, false), ..both }, find);
        assert_eq!((ids(&marks), marks.tab(), marks.stash), (vec![(1, (0, 1))], normal, Stash::Page(1)));

        // The tablets of the same page go to a page of their own, and the waystones stay as they
        // are, even if the game has another size now.
        let mut marks = priced(&[(waystone(1), (0, 1)), (tablet(2), (1, 1)), (waystone(3), (2, 1))]);
        let quad = Tabs { tablets: tab(StashTab::Quad, false), ..both };
        marks.change_tabs(both, quad, |tab| Some(Layout::of(Area { width: 2560, height: 1440, ..FULL_HD }, tab)));
        assert_eq!((marks.pages.clone(), marks.marks[0].cell, marks.marks[2].cell), (vec![normal, quad.tablets], (0, 1), (2, 1)));
        assert!(marks.marks[0].place == marks.marks[2].place && marks.marks[0].place != marks.marks[1].place);
        assert_eq!(marks.stash, Stash::Unknown, "either of them may be open");

        // One of the tabs is not followed any more, but the stash is still open.
        let mut marks = priced(&[(waystone(1), (0, 1))]);
        marks.change_tabs(both, Tabs { tablets: tab(StashTab::Off, false), ..both }, find);
        assert_eq!((marks.stash, marks.tab(), marks.marks.len()), (Stash::Page(1), normal, 1));
        marks.change_tabs(Tabs { tablets: tab(StashTab::Off, false), ..both }, both, find);
        marks.change_tabs(both, Tabs { waystones: tab(StashTab::Off, false), ..both }, find);
        assert_eq!((marks.stash, marks.tab(), marks.marks.len()), (Stash::Unknown, normal, 0));
        let off = Tabs { waystones: tab(StashTab::Off, false), tablets: tab(StashTab::Off, false), ..both };
        marks.change_tabs(both, off, find);
        assert_eq!(marks.stash, Stash::Closed);
    }

    #[test]
    fn items_that_read_the_same_do_not_tell_which_tab_is_open() {
        let (plain, now) = (Known { is_distinct: false, ..tablet(1) }, Instant::now());
        let mut marks = Marks::default();
        let put = |marks: &mut Marks, item: Known, column: i32| marks.put(Container::Stash, (column, 0), (0, 0), item);
        put(&mut marks, plain, 0);
        put(&mut marks, tablet(2), 1);
        put(&mut marks, plain, 0);
        assert_eq!(entries(&marks), [(0, 1), (1, 2)]);
        // Another tab has the same tablet in the same cell.
        marks.on_click(Target::Tabs, false, now);
        put(&mut marks, plain, 0);
        assert_eq!(entries(&marks), [(0, 1)]);
        put(&mut marks, tablet(3), 1);
        assert_eq!(entries(&marks), [(0, 1), (1, 3)]);
        // This one there is only once.
        marks.on_click(Target::Tabs, false, now);
        put(&mut marks, tablet(2), 1);
        assert_eq!(entries(&marks), [(0, 1), (1, 2)]);

        let mut state = State::default();
        for (rarity, name, distinct) in [("Normal", "", false), ("Magic", "Teeming ", true), ("Unique", "Visions of Paradise\n", false)] {
            let base = if rarity == "Unique" { "Ritual Tablet" } else { "Breach Tablet" };
            assert!(state.add(&format!("Item Class: Tablet\nRarity: {rarity}\n{name}{base}\n--------\n10 uses remaining\n")));
            let known = Known::of(&state.entries[0]);
            assert_eq!((known.is_tablet, known.is_distinct), (true, distinct), "{rarity}");
        }
    }
}
