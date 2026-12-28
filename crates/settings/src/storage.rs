//! `settings.json` next to the program.

use super::*;
use crate::file::Damaged;
use net::Source;
use serde_json::{Map, Value};
use std::path::Path;

const FILE: &str = "settings.json";

impl Settings {
    /// A missing file is not an error: the defaults are used. A damaged one is kept as
    /// `settings.damaged.json`, because the next save would overwrite it. Then it is told what has become of it.
    pub fn load() -> std::io::Result<(Self, Option<Damaged>)> {
        Self::load_from(&file::beside_program(FILE)?)
    }

    fn load_from(path: &Path) -> std::io::Result<(Self, Option<Damaged>)> {
        let Some(text) = file::read(path)? else { return Ok((Self::default(), None)) };
        match Self::from_json(&text) {
            Some(settings) => Ok((settings, None)),
            None => Ok((Self::default(), Some(file::keep_damaged(path)))),
        }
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
        for command in Command::ALL {
            let is_off = command.hotkey(&self).is_empty() && !command.is_needed();
            if !is_off && command.read(command.hotkey(&self)).is_err() {
                command.hotkey_mut(&mut self).clone_from(command.hotkey(&default));
            }
        }
        // A command that is new in this version may come with a key the player has already given to another one.
        let mut commands: Vec<_> = Command::ALL.into_iter().filter(|command| !command.is_needed()).collect();
        let newest = [Command::Click, Command::Clock]; // they give way
        commands.sort_by_key(|command| newest.iter().position(|new| new == command).unwrap_or(newest.len()));
        for command in commands {
            let key = |command: Command| command.read(command.hotkey(&self)).ok();
            if Command::ALL.into_iter().any(|other| other != command && key(command).is_some() && key(other) == key(command)) {
                command.hotkey_mut(&mut self).clear();
            }
        }
        if self.tablet_tab == StashTab::Waystones {
            self.tablet_tab = default.tablet_tab; // it holds nothing but waystones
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

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&file::beside_program(FILE)?)
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        file::write(path, &serde_json::to_string_pretty(self)?)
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
    use item::testing::tablet;
    use item::{self, Item};
    use std::fs;
    use std::thread;
    use std::time::Duration;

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
        assert!(!s.league_is_stand_in, "nobody knows, and the player may have chosen it");
        assert_eq!(s.league_message, "");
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
    fn a_new_hotkey_takes_nothing_from_the_old_ones() {
        let keys = |file: &str| {
            let s = Settings::from_json(file).unwrap();
            [s.hotkey_add, s.hotkey_total, s.hotkey_trade]
        };
        assert_eq!(keys("{}"), ["Ctrl+Q", "Ctrl+Shift+E", ""], "an older version has not written it");
        assert_eq!(keys(r#"{"hotkey_total": ""}"#), ["Ctrl+Q", "", ""], "the player has removed it");
        assert_eq!(keys(r#"{"hotkey_total": "?"}"#), ["Ctrl+Q", "Ctrl+Shift+E", ""]);
        // The player uses its key for something else already.
        assert_eq!(keys(r#"{"hotkey_add": "Ctrl+Shift+E"}"#), ["Ctrl+Shift+E", "", ""]);
        assert_eq!(keys(r#"{"hotkey_trade": "ctrl+shift+e"}"#), ["Ctrl+Q", "", "ctrl+shift+e"]);
        for old in ["hotkey_total", "hotkey_trade", "hotkey_clear"] {
            let settings = Settings::from_json(&format!(r#"{{"{old}": "Ctrl+Shift+T"}}"#)).unwrap();
            assert_eq!(settings.hotkey_clock, "", "{old}");
        }
        assert_eq!(Settings::from_json("{}").unwrap().hotkey_click, "", "nothing clicks until the player has chosen a key");
        for old in ["hotkey_total", "hotkey_clock", "hotkey_clear"] {
            let settings = Settings::from_json(&format!(r#"{{"hotkey_click": "F6", "{old}": "F6"}}"#)).unwrap();
            assert_eq!(settings.hotkey_click, "", "{old}");
        }
    }

    #[test]
    fn the_key_that_clicks_is_kept_only_if_it_can_be_used() {
        let key = |text: &str| Settings::from_json(&format!(r#"{{"hotkey_click": "{text}"}}"#)).unwrap().hotkey_click;
        assert_eq!(["F6", "Shift+F6"].map(key), ["F6", "Shift+F6"]);
        assert_eq!(["", "Ctrl+F6", "Alt+W", "F12", "?"].map(key), [""; 5]);
    }

    #[test]
    fn what_is_not_possible_becomes_possible() {
        let file = r#"{"similarity": 5, "sample": 99, "undercut": -3, "scale": 900, "opacity": 5, "compare_by": ["pack", "luck"],
            "hotkey_add": "Ctrl+", "hotkey_toggle": "?", "hotkey_trade": "?", "hotkey_clear": "F4", "inventory_key": "?",
            "tablet_tab": "waystones", "proxies": ["10.0.0.1:80", "http://10.0.0.1:80", "no address"]}"#;
        let (s, usual) = (Settings::from_json(file).unwrap(), Settings::default());
        assert_eq!((s.similarity, s.sample, s.undercut), (*SIMILARITY.start(), *SAMPLE.end(), *UNDERCUT.start()));
        assert_eq!((s.scale, s.opacity), (*SCALE.end(), *OPACITY.start()));
        assert_eq!((s.hotkey_add, s.hotkey_toggle), (usual.hotkey_add, usual.hotkey_toggle));
        assert_eq!((s.hotkey_trade.as_str(), s.hotkey_clear.as_str(), s.tablet_tab), ("", "F4", usual.tablet_tab));
        assert_eq!((s.compare_by, s.proxies), (vec!["pack".to_string()], vec!["http://10.0.0.1:80".to_string()]));
    }

    #[test]
    fn a_damaged_file_is_kept() {
        let folder = std::env::temp_dir().join(format!("waystone-settings-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("settings.json");
        assert_eq!(Settings::load_from(&path).unwrap(), (Settings::default(), None));
        let settings = Settings { undercut: 7, ..Default::default() };
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), (settings, None));
        fs::write(&path, "{\"undercut\": 7,").unwrap();
        let (read, damaged) = Settings::load_from(&path).unwrap();
        assert_eq!(read, Settings::default());
        assert_eq!(damaged.expect("the player has to be told").words(), "and the old file is kept as settings.damaged.json");
        assert_eq!(fs::read_to_string(folder.join("settings.damaged.json")).unwrap(), "{\"undercut\": 7,");
        fs::remove_dir_all(folder).unwrap();
    }

    /// Another program has it open at the start, for example one that makes copies of everything. What was read
    /// instead of it is written over it with the first change.
    #[test]
    fn a_file_that_is_busy_for_a_moment_is_not_lost() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/busy-settings");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("settings.json");
        let settings = Settings { proxies: vec!["http://10.0.0.1:80".into()], ..Default::default() };
        settings.save_to(&path).unwrap();
        let busy = fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let other = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            drop(busy);
        });
        let (read, _) = Settings::load_from(&path).unwrap();
        other.join().unwrap();
        // The league is found out right after the start.
        Settings { league: "Standard".into(), ..read }.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap().0.proxies, settings.proxies);
    }

    #[test]
    fn only_what_is_named_needs_no_new_search() {
        let usual = Settings::default();
        let alike = |change: fn(&mut Settings)| {
            let mut settings = usual.clone();
            change(&mut settings);
            settings.searches_like(&usual)
        };
        assert!(alike(|s| s.undercut = 5) && alike(|s| s.skip_bait = false) && alike(|s| s.scale = 120));
        assert!(alike(|s| s.free_position = Some([1, 2])) && alike(|s| s.details_open = true));
        assert!(alike(|s| (s.clock, s.clock_place) = (true, Some([1, 2]))) && alike(|s| s.seen_pages.extend(["xp".to_string()])));
        assert!(alike(|s| s.league_is_stand_in = true) && !alike(|s| s.league = "Standard".into()));
        assert!(alike(|s| s.league_message = "Now comparing in Standard: Runes is over".into()));
        assert!(!alike(|s| s.sample = 9) && !alike(|s| s.similarity = 70) && !alike(|s| s.widen_search = false));
        assert!(!alike(|s| s.listing_status = ListingStatus::Any) && !alike(|s| s.listed_within = ListedWithin::Hour1));
    }

    #[test]
    fn saved_settings_are_read_back() {
        let s = Settings {
            league_is_stand_in: true,
            league_message: "Now comparing in Standard: Runes is over".into(),
            theme: ThemeName::Abyss,
            listed_within: ListedWithin::Days3,
            free_position: Some([1, -2]),
            details_open: true,
            clock: true,
            clock_place: Some([30, 400]),
            seen_pages: ["maps".to_string()].into(),
            ..Default::default()
        };
        assert_eq!(Settings::from_json(&serde_json::to_string(&s).unwrap()), Some(s));
        assert_eq!(Settings::from_json("not json"), None);
        assert_eq!(Settings::from_json("[]"), None);
    }

    #[test]
    fn modifiers_of_tablets_are_left_out_and_taken_back() {
        let stat = |text: &str| Measure::Modifier(item::table::read(text).unwrap().0);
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

    #[test]
    fn a_warning_covers_every_roll_of_the_modifier() {
        let stone = |roll: i32| {
            let text = format!("Item Class: Waystones\nRarity: Rare\nA\nWaystone (Tier 15)\n--------\nPack Size: +20%\n--------\n{{ Prefix Modifier }}\nMonsters are {roll}% Armoured\n");
            item::parse(&text).unwrap()
        };
        let warned = Settings { warn_mods: ["Monsters are #% Armoured".to_string()].into(), ..Default::default() };
        for roll in [14, 20] {
            assert_eq!(warned.dangers(&stone(roll)).collect::<Vec<_>>(), [format!("Monsters are {roll}% Armoured")]);
        }
        assert_eq!(Settings::default().dangers(&stone(14)).count(), 0);
    }
}
