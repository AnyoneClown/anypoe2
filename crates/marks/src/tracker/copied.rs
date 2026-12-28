//! What a copied item changes: it tells where it lies, and so which tab of the stash or shop is open.

use super::{Marks, Placed, Stash};
use crate::board::{Mark, Place};
use crate::layout::{Area, Cell, Container, Layout, Spot, Tab, Tabs, Target};
use crate::window::Copied;
use crate::{Item, Known};
use item::Class;

impl Marks {
    /// Something that is kept in this tab was copied in the stash, so this tab is open.
    pub fn open_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.lose_page(); // it has changed unnoticed
            self.tab = tab;
        }
    }

    /// The same as `put_at`, and whether the price of the item was over that point already.
    pub fn answer_at(&mut self, game: Area, tabs: &Tabs, point: (i32, i32), item: Item) -> (bool, Placed) {
        let was_shown = matches!(item, Item::Known(known) if self.shows(game, point, known.id));
        let placed = self.put_at(game, tabs, point, item);
        self.stay_shut();
        (was_shown, placed)
    }

    /// Something was copied at this point of the screen.
    pub(super) fn put_at(&mut self, game: Area, tabs: &Tabs, point: (i32, i32), item: Item) -> Placed {
        self.lay(game, tabs, point, item, true)
    }

    /// The same while the cursor goes over the items with the hotkey held, so the player has aimed at none of them.
    pub fn sweep_at(&mut self, game: Area, tabs: &Tabs, point: (i32, i32), item: Item) -> Placed {
        let placed = self.lay(game, tabs, point, item, false);
        self.stay_shut();
        placed
    }

    /// The item was there when the key was pressed. If the player has closed everything since then, its price is only kept.
    fn stay_shut(&mut self) {
        if self.shut == Some(true) {
            self.close_all();
        }
    }

    fn lay(&mut self, game: Area, tabs: &Tabs, point: (i32, i32), item: Item, is_aimed: bool) -> Placed {
        let target = |tab| Layout::of(game, tab).target(point.0, point.1);
        let without_price = |marks: &mut Self| {
            if let Target::Cell(container, cell) = target(marks.tab) {
                marks.put_other(container, cell);
            }
            marks.put_other_loose(game, point);
            Placed::Nowhere
        };
        let known = match item {
            Item::Known(known) if known.class != Class::Gear => known,
            // What is worn or held has a popup instead.
            Item::Known(_) | Item::Other => return without_price(self),
            Item::Unread => return Placed::Nowhere,
        };
        let spot = Spot { point, game };
        let own = tabs.holding(known.class);
        let in_stash = target(own);
        if let Target::Cell(Container::Inventory, cell) = in_stash {
            self.put_at_spot(Container::Inventory, cell, spot, known);
            return Placed::Over;
        }
        if known.class == Class::Good {
            return self.put_loose(game, tabs, point, known, is_aimed);
        }
        let miss = |tab| Layout::of(game, tab).grid(Container::Stash).and_then(|grid| grid.miss(point.0, point.1));
        let (shop, stash) = (if tabs.shop { miss(Tab::SHOP) } else { None }, miss(own));
        // Without a price, an item is only in the shop if that is open already.
        let maybe_shop = known.is_listed || (self.tab.in_shop && self.stash != Stash::Closed);
        if stash.is_none() && (shop.is_none() || !maybe_shop) {
            // In the stash the price stands beside the cursor.
            if known.class == Class::Piece {
                return without_price(self);
            }
            return if in_stash == Target::Tabs { Placed::WrongTab } else { Placed::Nowhere };
        }
        let copied = Copied::new(spot, known, shop, stash, is_aimed);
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
        for Copied { spot, item, .. } in found {
            let tab = if in_shop { Tab::SHOP } else { tabs.holding(item.class) };
            placed = Placed::Nowhere;
            if let Target::Cell(Container::Stash, cell) = Layout::of(game, tab).target_of(spot) {
                let stacks = self.take_stacks_beside(game, tab);
                self.open_tab(tab);
                self.put_at_spot(Container::Stash, cell, spot, item);
                self.put_stacks_beside(stacks, game, tabs);
                placed = Placed::Over;
            }
        }
        placed
    }

    /// These items do not lie in the shop, or in the stash, where they were put. Those that have left it
    /// since then do not come back, and the last one has not been put anywhere yet.
    fn take_back(&mut self, copied: &mut Vec<Copied>, from_shop: bool) {
        let last = copied.pop();
        copied.retain(|c| self.board.take_back(c.item.id, c.spot, from_shop));
        copied.extend(last);
    }

    /// An item was copied in this cell, so what it lies in is certainly open. The stash opens the
    /// inventory too.
    pub fn put(&mut self, container: Container, cell: Cell, point: (i32, i32), item: Known) {
        self.put_at_spot(container, cell, Spot { point, game: self.game }, item);
    }

    fn put_at_spot(&mut self, container: Container, cell: Cell, spot: Spot, item: Known) {
        if !self.needs_keys() {
            // The keys were not followed until now.
            (self.typing, self.dialog) = (false, None);
            self.doubtful.clear();
        }
        let place = match container {
            Container::Inventory => Place::Inventory,
            Container::Stash => {
                let page = self.find_page(cell, item);
                if self.stash != Stash::Page(page) {
                    self.loose.clear(); // they were in another tab
                }
                self.stash = Stash::Page(page);
                Place::Page(page)
            }
        };
        self.board.put(Mark { place, cell, item, removed: false, spot });
        if place == Place::Inventory && self.taken.is_some_and(|(c, _)| c == cell) {
            self.taken = None;
        }
        self.hidden = false;
        self.prove_open();
    }

    /// The page of the open tab that has this item in this cell. Another item there tells that the tab
    /// has changed unnoticed: an item does not leave the stash without a click.
    fn find_page(&mut self, cell: Cell, item: Known) -> u32 {
        let shown = self.stash.page();
        // What lies in the cell now tells whether that click was a step.
        let count = self.doubtful.len();
        self.doubtful.retain(|(t, c, _)| (*t, *c) != (self.tab, cell));
        let doubtful = self.doubtful.len() < count;
        self.settle_doubts();
        let Some(known) = self.board.recognise(self.tab, shown, cell, item) else {
            if doubtful {
                self.board.remove_from_tab(self.tab, cell);
            }
            return shown.filter(|page| self.board.is_free(*page, cell)).unwrap_or_else(|| self.board.new_page(self.tab));
        };
        if let Some(shown) = shown.filter(|shown| *shown != known) {
            if self.board.join(shown, known) {
                self.stash = Stash::Page(known); // it was this one all the time, and so the stacks in it stay
            }
        }
        known
    }

    /// Something else lies in this cell.
    pub(super) fn put_other(&mut self, container: Container, cell: Cell) {
        match (container, self.stash) {
            (Container::Inventory, _) => self.board.remove(Place::Inventory, cell),
            (Container::Stash, Stash::Page(page)) if self.board.has(Place::Page(page), cell) || self.shelf.has(page, cell) => {
                self.change_tab();
            }
            _ => {}
        }
    }
}
