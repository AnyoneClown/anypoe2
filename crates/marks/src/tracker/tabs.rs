//! What corrected settings change: the prices in the stash move to the cells of other tabs.

use super::{Marks, Stash};
use crate::board::{new_number, Mark, Place};
use crate::layout::{Layout, Tab, Tabs};
use item::Class;
use settings::StashTab;

impl Marks {
    /// The player has corrected what kinds of tabs there are, so the prices in the stash find new
    /// cells. `layout` is `None` when the game is not running.
    pub fn change_tabs(&mut self, old: Tabs, new: Tabs, layout: impl Fn(Tab) -> Option<Layout>) {
        self.doubtful.clear();
        self.trail.clear();
        self.loose.clear();
        self.shelf.close();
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
            _ => new.holding(Class::WITH_TAB.into_iter().find(|class| old.holding(*class) == self.tab).unwrap_or(Class::Tablet)),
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
}
