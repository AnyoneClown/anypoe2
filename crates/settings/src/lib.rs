//! Everything the player can choose. `storage` reads and writes it.

mod choices;
mod command;
pub mod file;
mod gear;
pub mod hotkey;
mod regex;
mod storage;

pub use choices::*;
pub use command::Command;
pub use regex::{terms, SavedRegex, Term, LONGEST_REGEX};

use item::{Item, Measure, PropDef, Role, PROPS};
use net::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

pub const SIMILARITY: RangeInclusive<i32> = 60..=100;
pub const SAMPLE: RangeInclusive<i32> = 3..=10;
pub const UNDERCUT: RangeInclusive<i32> = 0..=30;
pub const IGNORE_BELOW: RangeInclusive<i32> = 1..=200;
pub const SCALE: RangeInclusive<i32> = 80..=150;
pub const OPACITY: RangeInclusive<i32> = 60..=100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    // ---- search ----
    pub league: String,
    /// The program has chosen it by itself, because there was no current one between two leagues. So it goes on in the next
    /// one that begins. Whoever has chosen it stays there.
    pub league_is_stand_in: bool,
    /// What the player is told when the program has gone on in another league, until they have read it. They may close the
    /// program without having looked at the panel.
    pub league_message: String,
    /// Your account (`Name` or `Name#1234`), so that an item is not compared with your own listings.
    pub account: String,
    pub listing_status: ListingStatus,
    pub listed_within: ListedWithin,
    /// Keys of the properties that take part in the search.
    pub compare_by: Vec<String>,
    /// Property key → percent below which the property is ignored.
    pub ignore_below: BTreeMap<String, i32>,
    /// How much of everything that counts weaker items must have, in percent of the item's own value.
    pub similarity: i32,
    /// Accept weaker items when too few of those for sale are as good as the priced one.
    pub widen_search: bool,
    /// Compare waystones with 8 modifiers only with each other.
    pub match_eight_mods: bool,
    /// Compare corrupted items only with corrupted ones, and clean with clean.
    pub match_corrupted: bool,
    /// Compare tablets only with those that have about as many uses left.
    pub tablet_uses: bool,
    /// Modifiers of tablets that do not take part in the search: their numbers on trade.
    pub ignored_mods: BTreeSet<u32>,
    /// Those that do, although few players pay for them.
    pub wanted_mods: BTreeSet<u32>,

    // ---- proxies ----
    /// Proxies and links to lists of them, one address each. They may contain passwords.
    pub proxies: Vec<String>,
    /// Send requests from the user's own address too.
    pub own_connection: bool,

    // ---- price ----
    /// How many of the cheapest sellers the price is based on.
    pub sample: i32,
    pub price_target: PriceTarget,
    pub price_currency: PriceCurrency,
    /// Percent to take off the suggested price.
    pub undercut: i32,
    /// Leave suspiciously cheap listings out.
    pub skip_bait: bool,

    // ---- panel ----
    pub theme: ThemeName,
    pub scale: i32,
    pub opacity: i32,
    pub compact: bool,
    /// Where the player has left the panel: left and top in screen pixels. `None`: beside the inventory.
    pub free_position: Option<[i32; 2]>,
    /// The details of the selected item are open. They stay the way the player leaves them.
    pub details_open: bool,
    /// Write the price of an item over its cell in the inventory and in the stash.
    pub price_marks: bool,
    /// The tab with the waystones, and whether it is in a folder.
    pub stash_tab: StashTab,
    pub stash_folder: bool,
    /// The same for the tab with the tablets.
    pub tablet_tab: StashTab,
    pub tablet_folder: bool,
    /// Items that have a price already lie in the shop of the merchant, not in the stash.
    pub listed_in_shop: bool,
    /// The time in the map is shown over the game.
    pub clock: bool,
    /// Where its middle is, counted from the left top corner of the game in thousandths of its height. `None`: where it is
    /// the least in the way.
    pub clock_place: Option<[i32; 2]>,
    /// Modifiers to warn about, with `#` in place of the numbers.
    pub warn_mods: BTreeSet<String>,
    /// For the search field of the stash, in the order the player has added them.
    pub regexes: Vec<SavedRegex>,
    /// What the player looks for on each class of rare items, by the names trade has for both: `accessory.ring` and
    /// `explicit.stat_3299347043`.
    pub choices: BTreeMap<String, BTreeSet<String>>,
    /// The tabs of the panel that the player has opened once. The others have a dot.
    pub seen_pages: BTreeSet<String>,

    // ---- hotkeys ----
    /// Add the item under the cursor.
    pub hotkey_add: String,
    /// Add up the prices in the inventory. Empty: off.
    pub hotkey_total: String,
    /// Show or hide the panel.
    pub hotkey_toggle: String,
    /// Open the selected item's search on the trade site. Empty: off.
    pub hotkey_trade: String,
    /// Clear the list. Empty: off.
    pub hotkey_clear: String,
    /// Show the time in the map where the cursor is, or hide it. Empty: off.
    pub hotkey_clock: String,
    /// Click again and again for as long as it is held. Empty: off.
    pub hotkey_click: String,
    /// Put the previous clipboard text back after an item has been read.
    pub restore_clipboard: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            league: String::new(),
            league_is_stand_in: false,
            league_message: String::new(),
            account: String::new(),
            listing_status: ListingStatus::default(),
            listed_within: ListedWithin::default(),
            compare_by: PROPS.iter().filter(|p| p.on_by_default).map(|p| p.key.to_string()).collect(),
            ignore_below: PROPS.iter().map(|p| (p.key.to_string(), p.notable)).collect(),
            similarity: 90,
            widen_search: true,
            match_eight_mods: true,
            match_corrupted: false,
            tablet_uses: true,
            ignored_mods: BTreeSet::new(),
            wanted_mods: BTreeSet::new(),
            proxies: Vec::new(),
            own_connection: true,
            sample: 5,
            price_target: PriceTarget::default(),
            price_currency: PriceCurrency::default(),
            undercut: 0,
            skip_bait: true,
            theme: ThemeName::default(),
            scale: 100,
            opacity: 100,
            compact: false,
            free_position: None,
            details_open: false,
            price_marks: true,
            stash_tab: StashTab::Waystones,
            stash_folder: false,
            tablet_tab: StashTab::Normal,
            tablet_folder: false,
            listed_in_shop: true,
            clock: false,
            clock_place: None,
            warn_mods: BTreeSet::new(),
            regexes: Vec::new(),
            choices: BTreeMap::new(),
            seen_pages: BTreeSet::new(),
            hotkey_add: "Ctrl+Q".into(),
            hotkey_total: "Ctrl+Shift+E".into(),
            hotkey_toggle: "Ctrl+Shift+Q".into(),
            hotkey_trade: String::new(),
            hotkey_clear: String::new(),
            hotkey_clock: "Ctrl+Shift+T".into(),
            hotkey_click: String::new(),
            restore_clipboard: false,
        }
    }
}

impl Settings {
    pub fn is_on(&self, key: &str) -> bool {
        self.compare_by.iter().any(|k| k == key)
    }

    pub fn toggle(&mut self, key: &str) {
        if self.is_on(key) {
            self.compare_by.retain(|k| k != key);
        } else {
            self.compare_by.push(key.to_string());
        }
    }

    /// Whether listings are compared with this item by this at all.
    pub fn compares(&self, item: &Item, measure: Measure) -> bool {
        match measure {
            Measure::Property(i) => self.is_on(PROPS[i].key),
            Measure::Uses => self.tablet_uses,
            Measure::Modifier(_) => {
                !has(&self.ignored_mods, measure) && (has(&self.wanted_mods, measure) || item.role(measure) != Role::Idle)
            }
            // With fewer it would be another thing.
            Measure::Points => true,
            // The player has chosen these one by one.
            Measure::Trait(_) | Measure::Far(_) | Measure::Present(_) => true,
        }
    }

    /// Both look for the same listings: whatever is different concerns only the price that is worked out
    /// of them, or the look of the panel. A setting that is not named here always counts.
    pub fn searches_like(&self, other: &Self) -> bool {
        let same = Self {
            league_is_stand_in: other.league_is_stand_in,
            league_message: other.league_message.clone(),
            price_target: other.price_target,
            price_currency: other.price_currency,
            undercut: other.undercut,
            skip_bait: other.skip_bait,
            theme: other.theme,
            scale: other.scale,
            opacity: other.opacity,
            free_position: other.free_position,
            details_open: other.details_open,
            regexes: other.regexes.clone(),
            choices: other.choices.clone(),
            seen_pages: other.seen_pages.clone(),
            clock: other.clock,
            clock_place: other.clock_place,
            ..self.clone()
        };
        same == *other
    }

    /// Leaves a modifier of this tablet out of the search for every one, or takes it back.
    pub fn toggle_modifier(&mut self, item: &Item, measure: Measure) {
        let Some(stat) = measure.stat() else { return };
        let was_compared = self.compares(item, measure);
        self.forget_modifier(measure);
        // Often this is enough: the usual choice is the other one.
        if self.compares(item, measure) == was_compared {
            let marked = if was_compared { &mut self.ignored_mods } else { &mut self.wanted_mods };
            marked.extend(stat.ids.first());
        }
    }

    /// From now on it depends only on the type of a tablet whether this modifier takes part in the search.
    pub fn forget_modifier(&mut self, measure: Measure) {
        let Some(stat) = measure.stat() else { return };
        for marked in [&mut self.ignored_mods, &mut self.wanted_mods] {
            marked.retain(|id| !stat.ids.contains(id));
        }
    }

    /// The value from which a property takes part in the search.
    pub fn notable(&self, prop: &PropDef) -> i32 {
        self.ignore_below.get(prop.key).copied().unwrap_or(prop.notable)
    }

    /// The modifiers of this item that the player wants to be warned about.
    pub fn dangers<'a>(&'a self, item: &'a Item) -> impl Iterator<Item = &'a str> {
        item.mod_lines.iter().filter(|line| self.warn_mods.contains(&line.template)).map(|line| line.text.as_str())
    }

    /// Where the requests are sent from.
    pub fn connection(&self) -> Connection {
        Connection { own: self.own_connection, proxies: self.proxies.clone() }
    }
}

/// Whether the player has marked this modifier.
fn has(marked: &BTreeSet<u32>, measure: Measure) -> bool {
    measure.stat().is_some_and(|stat| stat.ids.iter().any(|id| marked.contains(id)))
}
