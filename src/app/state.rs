//! The list of items and everything that can be done with it.

use super::entry::{count, Entry, Status};
use crate::item::{self, Limits};
use crate::net::Network;
use crate::settings::Settings;
use crate::trade::Rates;
use std::cmp::Reverse;
use std::time::Instant;

/// A message in the footer that disappears by itself.
#[derive(Clone)]
pub struct Notice {
    pub text: String,
    pub at: Instant,
}

impl Notice {
    fn new(text: String) -> Option<Self> {
        Some(Self { text, at: Instant::now() })
    }
}

/// What has become of a text copied in the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Added {
    pub id: u64,
    pub before: Before,
}

/// What was known about the item until then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Before {
    /// It was not in the list.
    New,
    /// It was being priced for the first time, or its answer had only just come.
    Waiting,
    /// It had a price, or a reason why there is none.
    Answered,
}

#[derive(Default)]
pub struct State {
    /// Newest first. The list shows them in another order; see `shown`.
    pub entries: Vec<Entry>,
    /// The rows from top to bottom. Only the player moves them: an answer of trade never does. Removed
    /// items keep their places for as long as they can be brought back.
    order: Vec<u64>,
    /// The item the details are about: the one picked or added last. It may have been removed since.
    pub selected: Option<u64>,
    /// Grows whenever the player picks or adds an item: only then the list may scroll to it.
    pub picks: u64,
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
    /// The same about what the last Clear or Remove took away. While it is there, that can be undone.
    pub removal: Option<Notice>,
    /// What does not work right now; shown until it is fixed.
    pub game_problem: Option<String>,
    pub hotkey_problem: Option<String>,
    pub trade_problem: Option<String>,
    pub game_found: bool,
    removed: Vec<Entry>,
    next_id: u64,
}

impl State {
    pub fn notify(&mut self, text: impl Into<String>) {
        self.notice = Notice::new(text.into());
    }

    /// There always is one, unless the list is empty.
    pub fn selected(&self) -> Option<&Entry> {
        self.find(self.selected?)
    }

    /// Selects an item and brings it into sight.
    pub fn pick(&mut self, id: u64) {
        self.selected = Some(id);
        self.picks += 1;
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

    /// The items in the order the list shows them: what is added comes on top, and nothing else moves.
    pub fn shown(&self) -> Vec<&Entry> {
        self.order.iter().filter_map(|id| self.find(*id)).collect()
    }

    /// Puts every kind together, the dearest first: the waystones by tier, then the tablets by name.
    /// What is added afterwards comes on top again.
    pub fn arrange(&mut self) {
        let rank = |e: &Entry| {
            // A tier is a number to go down from, and a type is just a name.
            let kind = (Reverse(e.item.waystone().map_or(0, |w| w.tier)), e.item.group());
            // Those that are still being priced come first, and those that cannot be priced last.
            let answer = match e.price_ex() {
                None if e.is_queued() => 0,
                Some(_) => 1,
                None => 2,
            };
            (kind, answer)
        };
        let price = |e: &Entry| e.price_ex().unwrap_or(0.0);
        let mut all: Vec<&Entry> = self.entries.iter().chain(&self.removed).collect();
        all.sort_by(|a, b| rank(a).cmp(&rank(b)).then(price(b).total_cmp(&price(a))).then(b.id.cmp(&a.id)));
        self.order = all.into_iter().map(|e| e.id).collect();
    }

    /// Adds an item and selects it. The same item is not added twice, but its price is refreshed
    /// if it is no longer current. `None`: the text is neither a waystone nor a tablet.
    pub fn take(&mut self, text: &str) -> Option<Added> {
        let item = item::parse(text)?;
        let known = self.entries.iter_mut().find(|e| e.item.identity == item.identity);
        let added = if let Some(known) = known {
            let added = Added { id: known.id, before: if known.is_answer_seen() { Before::Answered } else { Before::Waiting } };
            known.item = item; // the price note may have changed
            known.check_conditions(&self.settings);
            if known.needs_search() {
                known.queue();
            }
            added
        } else {
            self.next_id += 1;
            self.entries.insert(0, Entry::new(self.next_id, item));
            self.order.insert(0, self.next_id);
            Added { id: self.next_id, before: Before::New }
        };
        self.pick(added.id);
        Some(added)
    }

    /// The same for those who only need to know whether it was a waystone or a tablet.
    pub fn add(&mut self, text: &str) -> bool {
        self.take(text).is_some()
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
        if self.selected == Some(id) {
            // The next item in the list, or the previous one at its end.
            let shown = self.shown();
            let place = shown.iter().position(|e| e.id == id).unwrap_or(0);
            let neighbour = shown.get(place + 1).or(place.checked_sub(1).and_then(|i| shown.get(i)));
            self.selected = neighbour.map(|e| e.id);
        }
        let entry = self.entries.remove(index);
        self.removal = Notice::new(format!("Removed {}", entry.item.title()));
        self.removed = vec![entry];
        self.free_places();
    }

    pub fn clear(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        self.removed = std::mem::take(&mut self.entries);
        self.removal = Notice::new(format!("Cleared {}", count(&self.removed)));
        self.free_places();
    }

    /// Brings back what the last `remove` or `clear` took away, everything to its own place.
    pub fn undo(&mut self) {
        self.removal = None;
        for mut entry in std::mem::take(&mut self.removed) {
            if self.entries.iter().any(|e| e.item.identity == entry.item.identity) {
                continue; // added again in the meantime
            }
            if entry.is_queued() {
                entry.queue();
            }
            self.entries.push(entry);
        }
        self.entries.sort_by_key(|e| Reverse(e.id)); // newest first
        self.free_places();
        if self.selected().is_none() {
            self.selected = self.shown().first().map(|e| e.id);
        }
    }

    /// Too late to undo.
    pub fn forget_removed(&mut self) {
        self.removal = None;
        self.removed.clear();
        self.free_places();
    }

    /// An item that cannot come back needs no place in the list.
    fn free_places(&mut self) {
        let order = std::mem::take(&mut self.order);
        self.order = order.into_iter().filter(|id| self.remembers(*id)).collect();
    }

    /// No price can be found right now, and it is not because of the limits of trade.
    pub fn is_stuck(&self) -> bool {
        self.trade_problem.is_some() || self.network.problem().is_some()
    }

    /// The item is in the list or can still be brought back.
    pub fn remembers(&self, id: u64) -> bool {
        [&self.entries, &self.removed].into_iter().any(|entries| place(entries, id).is_some())
    }

    /// How many of the items are priced and what they are worth together, in Exalted Orbs.
    pub fn total(&self) -> (usize, f64) {
        self.entries.iter().filter_map(Entry::price_ex).fold((0, 0.0), |(n, sum), ex| (n + 1, sum + ex))
    }
}

/// Where the entry with this number is. The newest one, with the largest number, is always first.
fn place(entries: &[Entry], id: u64) -> Option<usize> {
    entries.binary_search_by(|e| id.cmp(&e.id)).ok()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::pricing::testing::priced;
    use std::time::Duration;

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

    fn rows(s: &State) -> Vec<&str> {
        s.shown().iter().map(|e| e.item.name.as_str()).collect()
    }

    /// Trade has answered.
    fn price(s: &mut State, id: u64, ex: impl Into<Option<f64>>) {
        let settings = s.settings.clone();
        let entry = s.find_mut(id).unwrap();
        let (result, conditions) = priced(&entry.item, ex.into(), &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
    }

    #[test]
    fn a_second_press_is_told_from_the_first() {
        let mut s = State::default();
        assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::New }));
        assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Waiting }), "it is still being priced");
        s.entries[0].status = Status::Failed("trade answered 400".into());
        assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Answered }));
        assert!(s.entries[0].is_queued(), "and it is tried again");
        for answer in [None, Some(3.0)] {
            s.entries[0].queue();
            price(&mut s, 1, answer);
            assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Waiting }), "nobody has seen the answer yet");
            s.entries[0].answered_at = Instant::now().checked_sub(Duration::from_secs(1));
            assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Answered }));
        }
        s.reprice();
        s.entries[0].queue();
        assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Answered }), "the old price is still there");
        assert_eq!(s.take("not a waystone"), None);
        assert_eq!((s.picks, s.selected), (8, Some(1)));
    }

    #[test]
    fn removed_stones_can_be_brought_back() {
        let mut s = State::default();
        for name in ["A", "B", "C"] {
            s.add(&text(name));
        }
        s.pick(2);
        s.remove(2);
        assert_eq!((rows(&s), s.selected), (vec!["C", "A"], Some(1)));
        s.undo();
        assert_eq!((rows(&s), s.selected), (vec!["C", "B", "A"], Some(1)));
        s.remove(1);
        assert_eq!((rows(&s), s.selected), (vec!["C", "B"], Some(2))); // there is no next one
        s.undo();

        s.clear();
        assert!(s.entries.is_empty() && s.selected().is_none());
        s.undo();
        assert_eq!((rows(&s), s.selected), (vec!["C", "B", "A"], Some(2)), "as if nothing had happened");

        s.clear();
        s.add(&text("B"));
        s.undo();
        assert_eq!((rows(&s), s.selected), (vec!["B", "C", "A"], Some(4))); // the B added again is the newest

        s.clear();
        s.add(&text("D"));
        s.undo();
        assert_eq!(rows(&s), ["D", "B", "C", "A"]);

        // Undo is there until its time is over, whatever else has been said in the meantime.
        s.remove(5);
        s.notify("Copied ~price 3 exalted");
        s.undo();
        assert_eq!((rows(&s), s.removal.is_none()), (vec!["D", "B", "C", "A"], true));

        s.clear();
        s.forget_removed();
        s.undo();
        assert!(s.entries.is_empty() && s.order.is_empty() && s.removal.is_none());

        // Something is selected again even if it was the only one.
        s.add(&text("A"));
        s.remove(6);
        assert_eq!(s.selected, None);
        s.undo();
        assert_eq!(s.selected, Some(6));
    }

    fn tablet(base: &str, uses: u32) -> String {
        format!("Item Class: Tablet\nRarity: Normal\n{base}\n--------\nItem Level: 80\n--------\nAdds something to a Map\n{uses} uses remaining\n")
    }

    #[test]
    fn rows_move_only_when_the_player_sorts_them() {
        let ids = |s: &State| s.shown().iter().map(|e| e.id).collect::<Vec<_>>();
        let mut s = State::default();
        let added = [text("A"), tablet("Ritual Tablet", 10), tablet("Breach Tablet", 10), text("B").replace("15", "16"), text("C")];
        for text in &added {
            assert!(s.add(text));
        }
        assert_eq!(ids(&s), [5, 4, 3, 2, 1]);
        for (id, ex) in [(1, 90.0), (3, 500.0), (2, 1.0), (5, 7.0)] {
            price(&mut s, id, ex);
            assert_eq!(ids(&s), [5, 4, 3, 2, 1], "a price has moved a row");
        }
        s.add(&added[0]);
        s.set_rates(Rates::fixed(&[("divine", 200.0), ("chaos", 9.0)]));
        s.apply_settings(Settings { undercut: 10, ..s.settings.clone() });
        assert_eq!(ids(&s), [5, 4, 3, 2, 1], "something else has moved a row");

        s.arrange();
        assert_eq!(ids(&s), [4, 1, 5, 3, 2], "by tier and price, then the tablets by name");
        price(&mut s, 4, 3.0);
        price(&mut s, 5, 900.0);
        s.add(&text("D"));
        assert_eq!(ids(&s), [6, 4, 1, 5, 3, 2], "what is new comes on top, and the rest stays");

        // What was removed before the sorting comes back to its place in the new order.
        s.remove(1);
        s.arrange();
        assert_eq!(ids(&s), [4, 6, 5, 3, 2]);
        s.undo();
        assert_eq!(ids(&s), [4, 6, 5, 1, 3, 2]);
        s.clear();
        assert_eq!(s.removal.unwrap().text, "Cleared 6 items");
    }

    #[test]
    fn a_modifier_left_out_is_not_needed_by_hand_picked_limits_either() {
        let mut s = State::default();
        let mods =
            "--------\n{ Suffix Modifier }\nBreaches in Map have 5% increased Pack Size\n{ Prefix Modifier }\n10% increased Rarity of Items found in Map\n";
        assert!(s.add(&(tablet("Breach Tablet", 10) + mods)));
        let limits = s.entries[0].item.measures();
        let [uses, pack, rarity] = limits[..] else { panic!("{limits:?}") };
        let item = s.entries[0].item.clone();
        s.search_again(1, Some(limits.clone()));
        let mut settings = s.settings.clone();
        settings.toggle_modifier(&item, rarity.0);
        s.apply_settings(settings.clone());
        assert_eq!(s.entries[0].custom, Some(vec![uses, pack]));
        // It is turned on again for this tablet, and another setting does not change that.
        s.search_again(1, Some(limits.clone()));
        s.apply_settings(Settings { undercut: 10, ..settings.clone() });
        assert_eq!(s.entries[0].custom, Some(limits.clone()));

        // Taken back, it has the same limit again.
        let toggle = |s: &mut State| {
            let mut settings = s.settings.clone();
            settings.toggle_modifier(&item, rarity.0);
            s.apply_settings(settings);
        };
        for custom in [limits, vec![rarity]] {
            s.apply_settings(Settings::default());
            s.search_again(1, Some(custom.clone()));
            toggle(&mut s);
            assert_eq!(s.entries[0].custom, (custom.len() > 1).then(|| vec![uses, pack]));
            s.search_again(1, s.entries[0].custom.clone());
            toggle(&mut s);
            assert_eq!(s.entries[0].custom, Some(custom));
        }
    }
}
