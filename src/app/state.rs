//! The list of items and everything that can be done with it.

use super::entry::{count, Entry, Status};
use crate::item::{self, Group, Limits};
use crate::net::Network;
use crate::settings::{Settings, Sort};
use crate::trade::Rates;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::time::Instant;

/// A message in the footer that disappears by itself.
#[derive(Clone)]
pub struct Notice {
    pub text: String,
    pub at: Instant,
    /// The notice is about removed items that can still be brought back.
    pub undo: bool,
}

#[derive(Default)]
pub struct State {
    /// Newest first.
    pub entries: Vec<Entry>,
    /// Only these are in the list; see `group`.
    filter: Option<Group>,
    pub selected: Option<u64>,
    pub settings: Settings,
    pub leagues: Vec<String>,
    pub rates: Option<Rates>,
    /// The addresses requests are sent from, and how much of their limits is used up.
    pub network: Network,
    /// Something in `network` has changed, or all proxies must be checked again.
    pub(super) network_changed: bool,
    pub(super) check_proxies: bool,
    /// An attempt to load the pictures of the currencies has ended, and whether it has brought them all.
    pub(super) icons_answer: Option<bool>,
    /// Until when the queue waits for the trade limit.
    pub waiting_until: Option<Instant>,
    pub notice: Option<Notice>,
    /// What does not work right now; shown until it is fixed.
    pub hotkey_problem: Option<String>,
    pub trade_problem: Option<String>,
    pub game_found: bool,
    /// What the last Clear or Remove took away.
    removed: Vec<Entry>,
    next_id: u64,
}

impl State {
    pub fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice { text: text.into(), at: Instant::now(), undo: false });
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.find(self.selected?)
    }

    pub fn find(&self, id: u64) -> Option<&Entry> {
        Some(&self.entries[place(&self.entries, id)?])
    }

    fn find_mut(&mut self, id: u64) -> Option<&mut Entry> {
        let place = place(&self.entries, id)?;
        Some(&mut self.entries[place])
    }

    pub(super) fn entry(&mut self, id: u64, version: u64) -> Option<&mut Entry> {
        self.find_mut(id).filter(|e| e.version == version)
    }

    /// The groups there are and how many items are in each: the waystones, then the tablets by name.
    pub fn groups(&self) -> BTreeMap<Group, usize> {
        let mut groups = BTreeMap::new();
        for entry in &self.entries {
            *groups.entry(entry.item.group()).or_insert(0) += 1;
        }
        groups
    }

    /// The only group in the list right now, if the player has chosen one. One that has become empty
    /// does not count.
    pub fn group(&self) -> Option<Group> {
        self.filter.filter(|group| self.entries.iter().any(|e| e.item.group() == *group))
    }

    /// Shows only one group, or everything. The selected item, if any, is always among those shown.
    pub fn show_group(&mut self, group: Option<Group>) {
        self.filter = group;
        let shown = self.shown();
        if self.selected.is_some_and(|id| !shown.iter().any(|e| e.id == id)) {
            self.selected = shown.first().map(|e| e.id);
        }
    }

    /// The same items as in `shown`, newest first.
    fn in_group(&self) -> impl Iterator<Item = &Entry> {
        let group = self.group();
        self.entries.iter().filter(move |e| group.is_none_or(|g| e.item.group() == g))
    }

    /// The items in the order the list shows them.
    pub fn shown(&self) -> Vec<&Entry> {
        let mut entries: Vec<&Entry> = self.in_group().collect();
        let place = |e: &Entry| {
            if e.price_ex().is_some() {
                1
            } else if e.is_queued() {
                0
            } else {
                2
            }
        };
        // The items just added stay on top, and those that cannot be priced go to the bottom.
        let by_price =
            |a: &&Entry, b: &&Entry| place(a).cmp(&place(b)).then(b.price_ex().unwrap_or(0.0).total_cmp(&a.price_ex().unwrap_or(0.0)));
        match self.settings.sort {
            Sort::Newest => {}
            Sort::Price => entries.sort_by(by_price),
            Sort::Kind => {
                // A tier is a number to go down from, and a type is just a name.
                let kind = |e: &Entry| (Reverse(e.item.waystone().map_or(0, |w| w.tier)), e.item.group());
                entries.sort_by(|a, b| kind(a).cmp(&kind(b)).then_with(|| by_price(a, b)));
            }
        }
        entries
    }

    /// Adds an item and selects it. The same item is not added twice, but its price is refreshed
    /// if it is no longer current. Returns `false` when the text is neither a waystone nor a tablet.
    pub fn add(&mut self, text: &str) -> bool {
        let Some(item) = item::parse(text) else { return false };
        if self.group() != Some(item.group()) {
            self.filter = None; // or it would not be seen
        }
        if let Some(known) = self.entries.iter_mut().find(|e| e.item.identity == item.identity) {
            known.item = item; // the price note may have changed
            known.check_conditions(&self.settings);
            if known.needs_search() {
                known.queue();
            }
            self.selected = Some(known.id);
            return true;
        }
        self.next_id += 1;
        self.selected = Some(self.next_id);
        self.entries.insert(0, Entry::new(self.next_id, item));
        true
    }

    /// Prices one item again, with search limits chosen by hand if there are any.
    pub fn search_again(&mut self, id: u64, custom: Option<Limits>) {
        if let Some(place) = place(&self.entries, id) {
            let entry = &mut self.entries[place];
            if entry.custom != custom {
                entry.custom = custom;
                entry.left_out.clear();
                entry.check_conditions(&self.settings);
            }
            entry.queue();
        }
    }

    /// Queues the items whose price is old, outdated or was not found.
    pub fn reprice(&mut self) {
        for entry in self.entries.iter_mut().filter(|e| e.needs_search()) {
            entry.queue();
        }
    }

    /// Prices are recalculated at once from the listings already found. New searches are only made
    /// after a change of league; otherwise it is up to the user, because the trade limit is small.
    pub fn apply_settings(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.settings, settings);
        if !self.settings.searches_like(&old) {
            for entry in self.entries.iter_mut().chain(&mut self.removed) {
                entry.follow_settings(&old, &self.settings);
                entry.check_conditions(&self.settings);
            }
        }
        if self.settings.league != old.league {
            self.rates = None;
            for entry in self.entries.iter_mut().chain(&mut self.removed) {
                entry.forget_result();
                entry.queue();
            }
            return;
        }
        self.estimate_again();
    }

    pub(super) fn set_rates(&mut self, rates: Rates) {
        if self.rates.as_ref() == Some(&rates) {
            return;
        }
        if rates.is_complete() && self.rates.as_ref().is_some_and(|old| !old.is_complete()) {
            // Without the rates close listings looked useless, so weaker items were searched for.
            // The close ones are usually still in the cache.
            let loosened = |e: &&mut Entry| e.status == Status::Done && e.result.as_ref().is_some_and(|r| r.stage > 0);
            self.entries.iter_mut().chain(&mut self.removed).filter(loosened).for_each(Entry::queue);
        }
        self.rates = Some(rates);
        self.estimate_again();
    }

    fn estimate_again(&mut self) {
        let rates = self.rates.unwrap_or_default();
        for result in self.entries.iter_mut().chain(&mut self.removed).filter_map(|e| e.result.as_mut()) {
            result.estimate_again(&rates, &self.settings);
        }
    }

    /// Asks the pricing thread to check every proxy and to read the lists again.
    pub fn check_proxies(&mut self) {
        self.check_proxies = true;
    }

    pub fn remove(&mut self, id: u64) {
        let Some(index) = place(&self.entries, id) else { return };
        let was_selected = self.selected == Some(id);
        if was_selected {
            // The next item in the list, or the previous one at its end.
            let shown = self.shown();
            let place = shown.iter().position(|e| e.id == id).unwrap_or(0);
            let neighbour = shown.get(place + 1).or(place.checked_sub(1).and_then(|i| shown.get(i)));
            self.selected = neighbour.map(|e| e.id);
        }
        let entry = self.entries.remove(index);
        if was_selected && self.selected.is_none() {
            self.selected = self.shown().first().map(|e| e.id); // the last one of its group is gone
        }
        let text = format!("Removed {}", entry.item.title());
        self.removed = vec![entry];
        self.notice = Some(Notice { text, at: Instant::now(), undo: true });
    }

    pub fn clear(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        self.removed = std::mem::take(&mut self.entries);
        self.selected = None;
        let text = format!("Cleared {}", count(&self.removed));
        self.notice = Some(Notice { text, at: Instant::now(), undo: true });
    }

    /// Brings back what the last `remove` or `clear` took away.
    pub fn undo(&mut self) {
        self.notice = None;
        for mut entry in std::mem::take(&mut self.removed) {
            if self.entries.iter().any(|e| e.item.identity == entry.item.identity) {
                continue; // added again in the meantime
            }
            if entry.is_queued() {
                entry.queue();
            }
            self.selected.get_or_insert(entry.id);
            self.entries.push(entry);
        }
        self.entries.sort_by_key(|e| Reverse(e.id)); // newest first
        self.show_group(self.filter);
    }

    /// The item is in the list or can still be brought back.
    pub fn remembers(&self, id: u64) -> bool {
        [&self.entries, &self.removed].into_iter().any(|entries| place(entries, id).is_some())
    }

    /// Too late to undo once the notice about it is gone.
    pub fn dismiss_notice(&mut self) {
        self.notice = None;
        self.removed.clear();
    }

    /// How many of the shown items are priced and what they are worth together, in Exalted Orbs.
    pub fn total(&self) -> (usize, f64) {
        self.in_group().filter_map(Entry::price_ex).fold((0, 0.0), |(n, sum), ex| (n + 1, sum + ex))
    }
}

/// Where the entry with this number is. The newest one, with the largest number, is always first.
fn place(entries: &[Entry], id: u64) -> Option<usize> {
    entries.binary_search_by(|e| id.cmp(&e.id)).ok()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn text(name: &str) -> String {
        format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nPack Size: +20%\n")
    }

    fn names(s: &State) -> Vec<&str> {
        s.entries.iter().map(|e| e.item.name.as_str()).collect()
    }

    #[test]
    fn same_stone_is_added_once() {
        let mut s = State::default();
        assert!(s.add(&text("A")) && s.add(&text("B")) && s.add(&text("A")));
        assert_eq!(names(&s), ["B", "A"]);
        assert_eq!(s.selected, Some(1)); // pressing again shows the stone already in the list
        assert!(s.add(&(text("A") + "--------\nNote: ~b/o 3 exalted\n")));
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.entries[1].item.note.as_deref(), Some("~b/o 3 exalted"));
        assert!(!s.add("not a waystone"));
    }

    #[test]
    fn removed_stones_can_be_brought_back() {
        let mut s = State::default();
        for name in ["A", "B", "C"] {
            s.add(&text(name));
        }
        s.selected = Some(2);
        s.remove(2);
        assert_eq!((names(&s), s.selected), (vec!["C", "A"], Some(1)));
        s.undo();
        assert_eq!(names(&s), ["C", "B", "A"]);
        s.remove(1);
        assert_eq!((names(&s), s.selected), (vec!["C", "B"], Some(2))); // there is no next one
        s.undo();

        s.clear();
        assert!(s.entries.is_empty() && s.selected.is_none());
        s.add(&text("B"));
        s.undo();
        assert_eq!(names(&s), ["B", "C", "A"]); // the B added again is the newest

        s.clear();
        s.add(&text("D"));
        s.undo();
        assert_eq!(names(&s), ["D", "B", "C", "A"]);

        s.clear();
        s.dismiss_notice();
        s.undo();
        assert!(s.entries.is_empty());
    }

    fn tablet(base: &str, uses: u32) -> String {
        format!("Item Class: Tablet\nRarity: Normal\n{base}\n--------\nItem Level: 80\n--------\nAdds something to a Map\n{uses} uses remaining\n")
    }

    #[test]
    fn the_list_can_show_one_group() {
        let mut s = State::default();
        for text in [text("A"), tablet("Ritual Tablet", 10), tablet("Breach Tablet", 10), tablet("Breach Tablet", 9)] {
            assert!(s.add(&text));
        }
        let (stones, breach, ritual) = (Group::Waystones, Group::Tablets("Breach Tablet"), Group::Tablets("Ritual Tablet"));
        assert_eq!(s.groups().into_iter().collect::<Vec<_>>(), [(stones, 1), (breach, 2), (ritual, 1)]);
        assert_eq!((count(&s.entries), count(s.shown())), ("4 items".into(), "4 items".into()));
        s.show_group(Some(ritual));
        assert_eq!((count(s.shown()), s.selected, s.group()), ("1 tablet".into(), Some(2), Some(ritual)));
        // What is added is always seen, and what is shown is never nothing.
        s.add(&tablet("Ritual Tablet", 5));
        assert_eq!(s.shown().len(), 2);
        s.add(&tablet("Abyss Tablet", 5));
        assert_eq!((s.group(), s.shown().len()), (None, 6));
        s.show_group(Some(stones));
        assert_eq!((count(s.shown()), s.selected), ("1 waystone".into(), Some(1)));
        s.remove(1);
        assert_eq!((s.group(), s.shown().len(), s.selected), (None, 5, Some(6)));
        s.undo();
        assert_eq!((s.group(), s.shown().len(), s.selected), (Some(stones), 1, Some(1)));
        s.clear();
        s.undo();
        assert_eq!((s.shown().len(), s.selected), (1, Some(1)));

        s.show_group(None);
        s.settings.sort = Sort::Kind;
        let order: Vec<u64> = s.shown().iter().map(|e| e.id).collect();
        assert_eq!(order, [1, 6, 4, 3, 5, 2]);
        s.clear();
        assert_eq!(s.notice.unwrap().text, "Cleared 6 items");
    }

    #[test]
    fn a_group_that_has_become_empty_is_not_chosen_any_more() {
        let mut s = State::default();
        for text in [text("A"), tablet("Ritual Tablet", 10), tablet("Breach Tablet", 10)] {
            assert!(s.add(&text));
        }
        s.show_group(Some(Group::Waystones));
        s.remove(1);
        s.add(&text("B"));
        assert_eq!((s.group(), s.shown().len()), (None, 3));
    }

    #[test]
    fn closed_details_stay_closed() {
        let mut s = State::default();
        for text in [text("A"), text("B"), tablet("Ritual Tablet", 10)] {
            assert!(s.add(&text));
        }
        s.selected = None;
        s.show_group(Some(Group::Waystones));
        s.remove(2);
        s.show_group(None);
        s.remove(1);
        assert_eq!((s.selected, s.entries.len()), (None, 1));
    }

    #[test]
    fn a_modifier_left_out_is_not_needed_by_hand_picked_limits_either() {
        let mut s = State::default();
        let mods =
            "--------\n{ Prefix Modifier }\n20% increased Pack Size in Map\n{ Suffix Modifier }\nMap contains 2 additional Shrines\n";
        assert!(s.add(&(tablet("Breach Tablet", 10) + mods)));
        let limits = s.entries[0].item.measures();
        let [uses, pack, shrines] = limits[..] else { panic!("{limits:?}") };
        s.search_again(1, Some(limits.clone()));
        let mut settings = s.settings.clone();
        settings.toggle_modifier(pack.0);
        s.apply_settings(settings.clone());
        assert_eq!(s.entries[0].custom, Some(vec![uses, shrines]));
        // It is turned on again for this tablet, and another setting does not change that.
        s.search_again(1, Some(limits.clone()));
        s.apply_settings(Settings { undercut: 10, ..settings.clone() });
        assert_eq!(s.entries[0].custom, Some(limits.clone()));

        // Taken back, it has the same limit again.
        let toggle = |s: &mut State| {
            let mut settings = s.settings.clone();
            settings.toggle_modifier(pack.0);
            s.apply_settings(settings);
        };
        for custom in [limits, vec![pack]] {
            s.apply_settings(Settings::default());
            s.search_again(1, Some(custom.clone()));
            toggle(&mut s);
            assert_eq!(s.entries[0].custom, (custom.len() > 1).then(|| vec![uses, shrines]));
            s.search_again(1, s.entries[0].custom.clone());
            toggle(&mut s);
            assert_eq!(s.entries[0].custom, Some(custom));
        }
    }
}
