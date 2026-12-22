//! `settings.json` next to the program.

use super::*;
use crate::hotkey::{key_code, Hotkey};
use crate::net::Source;
use serde_json::Value;
use std::fs;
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
        let Ok(Value::Object(file)) = serde_json::from_str(text.trim_start_matches('\u{feff}')) else { return None };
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
    fn modifiers_of_tablets_are_left_out_and_taken_back() {
        let stat = |text: &str| Measure::Modifier(crate::item::table::read(text).unwrap().0);
        // Trade has two numbers for the second one.
        for measure in [stat("7% increased Pack Size in Map"), stat("Map contains an additional Shrine")] {
            let mut s = Settings::default();
            assert!(s.compares(measure) && s.compares(Measure::Uses));
            s.toggle_modifier(measure);
            let mut s = Settings::from_json(&serde_json::to_string(&s).unwrap()).unwrap();
            assert!(!s.compares(measure) && s.ignored_mods.len() == 1);
            s.toggle_modifier(measure);
            assert_eq!(s, Settings::default());
        }
    }

    #[test]
    fn choice_ids_match_the_file_format() {
        for (value, label) in ListedWithin::ALL {
            assert_eq!(serde_json::to_value(value).unwrap(), value.id());
            assert_eq!(value.label(), *label);
        }
    }
}
