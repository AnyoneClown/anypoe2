//! `settings.json` next to the program.

use super::*;
use crate::hotkey::{key_code, Hotkey};
use crate::net::Source;
use serde_json::{Map, Value};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

impl Settings {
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

    /// One unknown or mistyped value does not reset the rest.
    fn from_json(text: &str) -> Option<Self> {
        let Ok(Value::Object(mut file)) = serde_json::from_str(text.trim_start_matches('\u{feff}')) else { return None };
        keep_place(&mut file);
        let mut settings = Self::default();
        let Ok(Value::Object(mut merged)) = serde_json::to_value(&settings) else { return None };
        let known = file.into_iter().filter(|(key, _)| merged.contains_key(key)).collect::<Vec<_>>();
        // Usually everything is fine. If not, every field is read on its own.
        let mut whole = merged.clone();
        whole.extend(known.iter().cloned());
        if let Ok(valid) = serde_json::from_value::<Self>(Value::Object(whole)) {
            return Some(valid.clamped());
        }
        for (key, value) in known {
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
        if self.tablet_tab == StashTab::Waystones {
            self.tablet_tab = default.tablet_tab; // it holds nothing but waystones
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

    /// Written to a temporary file first, so neither a crash nor a power cut can leave a half-written one.
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or(std::io::ErrorKind::NotFound)?;
        let temporary = path.with_file_name("settings.json.tmp");
        let mut file = fs::File::create(&temporary)?;
        file.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
        file.sync_all()?; // or the disk could have the new name before it has what is in the file
        drop(file);
        fs::rename(temporary, path)
    }
}

/// Up to version 0.4.1 the panel had several places to choose from and a height in percent. The place
/// the player had dragged it to counted only while it was the chosen one, and a panel as high as the
/// game always stood at the top, whatever was written.
fn keep_place(file: &mut Map<String, Value>) {
    let Some(side) = file.remove("side") else { return };
    if side != "free" {
        file.remove("free_position");
    } else if file.get("height").is_none_or(|height| *height == 100) {
        if let Some(top) = file.get_mut("free_position").and_then(|place| place.get_mut(1)) {
            *top = i32::MIN.into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{self, Item};
    use crate::pricing::testing::tablet;

    #[test]
    fn the_panel_stays_where_an_older_version_had_it() {
        let place = |file: &str| Settings::from_json(file).unwrap().free_position;
        assert_eq!(place(r#"{"side": "free", "height": 100, "free_position": [130, 22]}"#), Some([130, i32::MIN]));
        assert_eq!(place(r#"{"side": "free", "free_position": [130, 22]}"#), Some([130, i32::MIN]));
        assert_eq!(place(r#"{"side": "free", "height": 60, "free_position": [130, 400]}"#), Some([130, 400]));
        // It was dragged once, but then another place was chosen.
        assert_eq!(place(r#"{"side": "right", "height": 60, "free_position": [130, 400]}"#), None);
        for never_dragged in [r#"{"side": "free", "height": 100, "free_position": null}"#, r#"{"side": "auto"}"#, "{}"] {
            assert_eq!(place(never_dragged), None);
        }
        // This version writes neither, and what it writes is taken as it is.
        let new = Settings { free_position: Some([130, 22]), ..Default::default() };
        assert_eq!(Settings::from_json(&serde_json::to_string(&new).unwrap()), Some(new));
    }

    #[test]
    fn settings_that_are_gone_do_not_disturb_the_others() {
        let old = r#"{"sort": "tier", "auto_hide": 5, "hide_with_game": true, "open_on_add": false, "start_minimized": true, "height": 60, "scale": 120}"#;
        assert_eq!(Settings::from_json(old), Some(Settings { scale: 120, ..Default::default() }));
    }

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
        let s = Settings {
            theme: ThemeName::Abyss,
            listed_within: ListedWithin::Days3,
            free_position: Some([1, -2]),
            details_open: true,
            ..Default::default()
        };
        assert_eq!(Settings::from_json(&serde_json::to_string(&s).unwrap()), Some(s));
        assert_eq!(Settings::from_json("not json"), None);
        assert_eq!(Settings::from_json("[]"), None);
    }

    #[test]
    fn modifiers_of_tablets_are_left_out_and_taken_back() {
        let stat = |text: &str| Measure::Modifier(crate::item::table::read(text).unwrap().0);
        let reload = |s: &Settings| Settings::from_json(&serde_json::to_string(s).unwrap()).unwrap();
        // One that matters on this tablet, and one that does not. Trade has two numbers for both.
        for (text, matters) in [("10% increased Rarity of Items found in Map", true), ("Map contains an additional Shrine", false)] {
            let (item, measure) = (tablet(10, &[text]), stat(text));
            let mut s = Settings::default();
            assert!(s.compares(&item, measure) == matters && s.compares(&item, Measure::Uses));
            s.toggle_modifier(&item, measure);
            let mut s = reload(&s);
            assert_eq!(s.compares(&item, measure), !matters);
            assert_eq!((s.ignored_mods.len(), s.wanted_mods.len()), if matters { (1, 0) } else { (0, 1) });
            let marked = s.clone();
            s.toggle_modifier(&item, measure);
            assert_eq!(s, Settings::default());
            let mut s = marked;
            s.forget_modifier(measure);
            assert_eq!(s, Settings::default());
        }
        // Left out everywhere, and then added on a tablet where nobody pays for it.
        let (text, shrine) = ("10% increased Rarity of Items found in Map", "Map contains an additional Shrine");
        let unusual = Item {
            kind: item::parse(&format!("Item Class: Tablet\nRarity: Rare\nX\nRitual Tablet\n--------\n{shrine}\n")).unwrap().kind,
            ..tablet(10, &[text])
        };
        let mut s = Settings::default();
        s.toggle_modifier(&tablet(10, &[text]), stat(text));
        s.toggle_modifier(&unusual, stat(text));
        assert!(s.compares(&unusual, stat(text)) && s.compares(&tablet(10, &[text]), stat(text)));
    }

    #[test]
    fn choice_ids_match_the_file_format() {
        for (value, label) in ListedWithin::ALL {
            assert_eq!(serde_json::to_value(value).unwrap(), value.id());
            assert_eq!(value.label(), *label);
        }
    }
}
