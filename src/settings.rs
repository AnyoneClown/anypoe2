//! Settings are stored in `settings.json` next to the program.

use crate::connection::Source;
use crate::hotkey::{key_code, Hotkey};
use crate::parser::{PropDef, PROPS};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;

/// A setting with a fixed set of options, in the order the settings page shows them.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [(Self, &'static str)];

    fn label(self) -> &'static str {
        Self::ALL.iter().find(|(value, _)| *value == self).map_or("", |(_, label)| label)
    }
}

/// Declares an option list: variant = "id in settings.json" / "label in the interface".
macro_rules! choice {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $id:literal / $label:literal),+ $(,)? } default $default:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $id)] $variant),+
        }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }

        impl Choice for $name {
            const ALL: &'static [(Self, &'static str)] = &[$((Self::$variant, $label)),+];
        }

        impl $name {
            pub fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => $id),+
                }
            }
        }
    };
}

choice! {
    /// Which listings to compare with; the ids are the ones trade uses.
    ListingStatus {
        Securable = "securable" / "Instant buyout",
        Available = "available" / "Instant buyout and in person",
        OnlineLeague = "onlineleague" / "In person, seller online in league",
        Online = "online" / "In person, seller online",
        Any = "any" / "Any, even offline",
    } default Securable
}

choice! {
    /// How old a listing may be; the ids are the ones trade uses.
    ListedWithin {
        Any = "any" / "Any time",
        Hour1 = "1hour" / "Last hour",
        Hours3 = "3hours" / "Last 3 hours",
        Hours12 = "12hours" / "Last 12 hours",
        Day1 = "1day" / "Last day",
        Days3 = "3days" / "Last 3 days",
        Week1 = "1week" / "Last week",
        Weeks2 = "2weeks" / "Last 2 weeks",
        Month1 = "1month" / "Last month",
    } default Any
}

choice! {
    /// Which of the compared listings the suggested price follows.
    PriceTarget {
        Quick = "quick" / "Quick sale",
        Balanced = "balanced" / "Balanced",
        Patient = "patient" / "Patient",
    } default Balanced
}

choice! {
    PriceCurrency {
        Auto = "auto" / "Same as similar listings",
        Exalted = "exalted" / "Exalted Orbs",
        Chaos = "chaos" / "Chaos Orbs",
        Divine = "divine" / "Divine Orbs",
    } default Auto
}

choice! {
    ThemeName {
        Ember = "ember" / "Ember",
        Slate = "slate" / "Slate",
        Abyss = "abyss" / "Abyss",
    } default Ember
}

choice! {
    /// Where the panel appears over the game.
    Side {
        Auto = "auto" / "On the side of the cursor",
        Right = "right" / "Beside the inventory",
        Left = "left" / "Beside the stash",
        Free = "free" / "Where I leave it",
    } default Auto
}

choice! {
    Sort {
        Newest = "newest" / "Newest",
        Price = "price" / "Price",
        Tier = "tier" / "Tier",
    } default Newest
}

choice! {
    /// Which tab of the stash holds the waystones: the tabs differ in the place and size of their cells.
    StashTab {
        Off = "off" / "Off",
        Waystones = "waystones" / "Waystone",
        Normal = "normal" / "Normal",
        Quad = "quad" / "Quad",
    } default Waystones
}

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
    /// Your account (`Name` or `Name#1234`), so that a stone is not compared with your own listings.
    pub account: String,
    pub listing_status: ListingStatus,
    pub listed_within: ListedWithin,
    /// Keys of the properties that take part in the search.
    pub compare_by: Vec<String>,
    /// Property key → percent below which the property is ignored.
    pub ignore_below: BTreeMap<String, i32>,
    /// How much of each property weaker waystones must have, in percent of the stone's own value.
    pub similarity: i32,
    /// Accept weaker waystones when too few of those for sale are as good as the priced one.
    pub widen_search: bool,
    /// Compare waystones with 8 modifiers only with each other.
    pub match_eight_mods: bool,
    /// Compare corrupted waystones only with corrupted ones, and clean with clean.
    pub match_corrupted: bool,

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
    /// Write the price of a waystone over its cell in the inventory and in the stash.
    pub price_marks: bool,
    pub stash_tab: StashTab,
    /// That tab is in a folder.
    pub stash_folder: bool,
    /// The key that opens the inventory in the game.
    pub inventory_key: String,
    /// Modifiers to warn about, with `#` in place of the numbers.
    pub warn_mods: BTreeSet<String>,

    // ---- hotkeys ----
    /// Add the waystone under the cursor.
    pub hotkey_add: String,
    /// Show or hide the panel.
    pub hotkey_toggle: String,
    /// Open the selected stone's search on the trade site. Empty: off.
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

    /// The value from which a property takes part in the search.
    pub fn notable(&self, prop: &PropDef) -> i32 {
        self.ignore_below.get(prop.key).copied().unwrap_or(prop.notable)
    }

    fn path() -> Option<PathBuf> {
        Some(std::env::current_exe().ok()?.with_file_name("settings.json"))
    }

    /// A missing file is not an error: the defaults are used. A damaged one is kept as
    /// `settings.damaged.json`, because the next save would overwrite it.
    pub fn load() -> Self {
        let Some(path) = Self::path() else { return Self::default() };
        let Ok(bytes) = fs::read(&path) else { return Self::default() };
        Self::from_json(&String::from_utf8_lossy(&bytes)).unwrap_or_else(|| {
            let _ = fs::copy(&path, path.with_file_name("settings.damaged.json"));
            Self::default()
        })
    }

    /// Every field is read on its own, so one unknown or mistyped value does not reset the rest.
    fn from_json(text: &str) -> Option<Self> {
        let Ok(Value::Object(file)) = serde_json::from_str(text.trim_start_matches('\u{feff}')) else { return None };
        let mut settings = Self::default();
        let Ok(Value::Object(mut merged)) = serde_json::to_value(&settings) else { return None };
        for (key, value) in file {
            let Some(slot) = merged.get_mut(&key) else { continue };
            let previous = std::mem::replace(slot, value);
            match serde_json::from_value(Value::Object(merged.clone())) {
                Ok(valid) => settings = valid,
                Err(_) => drop(merged.insert(key, previous)),
            }
        }
        Some(settings.clamped())
    }

    /// Hand-edited numbers may be out of range.
    fn clamped(mut self) -> Self {
        for (value, range) in [
            (&mut self.similarity, SIMILARITY),
            (&mut self.sample, SAMPLE),
            (&mut self.undercut, UNDERCUT),
            (&mut self.scale, SCALE),
            (&mut self.opacity, OPACITY),
            (&mut self.height, HEIGHT),
            (&mut self.auto_hide, AUTO_HIDE),
        ] {
            *value = (*value).clamp(*range.start(), *range.end());
        }
        let default = Self::default();
        if Hotkey::parse(&self.hotkey_add).is_err() {
            self.hotkey_add = default.hotkey_add;
        }
        if Hotkey::parse(&self.hotkey_toggle).is_err() {
            self.hotkey_toggle = default.hotkey_toggle;
        }
        for hotkey in [&mut self.hotkey_trade, &mut self.hotkey_clear] {
            if Hotkey::parse(hotkey).is_err() {
                hotkey.clear();
            }
        }
        if key_code(&self.inventory_key).is_none() {
            self.inventory_key = default.inventory_key;
        }
        let mut proxies = Vec::new();
        for source in self.proxies.iter().filter_map(|text| Source::parse(text).ok()).map(|s| s.text()) {
            if !proxies.contains(&source) {
                proxies.push(source);
            }
        }
        self.proxies = proxies;
        self.compare_by.retain(|key| PROPS.iter().any(|p| p.key == key));
        self.ignore_below.retain(|key, _| PROPS.iter().any(|p| p.key == key));
        for prop in &PROPS {
            let value = self.ignore_below.entry(prop.key.into()).or_insert(prop.notable);
            *value = (*value).clamp(*IGNORE_BELOW.start(), *IGNORE_BELOW.end());
        }
        self
    }

    /// Written to a temporary file first, so a crash cannot leave a half-written one.
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or(std::io::ErrorKind::NotFound)?;
        let temporary = path.with_file_name("settings.json.tmp");
        fs::write(&temporary, serde_json::to_string_pretty(self)?)?;
        fs::rename(temporary, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_version_file_is_still_read() {
        let s = Settings::from_json(
            r#"{"league": "Standard", "hotkey_add": "F4", "hotkey_toggle": "Alt+W", "account": "Me#1234", "listing_status": "online", "compare_by": ["pack", "drop"]}"#,
        )
        .unwrap();
        assert_eq!((s.league.as_str(), s.hotkey_add.as_str(), s.account.as_str()), ("Standard", "F4", "Me#1234"));
        assert_eq!(s.listing_status, ListingStatus::Online);
        assert_eq!(s.compare_by, ["pack", "drop"]);
        assert_eq!(s.sample, 5);
        assert_eq!(s.ignore_below["drop"], 60);
    }

    #[test]
    fn one_bad_value_does_not_reset_the_rest() {
        let s = Settings::from_json(
            "\u{feff}{\"league\": \"Standard\", \"listing_status\": \"new one\", \"sample\": 99, \"scale\": \"big\", \"opacity\": 80, \"unknown\": 1, \"compare_by\": [\"pack\", \"gone\"], \"ignore_below\": {\"pack\": 12}}",
        )
        .unwrap();
        assert_eq!((s.league.as_str(), s.opacity, s.sample, s.scale), ("Standard", 80, 10, 100));
        assert_eq!(s.listing_status, ListingStatus::Securable);
        assert_eq!(s.compare_by, ["pack"]);
        assert_eq!((s.ignore_below["pack"], s.ignore_below["rarity"]), (12, 15));
    }

    #[test]
    fn saved_settings_are_read_back() {
        let s =
            Settings { theme: ThemeName::Abyss, listed_within: ListedWithin::Days3, free_position: Some([1, -2]), ..Default::default() };
        assert_eq!(Settings::from_json(&serde_json::to_string(&s).unwrap()), Some(s));
        assert_eq!(Settings::from_json("not json"), None);
        assert_eq!(Settings::from_json("[]"), None);
    }

    #[test]
    fn choice_ids_match_the_file_format() {
        for (value, label) in ListedWithin::ALL {
            assert_eq!(serde_json::to_value(value).unwrap(), value.id());
            assert_eq!(value.label(), *label);
        }
    }
}
