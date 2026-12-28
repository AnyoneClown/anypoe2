//! The list of items and everything that can be done with it.

use super::entry::{count, Entry, Status};
use super::maps::Maps;
use super::saved::{self, Snapshot};
use super::shop::{Check, Found, Sale, Shop};
use super::updates::Update;
use super::worker::News;
use item::{self, Limits};
use net::Network;
use settings::{SavedRegex, Settings};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use trade::{unix_now, History, Offer, Rates};

/// A message in the footer that disappears by itself.
#[derive(Clone)]
pub struct Notice {
    pub text: String,
    pub at: Instant,
    /// Something has not worked, or not as the player expects it.
    pub is_warning: bool,
}

impl Notice {
    fn new(text: String) -> Option<Self> {
        Some(Self { text, at: Instant::now(), is_warning: false })
    }
}

/// Something the player must not miss. It stays until it is over or the player has read it, whatever else is said in the
/// meantime. The first one here is the first one that is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trouble {
    SettingsUnsaved,
    ListUnsaved,
    SettingsDamaged,
    ListDamaged,
    /// Some of the saved items could not be read.
    ItemsLost,
    UpdateFailed,
    /// The program has gone on in another league by itself. See `choose_league`. Nothing is lost with that, so the reason why
    /// there are no prices comes before it too.
    LeagueOver,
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

/// The popup of a rare or a unique item. It takes the place of the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Popup {
    pub id: u64,
    /// The panel was hidden before, and goes away again together with it.
    pub is_alone: bool,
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
    /// Grows whenever the player wants a price. Whoever does that during a long pause may know that the connection is back, so
    /// it is tried once more.
    pub(super) asks: u64,
    /// Grows whenever the player asks for the details of the selected item, also when they are open already.
    pub details_asked: u64,
    pub popup: Option<Popup>,
    /// What the player has for sale, and what they have sold.
    pub shop: Shop,
    /// The maps that were played, and the experience.
    pub maps: Maps,
    pub settings: Settings,
    pub leagues: Vec<String>,
    pub rates: Option<Rates>,
    /// What was exchanged in the last days, maybe in another league: see `history`.
    pub(super) history: Arc<History>,
    /// It does not load.
    pub history_failed: bool,
    /// The addresses requests are sent from, and how much of their limits is used up.
    pub network: Network,
    /// All proxies must be checked again.
    pub(super) check_proxies: bool,
    /// What the pricing thread has not looked at yet.
    pub(super) news: Vec<News>,
    /// Until when the queue waits for the trade limit.
    pub waiting_until: Option<Instant>,
    pub notice: Option<Notice>,
    /// The same about what the last Clear or Remove took away. While it is there, that can be undone.
    pub removal: Option<Notice>,
    pub troubles: BTreeMap<Trouble, String>,
    /// A newer version of the program, and how far it is.
    pub update: Update,
    /// What does not work right now; shown until it is fixed.
    pub game_problem: Option<String>,
    pub hotkey_problem: Option<String>,
    pub trade_problem: Option<String>,
    pub game_found: bool,
    /// How many of the saved items this version could not read.
    pub lost: usize,
    removed: Vec<Entry>,
    /// The regex that was deleted last and its place, for as long as that can be undone.
    removed_regex: Option<(usize, SavedRegex)>,
    /// The same for a sale, with how many older ones there are: new ones come before it.
    removed_sale: Option<(usize, Sale)>,
    next_id: u64,
}

impl State {
    /// Warns about something.
    pub fn notify(&mut self, text: impl Into<String>) {
        self.notice = Notice::new(text.into()).map(|notice| Notice { is_warning: true, ..notice });
    }

    /// Says that something has been done.
    pub fn tell(&mut self, text: impl Into<String>) {
        self.notice = Notice::new(text.into());
    }

    /// Whether the panel opens by itself at the start. It does that only for a player who would miss something otherwise: that
    /// the program is there at all, or what went wrong. Without a league it is the first start, because that finds it and
    /// saves it. That the program has gone on in another league can wait until the player opens the panel.
    pub fn opens_panel(&self) -> bool {
        self.settings.league.is_empty() || self.troubles.keys().any(|trouble| *trouble != Trouble::LeagueOver)
    }

    /// There always is one, unless there is nothing but rare items in the list.
    pub fn selected(&self) -> Option<&Entry> {
        self.find(self.selected?)
    }

    /// This one is told about in a popup, and never in the details below the list.
    pub fn has_popup(&self, id: u64) -> bool {
        self.find(id).is_some_and(|entry| entry.item.gear().is_some())
    }

    /// Opens the popup of this item. `is_hidden`: there is no panel to be seen now.
    pub fn open_popup(&mut self, id: u64, is_hidden: bool) {
        // Where there is one already, the panel is only there because of it. But a panel that was hidden together with the last
        // one has nothing to do with that.
        let is_alone = is_hidden || self.popup.is_some_and(|popup| popup.is_alone);
        self.popup = Some(Popup { id, is_alone });
    }

    /// Returns whether the panel has to go away with it.
    pub fn close_popup(&mut self) -> bool {
        self.popup.take().is_some_and(|popup| popup.is_alone)
    }

    /// The item the popup is about.
    pub fn in_popup(&self) -> Option<&Entry> {
        self.find(self.popup?.id)
    }

    /// Selects an item and brings it into sight.
    pub fn pick(&mut self, id: u64) {
        self.selected = Some(id);
        self.picks += 1;
    }

    pub fn find(&self, id: u64) -> Option<&Entry> {
        match place(&self.entries, id) {
            Some(place) => Some(&self.entries[place]),
            None => self.shop.wares.iter().map(|ware| &ware.entry).find(|entry| entry.id == id),
        }
    }

    /// The list, the newest first, and after it what is for sale.
    pub(super) fn everything(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().chain(self.shop.wares.iter().map(|ware| &ware.entry))
    }

    pub(super) fn everything_mut(&mut self) -> (impl Iterator<Item = &mut Entry>, &Settings) {
        (self.entries.iter_mut().chain(self.shop.wares.iter_mut().map(|ware| &mut ware.entry)), &self.settings)
    }

    /// It is in the shop, and not in the list.
    pub fn is_for_sale(&self, id: u64) -> bool {
        place(&self.entries, id).is_none()
    }

    /// An item to write to, and what its price depends on.
    pub(super) fn entry(&mut self, id: u64) -> Option<(&mut Entry, &Settings, Rates)> {
        let rates = self.rates.unwrap_or_default();
        let (mut entries, settings) = self.everything_mut();
        Some((entries.find(|entry| entry.id == id)?, settings, rates))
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
    /// if it is no longer current. Only what has a popup waits for a click there, whatever is known about it.
    /// `None`: the text is nothing that can be priced.
    pub fn take(&mut self, text: &str) -> Option<Added> {
        let item = item::parse(text)?;
        let known = self.entries.iter_mut().find(|e| e.item.identity == item.identity);
        let added = if let Some(known) = known {
            let added = Added { id: known.id, before: if known.is_answer_seen() { Before::Answered } else { Before::Waiting } };
            (known.item, known.text) = (item, text.into()); // the price note may have changed
            known.check_conditions(&self.settings);
            let is_stale = known.needs_search() && known.item.gear().is_none();
            if is_stale || known.is_queued() && known.can_wait {
                known.queue(); // from now on the player waits for it
            }
            added
        } else {
            self.next_id += 1;
            self.entries.insert(0, Entry::new(self.next_id, item, text));
            self.order.insert(0, self.next_id);
            Added { id: self.next_id, before: Before::New }
        };
        self.asks += 1;
        // What has a popup leaves the details to the item they are about.
        if !self.has_popup(added.id) {
            self.pick(added.id);
        }
        Some(added)
    }

    /// The same for those who only need to know whether it can be priced.
    pub fn add(&mut self, text: &str) -> bool {
        self.take(text).is_some()
    }

    /// Prices one item again, with search limits chosen by hand if there are any.
    pub fn search_again(&mut self, id: u64, custom: Option<Limits>) {
        let Some((entry, settings, _)) = self.entry(id) else { return };
        if entry.custom != custom {
            entry.custom = custom;
            entry.left_out.clear();
            entry.check_conditions(settings);
        }
        entry.queue();
        self.asks += 1;
    }

    /// Queues the items whose price is old, outdated or was not found.
    pub fn reprice(&mut self) {
        self.asks += 1;
        for entry in self.entries.iter_mut().filter(|e| e.needs_search()) {
            entry.queue_again();
        }
    }

    /// Prices are recalculated at once from the listings already found. New searches are only made
    /// after a change of league; otherwise it is up to the user, because the trade limit is small.
    pub fn apply_settings(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.settings, settings);
        if !self.shop.is_of(self.settings.account.trim(), &self.settings.league) {
            self.shop.close();
        }
        if !self.settings.searches_like(&old) {
            for entry in self.entries.iter_mut().chain(&mut self.removed).chain(self.shop.entries()) {
                entry.follow_settings(&old, &self.settings);
                entry.check_conditions(&self.settings);
            }
        }
        if self.settings.league != old.league {
            // Whoever has chosen it knows that it is another one, and wants to stay there. `choose_league` tells the rest.
            self.settings.league_is_stand_in = false;
            self.settings.league_message.clear();
            self.troubles.remove(&Trouble::LeagueOver);
            self.rates = None;
            for entry in self.entries.iter_mut().chain(&mut self.removed) {
                entry.forget_result();
                entry.queue_again();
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
            self.entries.iter_mut().chain(&mut self.removed).chain(self.shop.entries()).filter(loosened).for_each(Entry::queue_again);
        }
        self.rates = Some(rates);
        self.estimate_again();
    }

    /// What was exchanged in the last seven days, once enough of it is known.
    pub fn history(&self) -> Option<&History> {
        Some(&*self.history).filter(|history| history.league() == self.settings.league && history.is_known(unix_now()))
    }

    /// From now on the history is known. A price that had to do without it may come from a currency that is not the usual
    /// one. Those that have become old in the meantime stay as they are.
    pub fn learn_history(&mut self, history: Arc<History>) {
        for entry in self.entries.iter_mut().chain(&mut self.removed).filter(|entry| !entry.needs_search()) {
            let (Some(good), Some(result)) = (entry.item.good(), &mut entry.result) else { continue };
            if let Some((_, stack)) = result.stack.as_mut().filter(|(_, stack)| stack.day.amount() == 0.0) {
                stack.day = history.day(good.place, result.found_at);
            }
        }
        (self.history, self.history_failed) = (history, false);
        self.estimate_again();
    }

    fn estimate_again(&mut self) {
        let rates = self.rates.unwrap_or_default();
        for result in self.entries.iter_mut().chain(&mut self.removed).chain(self.shop.entries()).filter_map(|e| e.result.as_mut()) {
            result.estimate_again(&rates, &self.settings);
        }
    }

    /// Asks the pricing thread to look at what the player has for sale.
    pub fn check_shop(&mut self) {
        if self.shop.check != Check::Running {
            self.shop.check = Check::Wanted;
        }
    }

    /// Trade has told what is for sale now. New wares are priced, and so are those with an old price.
    pub(super) fn learn_shop(&mut self, found: Found) {
        let rates = self.rates.unwrap_or_default();
        let next_id = &mut self.next_id;
        self.shop.learn(found, &rates, |text| {
            let item = item::parse(text)?;
            *next_id += 1;
            Some(Entry::new(*next_id, item, text))
        });
        self.shop.entries().filter(|entry| entry.needs_search()).for_each(Entry::queue);
    }

    /// The player knows that this was not a sale. It can come back like everything else that was removed last.
    pub fn forget_sale(&mut self, id: &str, at: i64) {
        let Some(place) = self.shop.sales.iter().position(|sale| sale.offer.id == id && sale.between.1 == at) else { return };
        self.forget_removed();
        let sale = self.shop.sales.remove(place);
        self.removal = Notice::new(format!("Removed {}", sale.item.title()));
        self.removed_sale = Some((self.shop.sales.len() - place, sale));
    }

    /// For tests and examples: a check at this moment has found these.
    pub fn show_shop(&mut self, offers: Vec<Offer>, at: i64) {
        (self.shop.account, self.shop.league) = (self.settings.account.clone(), self.settings.league.clone());
        let gone = self.shop.wares.iter().map(|ware| ware.offer.id.clone()).filter(|id| offers.iter().all(|o| o.id != *id)).collect();
        self.learn_shop(Found { offers, more: 0, gone, at });
    }

    /// Asks the pricing thread to check every proxy and to read the lists again.
    pub fn check_proxies(&mut self) {
        self.check_proxies = true;
    }

    pub fn remove(&mut self, id: u64) {
        let Some(index) = place(&self.entries, id) else { return };
        if self.selected == Some(id) {
            // The next item in the list that has details, or the previous one at its end.
            let shown = self.shown();
            let place = shown.iter().position(|e| e.id == id).unwrap_or(0);
            let (before, after) = shown.split_at(place);
            let mut others = after.iter().skip(1).chain(before.iter().rev());
            self.selected = others.find(|e| e.item.gear().is_none()).map(|e| e.id);
        }
        let entry = self.entries.remove(index);
        self.popup = self.popup.filter(|popup| popup.id != id);
        self.removal = Notice::new(format!("Removed {}", entry.item.title()));
        (self.removed, self.removed_regex, self.removed_sale) = (vec![entry], None, None);
        self.free_places();
    }

    pub fn clear(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        (self.removed, self.removed_regex, self.removed_sale) = (std::mem::take(&mut self.entries), None, None);
        self.popup = None;
        self.removal = Notice::new(format!("Cleared {}", count(&self.removed)));
        self.free_places();
    }

    /// This regex was at this place in the settings, and it can come back like everything else that was removed last.
    pub fn removed_regex(&mut self, at: usize, regex: SavedRegex) {
        self.forget_removed();
        self.removal = Notice::new(if regex.name.is_empty() { "Deleted the regex".into() } else { format!("Deleted {}", regex.name) });
        self.removed_regex = Some((at, regex));
    }

    /// The same regex, when it is wanted again. Only the panel changes the settings, so `undo` leaves it to it.
    pub fn take_regex(&mut self) -> Option<(usize, SavedRegex)> {
        self.removed_regex.take()
    }

    /// Brings back what the last `remove`, `clear` or `forget_sale` took away, everything to its own place.
    pub fn undo(&mut self) {
        self.removal = None;
        if let Some((older, sale)) = self.removed_sale.take() {
            let place = self.shop.sales.len().saturating_sub(older);
            self.shop.sales.insert(place, sale);
        }
        for mut entry in std::mem::take(&mut self.removed) {
            if self.entries.iter().any(|e| e.item.identity == entry.item.identity) {
                continue; // added again in the meantime
            }
            if entry.is_queued() {
                let queue = if entry.can_wait { Entry::queue_again } else { Entry::queue };
                queue(&mut entry);
            }
            self.entries.push(entry);
        }
        self.entries.sort_by_key(|e| Reverse(e.id)); // newest first
        self.free_places();
        if self.selected().is_none() {
            self.selected = self.shown().iter().find(|e| e.item.gear().is_none()).map(|e| e.id);
        }
    }

    /// Too late to undo.
    pub fn forget_removed(&mut self) {
        (self.removal, self.removed_regex, self.removed_sale) = (None, None, None);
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

    /// Everything that has to survive until the next start.
    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot::of(self, &self.order)
    }

    /// Brings back what an earlier run of the program has saved. Returns whether it could be read; `lost` tells about the
    /// items that could not.
    pub fn restore(&mut self, saved: &str) -> bool {
        let Some(order) = saved::restore(self, saved) else { return false };
        self.next_id = order.iter().copied().max().unwrap_or(0);
        self.entries.iter_mut().for_each(|entry| entry.can_wait = true);
        for entry in self.shop.entries() {
            self.next_id += 1;
            entry.id = self.next_id;
        }
        self.order = order;
        self.picks += self.selected.is_some() as u64; // it has to be in sight
        true
    }

    /// How many of the items are priced and what they are worth together, in Exalted Orbs. What somebody asks for something
    /// similar is no price of the item itself.
    pub fn total(&self) -> (usize, f64) {
        self.entries
            .iter()
            .filter(|entry| entry.item.gear().is_none())
            .filter_map(Entry::price_ex)
            .fold((0, 0.0), |(n, sum), ex| (n + 1, sum + ex))
    }
}

/// Where the entry with this number is. The newest one, with the largest number, is always first.
fn place(entries: &[Entry], id: u64) -> Option<usize> {
    entries.binary_search_by(|e| id.cmp(&e.id)).ok()
}

#[cfg(test)]
mod tests;
