//! What keys and clicks change: they open and close the inventory and the stash, and take items away.

use super::{Marks, Pressed, Stash};
use crate::board::Place;
use crate::layout::{Cell, Container, Tab, Target};
use item::Class;
use std::time::Instant;

impl Marks {
    pub fn on_keys(&mut self, pressed: Pressed) {
        if pressed.escape {
            self.close_all();
        } else if pressed.enter {
            // It confirms a price, or opens the chat and sends the message.
            let dialog = self.dialog.take();
            if let (Some(_), Some(cell)) = (dialog, self.shelf.asked.take()) {
                self.shelf.finish(self.stash.page(), cell);
            }
            self.typing = !self.typing && dialog.is_none();
        } else if pressed.search && self.may_search() {
            self.typing = true;
        } else if self.typing {
            // Everything else belongs to the text.
        } else if pressed.close {
            self.close_all();
        } else if pressed.inventory {
            self.shut = self.shut.map(|shut| !shut);
            self.close_stash();
            if self.open {
                self.open = false;
            } else {
                self.prove_open();
            }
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
                if !ctrl && self.tab.in_shop && self.stash != Stash::Closed {
                    // An item is put there, or this is a click in the dialog, which still asks about the same item.
                    self.dialog = Some(now);
                }
            }
            Target::Search => self.typing = self.may_search(),
            // While it is closed, this is a step in the world.
            Target::Cross if self.open => self.close_inventory(),
            Target::Cross => {}
            Target::Tabs => self.change_tab(),
            Target::World => self.leave_stash(),
            Target::Nothing => {}
        }
    }

    /// The hotkey copies something now. What it is comes a moment later.
    pub fn on_press(&mut self) {
        self.shut = Some(false);
    }

    /// The search field is that of the stash. In a map there is none, so a click there is a step, and Ctrl+F is a skill.
    fn may_search(&self) -> bool {
        !self.in_map || self.stash != Stash::Closed
    }

    /// A right click on an item in the shop asks for its price.
    pub fn on_shop_click(&mut self, target: Target, now: Instant) {
        let Target::Cell(Container::Stash, cell) = target else { return };
        if self.tab.in_shop && self.stash != Stash::Closed {
            (self.dialog, self.shelf.asked) = (Some(now), Some(cell));
        }
    }

    /// It uses a stack of currency. While the inventory is closed, it is only a usual button for a skill.
    pub fn on_right_click(&mut self, target: Target, now: Instant) {
        if let (Target::Cell(Container::Inventory, cell), true) = (target, self.open) {
            self.board.marks.retain(|m| (m.place, m.cell) != (Place::Inventory, cell) || m.item.class != Class::Good);
        }
        self.on_shop_click(target, now);
    }

    /// After a click with Ctrl of somebody who sells only in the shop: a tab of the stash asks for no price, so that
    /// of the item is not needed any more.
    pub fn on_stored(&mut self, target: Target) {
        let Target::Cell(Container::Inventory, cell) = target else { return };
        if self.is_stash_shown() && !self.tab.in_shop && self.taken.is_some_and(|(taken, _)| taken == cell) {
            self.forget_taken();
        }
    }

    /// The wheel over the names of the tabs, or with Ctrl anywhere, opens another tab.
    pub fn on_wheel(&mut self, target: Target, ctrl: bool) {
        if ctrl || target == Target::Tabs {
            self.change_tab();
        }
    }

    pub(super) fn change_tab(&mut self) {
        self.trail.clear();
        self.lose_page();
    }

    pub(super) fn lose_page(&mut self) {
        self.loose.clear();
        if self.stash != Stash::Closed {
            self.stash = Stash::Unknown;
        }
    }

    /// Nothing is open any more: not the inventory, not the stash and not the price dialog.
    pub(super) fn close_all(&mut self) {
        self.typing = false;
        self.close_inventory();
        self.forget_taken();
    }

    /// The stash does not stay open without it.
    fn close_inventory(&mut self) {
        self.open = false;
        self.shut = self.shut.map(|_| true);
        self.close_stash();
    }

    fn close_stash(&mut self) {
        self.loose.clear();
        self.doubtful.clear();
        self.trail.clear();
        (self.stash, self.dialog, self.shelf.asked) = (Stash::Closed, None, None);
    }

    /// The game closes the stash when the character walks away, and the inventory with it.
    fn leave_stash(&mut self) {
        self.doubtful.clear();
        if self.stash != Stash::Closed {
            self.close_inventory();
        }
    }

    /// The item is taken, goes to the inventory, or is changed by the orb in the hand.
    fn on_stash_click(&mut self, cell: Cell, ctrl: bool) {
        if self.tab.in_shop && self.stash != Stash::Closed {
            self.shelf.finish(self.stash.page(), cell);
        }
        match self.stash {
            Stash::Page(page) => self.board.remove_from_page(page, cell),
            Stash::Goods => {}
            _ => self.on_unknown_click(self.tab, cell, ctrl),
        }
    }

    /// A click in a cell of the stash that may show this tab, or another one, or be closed.
    pub fn on_unknown_click(&mut self, tab: Tab, cell: Cell, ctrl: bool) {
        match self.stash {
            Stash::Page(_) | Stash::Goods => {}
            // This may be a step in the world.
            // A held key clicks many times in the same cell, and once is enough to know.
            Stash::Closed if !ctrl && self.doubtful.contains(&(tab, cell)) => {}
            Stash::Closed if !ctrl => self.doubtful.push((tab, cell)),
            // Nobody knows in which tab this was, and no price is better than a wrong one.
            _ => self.board.remove_from_tab(tab, cell),
        }
    }

    /// A left click takes the item, and one with Ctrl sends it to the stash.
    fn on_inventory_click(&mut self, cell: Cell, ctrl: bool, now: Instant) {
        // Nobody buys in a map and nothing is stored there, so this is a step or a skill.
        if self.in_map && !self.open {
            return;
        }
        // A plain click does not end the dialog: this is how the currency is chosen in it. A tab of
        // the stash asks for no price, and one of the shop does.
        if ctrl && (self.tab.in_shop || !self.is_stash_shown()) {
            self.dialog = Some(now);
            self.shelf.asked = None;
        }
        if ctrl {
            self.on_sent_to_stash(cell);
        }
        if !self.board.has(Place::Inventory, cell) {
            return;
        }
        // The stash and the merchants open the inventory without a key.
        if ctrl {
            self.prove_open();
        }
        if self.open && !self.hidden {
            if self.taken.is_none_or(|(c, _)| c != cell) {
                self.forget_taken();
                self.taken = Some((cell, now));
            }
        } else if self.open {
            self.board.remove(Place::Inventory, cell);
        }
    }
}
