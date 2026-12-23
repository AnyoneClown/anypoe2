//! Concludes from keys and clicks what is open, and so where the prices have to be shown.

use super::board::{new_number, Board, Mark, Place};
use super::label::{Label, Stamp};
use super::layout::{Area, Cell, Container, Grid, Layout, Tab, Tabs, Target};
use super::window::{Copied, Trail};
use super::{Item, Known};
use crate::app::State;
use crate::item::Class;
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
    /// The last clicked cell of the inventory. Its item has probably left it.
    taken: Option<(Cell, Instant)>,
    /// The inventory is open, as far as is known.
    open: bool,
    stash: Stash,
    /// Which tab was open the last time something was priced in the stash.
    tab: Tab,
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
        !self.board.marks.is_empty() || self.stash != Stash::Closed
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A known tab of the stash is open, so it matters when it changes.
    pub fn is_stash_shown(&self) -> bool {
        self.stash.page().is_some()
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

    /// The same as [`Self::put_at`], and whether the price of the item was over that point already.
    pub fn answer_at(&mut self, game: Area, tabs: &Tabs, point: (i32, i32), item: Item) -> (bool, Placed) {
        let was_shown = matches!(item, Item::Known(known) if self.shows(game, point, known.id));
        (was_shown, self.put_at(game, tabs, point, item))
    }

    /// The price of this item is over this point of the screen now.
    fn shows(&self, game: Area, point: (i32, i32), id: u64) -> bool {
        let Target::Cell(container, cell) = Layout::of(game, self.tab).target(point.0, point.1) else { return false };
        let place = self.visible(container);
        self.board.marks.iter().any(|m| Some(m.place) == place && (m.cell, m.item.id) == (cell, id))
    }

    /// Something was copied at this point of the screen.
    pub fn put_at(&mut self, game: Area, tabs: &Tabs, point: (i32, i32), item: Item) -> Placed {
        let target = |tab| Layout::of(game, tab).target(point.0, point.1);
        let known = match item {
            Item::Known(known) => known,
            Item::Other => {
                if let Target::Cell(container, cell) = target(self.tab) {
                    self.put_other(container, cell);
                }
                return Placed::Nowhere;
            }
            Item::Unread => return Placed::Nowhere,
        };
        let own = tabs.holding(known.class);
        let in_stash = target(own);
        if let Target::Cell(Container::Inventory, cell) = in_stash {
            self.put(Container::Inventory, cell, point, known);
            return Placed::Over;
        }
        let miss = |tab| Layout::of(game, tab).grid(Container::Stash).and_then(|grid| grid.miss(point.0, point.1));
        let (shop, stash) = (if tabs.shop { miss(Tab::SHOP) } else { None }, miss(own));
        // Without a price, an item is only in the shop if that is open already.
        let maybe_shop = known.is_listed || (self.tab.in_shop && self.stash != Stash::Closed);
        if stash.is_none() && (shop.is_none() || !maybe_shop) {
            return if in_stash == Target::Tabs { Placed::WrongTab } else { Placed::Nowhere };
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
        // The last of them is the one that has just been copied.
        let mut placed = Placed::Nowhere;
        for Copied { point, item, .. } in found {
            let tab = if in_shop { Tab::SHOP } else { tabs.holding(item.class) };
            placed = Placed::Nowhere;
            if let Target::Cell(Container::Stash, cell) = Layout::of(game, tab).target(point.0, point.1) {
                self.open_tab(tab);
                self.put(Container::Stash, cell, point, item);
                placed = Placed::Over;
            }
        }
        placed
    }

    /// These items do not lie in the shop, or in the stash, where they were put. Those that have left it
    /// since then do not come back, and the last one has not been put anywhere yet.
    fn take_back(&mut self, copied: &mut Vec<Copied>, from_shop: bool) {
        let last = copied.pop();
        copied.retain(|c| self.board.take_back(c.item.id, c.point, from_shop));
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
        self.board.put(Mark { place, cell, item, removed: false, point });
        if place == Place::Inventory && self.taken.is_some_and(|(c, _)| c == cell) {
            self.taken = None;
        }
        (self.open, self.hidden) = (true, false);
    }

    /// The page of the open tab that has this item in this cell. Another item there tells that the tab
    /// has changed unnoticed: an item does not leave the stash without a click.
    fn find_page(&mut self, cell: Cell, item: Known) -> u32 {
        let shown = self.stash.page();
        // What lies in the cell now tells whether that click was a step.
        let spot = (self.tab, cell);
        let doubtful = self.doubtful.contains(&spot);
        self.doubtful.retain(|s| *s != spot);
        let Some(known) = self.board.recognise(self.tab, shown, cell, item) else {
            if doubtful {
                self.board.remove_from_tab(self.tab, cell);
            }
            return shown.filter(|page| self.board.is_free(*page, cell)).unwrap_or_else(|| self.board.new_page(self.tab));
        };
        if let Some(shown) = shown.filter(|shown| *shown != known) {
            self.board.join(shown, known);
        }
        known
    }

    /// Something else lies in this cell.
    pub fn put_other(&mut self, container: Container, cell: Cell) {
        match (container, self.stash) {
            (Container::Inventory, _) => self.board.remove(Place::Inventory, cell),
            (Container::Stash, Stash::Page(page)) if self.board.has(Place::Page(page), cell) => self.change_tab(),
            _ => {}
        }
    }

    /// The player has corrected what kinds of tabs there are, so the prices in the stash find new
    /// cells. `layout` is `None` when the game is not running.
    pub fn change_tabs(&mut self, old: Tabs, new: Tabs, layout: impl Fn(Tab) -> Option<Layout>) {
        self.doubtful.clear();
        self.trail.clear();
        // The shop stays where it is. What was put in the stash goes there only when the player says
        // that the shop is where listed items lie.
        let home = |mark: &Mark, was: Tab| {
            let in_shop = was.in_shop || (mark.item.is_listed && !old.shop);
            if new.shop && in_shop {
                Tab::SHOP
            } else {
                new.holding(mark.item.class)
            }
        };
        // What is known to lie in the open tab tells which one it is, unless it belongs to two.
        let (first, is_known) = {
            let shown = self.stash.page().map(|page| (Place::Page(page), self.board.tab_of(page)));
            let marks = self.board.marks.iter().filter_map(|m| Some((m, shown.filter(|(place, _)| m.place == *place)?.1)));
            let mut homes = marks.map(|(mark, was)| home(mark, was));
            let first = homes.next();
            (first, first.is_some() && homes.all(|tab| Some(tab) == first))
        };
        let likely = match first {
            Some(tab) if is_known => tab,
            _ if self.tab.in_shop && new.shop => Tab::SHOP,
            _ => new.holding(Class::ALL.into_iter().find(|class| old.holding(*class) == self.tab).unwrap_or(Class::Tablet)),
        };
        let pages = self.board.rearrange(home, layout);
        let mut followed = [likely].into_iter().chain(new.own()).filter(|tab| tab.kind != StashTab::Off);
        self.tab = followed.next().unwrap_or(likely);
        self.stash = match self.stash {
            Stash::Closed => Stash::Closed,
            _ if self.tab.kind == StashTab::Off => Stash::Closed,
            Stash::Page(page) if is_known => new_number(&pages, page, likely).map_or(Stash::Unknown, Stash::Page),
            // Any of the tabs may be open.
            _ => Stash::Unknown,
        };
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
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
            Stash::Page(page) => self.board.remove_from_page(page, cell),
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
            _ => self.board.remove_from_tab(tab, cell),
        }
    }

    /// A left click takes the item, and one with Ctrl sends it to the stash.
    fn on_inventory_click(&mut self, cell: Cell, ctrl: bool, now: Instant) {
        // A plain click does not end the dialog: this is how the currency is chosen in it. A tab of
        // the stash asks for no price, and one of the shop does.
        if ctrl && (self.tab.in_shop || !self.is_stash_shown()) {
            self.dialog = Some(now);
        }
        if !self.board.has(Place::Inventory, cell) {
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
            self.board.remove(Place::Inventory, cell);
        }
    }

    fn forget_taken(&mut self) {
        if let Some((cell, _)) = self.taken.take() {
            self.board.remove(Place::Inventory, cell);
        }
    }

    /// Something here ends by itself after a while, even if nothing happens.
    pub fn is_waiting(&self) -> bool {
        self.taken.is_some() || self.dialog.is_some()
    }

    /// Drops the marks nobody needs any more.
    pub fn tidy(&mut self, state: &State, now: Instant) {
        if self.taken.is_some_and(|(_, at)| now.duration_since(at) >= TAKEN_TIME) {
            self.forget_taken();
        }
        self.dialog = self.dialog.filter(|at| now.duration_since(*at) < TAKEN_TIME);
        self.board.tidy(state);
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
            Some(Stamp { area: grid.place(mark.cell), label: Label::of(entry), taken })
        };
        self.board.marks.iter().filter(|m| Some(m.place) == place).filter_map(stamp).collect()
    }
}

#[cfg(test)]
mod tests;
