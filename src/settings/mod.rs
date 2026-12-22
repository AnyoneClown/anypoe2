//! Everything the player can choose. `storage` reads and writes it.

mod choices;
mod storage;

pub use choices::*;

use crate::item::{Measure, PropDef, PROPS};
use crate::net::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

pub const SIMILARITY: RangeInclusive<i32> = 60..=100;
pub const SAMPLE: RangeInclusive<i32> = 3..=10;
pub const UNDERCUT: RangeInclusive<i32> = 0..=30;
pub const IGNORE_BELOW: RangeInclusive<i32> = 1..=200;
pub const SCALE: RangeInclusive<i32> = 80..=150;
pub const OPACITY: RangeInclusive<i32> = 60..=100;
pub const HEIGHT: RangeInclusive<i32> = 50..=100;
/// Seconds; 0 means the panel does not hide by itself.
pub const AUTO_HIDE: RangeInclusive<i32> = 0..=60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    // ---- search ----
    pub league: String,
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
    pub side: Side,
    /// Panel height in percent of the game window.
    pub height: i32,
    pub compact: bool,
    pub sort: Sort,
    /// Show the panel when an item is added.
    pub open_on_add: bool,
    /// Hide the panel while another program is active.
    pub hide_with_game: bool,
    /// Hide the panel this many seconds after the last use; 0: never.
    pub auto_hide: i32,
    pub start_minimized: bool,
    /// The position for `Side::Free`: left and top in screen pixels.
    pub free_position: Option<[i32; 2]>,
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
    /// The key that opens the inventory in the game.
    pub inventory_key: String,
    /// Modifiers to warn about, with `#` in place of the numbers.
    pub warn_mods: BTreeSet<String>,

    // ---- hotkeys ----
    /// Add the item under the cursor.
    pub hotkey_add: String,
    /// Show or hide the panel.
    pub hotkey_toggle: String,
    /// Open the selected item's search on the trade site. Empty: off.
    pub hotkey_trade: String,
    /// Clear the list. Empty: off.
    pub hotkey_clear: String,
    /// Put the previous clipboard text back after an item has been read.
    pub restore_clipboard: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            league: String::new(),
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
            side: Side::default(),
            height: 100,
            compact: false,
            sort: Sort::default(),
            open_on_add: true,
            hide_with_game: false,
            auto_hide: 0,
            start_minimized: false,
            free_position: None,
            price_marks: true,
            stash_tab: StashTab::Waystones,
            stash_folder: false,
            tablet_tab: StashTab::Normal,
            tablet_folder: false,
            listed_in_shop: true,
            inventory_key: "I".into(),
            warn_mods: BTreeSet::new(),
            hotkey_add: "Ctrl+Q".into(),
            hotkey_toggle: "Ctrl+Shift+Q".into(),
            hotkey_trade: String::new(),
            hotkey_clear: String::new(),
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

    /// Whether listings are compared by this at all.
    pub fn compares(&self, measure: Measure) -> bool {
        match measure {
            Measure::Property(i) => self.is_on(PROPS[i].key),
            Measure::Uses => self.tablet_uses,
            Measure::Modifier(_) => measure.stat().is_some_and(|s| !s.ids.iter().any(|id| self.ignored_mods.contains(id))),
        }
    }

    /// Both look for the same listings: whatever is different concerns only the price that is worked out
    /// of them, or the look of the panel. A setting that is not named here always counts.
    pub fn searches_like(&self, other: &Self) -> bool {
        let same = Self {
            price_target: other.price_target,
            price_currency: other.price_currency,
            undercut: other.undercut,
            skip_bait: other.skip_bait,
            theme: other.theme,
            scale: other.scale,
            opacity: other.opacity,
            height: other.height,
            ..self.clone()
        };
        same == *other
    }

    /// Leaves a modifier of tablets out of the search, or takes it back.
    pub fn toggle_modifier(&mut self, measure: Measure) {
        let Some(stat) = measure.stat() else { return };
        if self.compares(measure) {
            self.ignored_mods.extend(stat.ids.first());
        } else {
            self.ignored_mods.retain(|id| !stat.ids.contains(id));
        }
    }

    /// The value from which a property takes part in the search.
    pub fn notable(&self, prop: &PropDef) -> i32 {
        self.ignore_below.get(prop.key).copied().unwrap_or(prop.notable)
    }

    /// Where the requests are sent from.
    pub fn connection(&self) -> Connection {
        Connection { own: self.own_connection, proxies: self.proxies.clone() }
    }
}
