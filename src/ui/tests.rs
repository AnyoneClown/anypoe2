//! The interface without a window: every test clicks on the text it sees, like a person.

use super::*;
use crate::app::Status;
use crate::item::Measure;
use crate::net::{Health, Network, RouteStatus, Usage};
use crate::pricing::{estimate, Conditions, PriceResult, QuerySpec};
use crate::settings::{Settings, Side, Sort};
use crate::trade::{unix_now, Listing, Rates};
use eframe::egui::pos2;
use eframe::egui::{Event, Key, Modifiers, PointerButton, RawInput, Shape};

const SIZE: egui::Vec2 = vec2(460.0, 820.0);

/// Three modifiers that trade knows and one that it does not.
const TABLET: &str = "Item Class: Tablet\nRarity: Rare\nPlanar Challenge\nBreach Tablet\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\nAdds an Otherworldly Breach to a Map\n7 uses remaining\n--------\n{ Prefix Modifier }\n20(15-25)% increased Pack Size in Map\n{ Prefix Modifier }\nRunic Monsters in your Maps are Duplicated\n{ Suffix Modifier }\nRerolling Favours at Ritual Altars in Map costs 20(30-20)% reduced Tribute\n{ Suffix Modifier }\nSomething that was added to the game yesterday\n";

struct Screen {
    app: App,
    context: egui::Context,
    /// Every text on the screen and the visible part of its place.
    texts: Vec<(String, Rect)>,
    time: f64,
    size: egui::Vec2,
}

impl Screen {
    fn new(settings: Settings) -> Self {
        let context = egui::Context::default();
        let app = App::new(Shared::new(settings), &context);
        let mut screen = Self { app, context, texts: Vec::new(), time: 0.0, size: SIZE };
        screen.wait();
        screen
    }

    /// Three waystones, the last one with a price and one dangerous modifier.
    fn with_stones(settings: Settings) -> Self {
        let mut screen = Self::new(settings);
        let mut state = screen.app.shared.lock();
        state.leagues = vec!["Standard".into(), "Hardcore".into()];
        for name in ["First Stone", "Second Stone", "Third Stone"] {
            let text = format!(
                "Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nItem Rarity: +42%\nPack Size: +20%\n--------\n{{ Prefix Modifier }}\nMonsters are 15(10-20)% Armoured\n"
            );
            assert!(state.add(&text));
        }
        let rates = Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]);
        let listing = |i: usize| Listing {
            seller: format!("Seller {i}"),
            amount: 20.0 + i as f64,
            currency: "chaos".into(),
            indexed: Some(unix_now() - 60 * i as i64),
            instant: true,
            corrupted: false,
            values: [42, 20, 0, 0, 0].into_iter().enumerate().map(|(i, value)| (Measure::Property(i), value)).collect(),
        };
        let listings: Vec<Arc<Listing>> = (0..12).map(listing).map(Arc::new).collect();
        let settings = state.settings.clone();
        let entry = &mut state.entries[0];
        let conditions = Conditions::new(&entry.item, None, &settings);
        let result = PriceResult {
            spec: QuerySpec::new(&entry.item, 100, 0, &settings),
            url: String::new(),
            total: Some(12),
            stage: 0,
            own: Vec::new(),
            estimate: estimate(&listings, &[], &rates, &settings, 0),
            listings: listings.clone(),
            found_at: Instant::now(),
        };
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
        state.rates = Some(rates);
        drop(state);
        screen.wait();
        screen
    }

    /// The same with a rare tablet on top, which has a price too.
    fn with_tablet(settings: Settings) -> Self {
        let mut screen = Self::with_stones(settings);
        let mut state = screen.app.shared.lock();
        assert!(state.add(TABLET));
        let (rates, settings) = (state.rates.clone().unwrap(), state.settings.clone());
        let entry = &mut state.entries[0];
        let listing = |i: usize| Listing {
            seller: format!("Seller {i}"),
            amount: 20.0 + i as f64,
            currency: "chaos".into(),
            indexed: None,
            instant: false,
            corrupted: true,
            values: entry.item.measures(),
        };
        let listings: Vec<Arc<Listing>> = (0..12).map(listing).map(Arc::new).collect();
        let conditions = Conditions::new(&entry.item, None, &settings);
        let result = PriceResult {
            spec: QuerySpec::new(&entry.item, 90, 1, &settings),
            own: Vec::new(),
            url: String::new(),
            total: Some(12),
            stage: 1,
            estimate: estimate(&listings, &[], &rates, &settings, 1),
            listings,
            found_at: Instant::now(),
        };
        entry.set_result(result, conditions, &settings);
        // While anything is queued, the footer tells about that instead of the number of items.
        state.entries.iter_mut().for_each(|entry| entry.status = Status::Done);
        drop(state);
        screen.wait();
        screen
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let modifiers = events.iter().find_map(|e| if let Event::Key { modifiers, .. } = e { Some(*modifiers) } else { None });
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            modifiers: modifiers.unwrap_or_default(),
            events,
            ..Default::default()
        };
        let output = self.context.clone().run(input, |context| self.app.frame(context));
        self.texts.clear();
        for clipped in output.shapes {
            self.collect(&clipped.shape, clipped.clip_rect);
        }
    }

    fn collect(&mut self, shape: &Shape, clip: Rect) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| self.collect(s, clip)),
            Shape::Text(text) => {
                let visible = text.galley.rect.translate(text.pos.to_vec2()).intersect(clip);
                if visible.is_positive() {
                    self.texts.push((text.galley.text().to_string(), visible));
                }
            }
            _ => {}
        }
    }

    /// Lets the panel settle after a change.
    fn wait(&mut self) {
        for _ in 0..3 {
            self.frame(Vec::new());
        }
    }

    fn sees(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t == text)
    }

    #[track_caller]
    fn find(&self, text: &str) -> Pos2 {
        let place = self.texts.iter().rev().find(|(t, _)| t == text);
        place
            .unwrap_or_else(|| panic!("{text:?} is not on the screen: {:?}", self.texts.iter().map(|t| &t.0).collect::<Vec<_>>()))
            .1
            .center()
    }

    #[track_caller]
    fn click(&mut self, text: &str) {
        self.click_at(self.find(text));
    }

    fn click_at(&mut self, pos: Pos2) {
        self.press_button(pos, PointerButton::Primary);
    }

    /// Points at something for long enough to see its hint.
    fn hover(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        (0..20).for_each(|_| self.frame(Vec::new()));
    }

    fn press_button(&mut self, pos: Pos2, button: PointerButton) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]);
        }
        self.wait();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        self.wait();
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.app.shared.lock()
    }

    fn open_settings(&mut self, tab: &str) {
        self.app.apply(&self.context.clone(), Action::OpenSettings);
        self.wait();
        self.click(tab);
    }
}

#[test]
fn a_row_opens_and_closes_the_details() {
    let mut screen = Screen::with_stones(Settings::default());
    assert!(screen.sees("Tier 15"), "the newest waystone is selected by itself");
    assert!(screen.sees("Reliable"));
    screen.click("Third Stone");
    assert_eq!(screen.state().selected, None);
    assert!(!screen.sees("Tier 15"));
    screen.click("Second Stone");
    assert!(screen.sees("In the queue. The newest item is priced first."));
}

#[test]
fn a_removed_waystone_comes_back() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.press_button(screen.find("Second Stone"), PointerButton::Middle);
    assert!(!screen.sees("Second Stone"));
    screen.click("Undo");
    assert!(screen.sees("Second Stone"));
    screen.click("Clear");
    assert!(screen.sees("Nothing to price yet"));
    screen.click("Undo");
    assert_eq!(screen.state().entries.len(), 3);
}

#[test]
fn limits_are_changed_by_hand() {
    let mut screen = Screen::with_stones(Settings::default());
    let limit = screen.find("≥ 42");
    screen.click_at(limit + vec2(28.0, 0.0));
    assert!(screen.sees("≥ 44"), "the plus raises the limit by one step");
    screen.click("Reset");
    assert!(screen.sees("≥ 42") && !screen.sees("Reset"));
    screen.click_at(limit);
    screen.click("Search with these limits");
    let state = screen.state();
    assert_eq!(state.entries[0].custom, Some(vec![(Measure::Property(1), 20)]));
    assert!(state.entries[0].is_queued());
}

#[test]
fn a_modifier_is_marked_as_dangerous() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Modifiers 1");
    screen.click("Monsters are 15% Armoured");
    assert!(screen.state().settings.warn_mods.contains("Monsters are #% Armoured"));
    screen.click("Monsters are 15% Armoured");
    assert!(screen.state().settings.warn_mods.is_empty());
}

#[test]
fn a_tablet_shows_its_type_and_uses() {
    let screen = Screen::with_tablet(Settings::default());
    for text in ["Breach Tablet", "Planar Challenge", "Uses left", "≥ 6", "≥ 18%", "≤ −18%", "required", "With 2 of 3 modifiers", "4 items"]
    {
        assert!(screen.sees(text), "{text}");
    }
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("7 uses  Pack Size 20%")));
}

#[test]
fn the_list_shows_one_type_at_a_time() {
    let mut screen = Screen::with_tablet(Settings::default());
    let all = screen.find("All");
    // The chips after it are for the waystones and for the tablets.
    let (stones, tablets) = (all + vec2(66.0, 0.0), all + vec2(132.0, 0.0));
    screen.click_at(tablets);
    assert!(!screen.sees("Second Stone") && screen.sees("Breach Tablet") && screen.sees("1 of 4 items"));
    assert!(!screen.sees("Monster Rarity"), "the properties of waystones do not matter here");
    screen.click_at(stones);
    assert!(screen.sees("Second Stone") && !screen.sees("Planar Challenge") && screen.sees("3 of 4 items"));
    // The same chip again brings everything back.
    screen.click_at(stones);
    assert!(screen.sees("Second Stone") && screen.sees("Breach Tablet") && screen.sees("4 items"));
    screen.click_at(stones);
    screen.click("All");
    assert!(screen.sees("4 items"));
}

#[test]
fn limits_of_a_tablet_are_changed_by_hand() {
    let mut screen = Screen::with_tablet(Settings::default());
    let measures = screen.state().entries[0].item.measures();
    let [uses, pack, reroll] = [0, 1, 3].map(|i| measures[i].0);
    screen.click_at(screen.find("≥ 6") + vec2(28.0, 0.0));
    assert!(screen.sees("≥ 7"));
    let limit = screen.find("≤ −18%");
    // It is alone in its line, so its plus is far away. More of what is reduced is worse.
    screen.click_at(pos2(SIZE.x - 23.0, limit.y));
    assert!(screen.sees("≤ −16%"));
    // A modifier without a number is either needed or not.
    screen.click("required");
    assert!(!screen.sees("required"));
    screen.click("any");
    assert!(screen.sees("required"));
    screen.click("required");
    screen.click("Search with these limits");
    assert_eq!(screen.state().entries[0].custom, Some(vec![(uses, 7), (pack, 18), (reroll, -16)]));
    screen.click("Reset");
    assert!(screen.sees("≤ −18%") && screen.sees("required") && !screen.sees("Reset"));
}

#[test]
fn a_tablet_found_without_one_of_its_modifiers_says_so() {
    let mut screen = Screen::with_tablet(Settings::default());
    assert!(screen.sees("With 2 of 3 modifiers"));
    // The game says "reduced", and trade calls the same a negative increase.
    screen.hover(screen.find("Reroll Cost"));
    assert!(screen.sees("Rerolling Favours at Ritual Altars in Map costs 20% reduced Tribute"));
    assert!(screen.sees("They may lack 1 of the modifiers."));
    // Limits chosen by hand are what a listing must have.
    screen.click_at(screen.find("≥ 6") + vec2(28.0, 0.0));
    assert!(screen.sees("All of these will be needed"));
    screen.click("Reset");
    assert!(!screen.sees("All of these will be needed"));
    // The listings that are left out do not hide it.
    screen.state().entries[0].result.as_mut().unwrap().estimate.unknown_currency = 2;
    screen.wait();
    assert!(screen.sees("With 2 of 3 modifiers") && screen.sees("2 skipped"));
}

#[test]
fn a_unique_tablet_that_is_not_known_says_so() {
    let mut screen = Screen::with_tablet(Settings::default());
    let notice = "Compared with other unique ones";
    for (name, known) in [("Visions of Paradise", true), ("Something New", false)] {
        let text = format!("Item Class: Tablet\nRarity: Unique\n{name}\nRitual Tablet\n--------\n5 uses remaining\n");
        assert!(screen.state().add(&text));
        screen.wait();
        assert_eq!((screen.sees(name), screen.sees(notice)), (true, !known), "{name}");
    }
}

#[test]
fn a_modifier_of_a_tablet_is_left_out_of_the_search() {
    let mut screen = Screen::with_tablet(Settings::default());
    screen.click("Modifiers 4");
    let line = "Rerolling Favours at Ritual Altars in Map costs 20% reduced Tribute";
    screen.click(line);
    assert!(screen.sees("left out"));
    let settings = screen.state().settings.clone();
    assert_eq!(settings.ignored_mods.len(), 1);
    assert!(screen.state().entries[0].is_outdated());
    // Trade does not know this one, and it is not a warning of the waystones either.
    assert!(screen.sees("not on trade"));
    screen.click("Something that was added to the game yesterday");
    assert!(screen.state().settings.warn_mods.is_empty());

    screen.open_settings("Search");
    screen.size.y = 1400.0;
    screen.wait();
    assert!(screen.sees("Modifiers of tablets left out of the search"));
    screen.click("Remove");
    assert!(screen.state().settings.ignored_mods.is_empty());
    screen.click("Save");
    assert!(screen.state().settings.ignored_mods.is_empty(), "the page does not bring it back");
    screen.click(line);
    screen.click(line);
    assert!(screen.state().settings.ignored_mods.is_empty());
}

#[test]
fn closing_a_full_list_needs_two_clicks() {
    let mut screen = Screen::with_stones(Settings::default());
    let cross = pos2(SIZE.x - 17.0, TITLE_HEIGHT / 2.0);
    screen.click_at(cross);
    assert!(screen.sees("Click again to close the program and lose 3 waystones"));
    // On the settings page the same button only leaves the page.
    screen.open_settings("Search");
    screen.click_at(cross);
    assert!(screen.sees("Third Stone"));
}

#[test]
fn a_hotkey_is_set_by_pressing_it() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Hotkeys");
    screen.click("Q"); // The last "Q" on the page is the one of the second hotkey.
    assert!(screen.sees("Press the keys…"));
    screen.key(Key::W, Modifiers::NONE);
    assert!(screen.sees("Press the keys…"), "a letter alone cannot be a hotkey");
    screen.key(Key::W, Modifiers { ctrl: true, shift: true, command: true, ..Default::default() });
    assert!(!screen.sees("Press the keys…") && screen.sees("W"));
    assert_eq!(screen.state().settings.hotkey_toggle, "Ctrl+Shift+Q", "nothing changes before Save");
    screen.click("Save");
    assert_eq!(screen.state().settings.hotkey_toggle, "Ctrl+Shift+W");
    assert!(screen.sees("Third Stone"));
}

#[test]
fn the_same_hotkey_twice_cannot_be_saved() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Hotkeys");
    screen.click("Not set");
    screen.key(Key::Q, Modifiers { ctrl: true, command: true, ..Default::default() });
    assert!(screen.sees("Two actions have the same hotkey"));
    screen.click("Save");
    assert!(screen.sees("Settings"), "the page stays open");
    screen.click("Remove");
    assert!(!screen.sees("Two actions have the same hotkey"));
}

#[test]
fn escape_closes_one_thing_at_a_time() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Search");
    screen.click("Instant buyout");
    assert!(screen.sees("Instant buyout and in person"), "the list of choices is open");
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Settings") && !screen.sees("Instant buyout and in person"));
    screen.click("Hotkeys");
    screen.click("Not set");
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Settings") && !screen.sees("Press the keys…"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(!screen.sees("Settings") && screen.sees("Third Stone"));
}

#[test]
fn escape_leaves_a_text_field_first() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Search");
    screen.click("Name#1234");
    screen.frame(vec![Event::Text("Bob".into())]);
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Bob"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(!screen.sees("Settings"));
}

#[test]
fn a_failed_refresh_tells_why_and_can_be_repeated() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().entries[0].status = Status::Failed("trade answered 400".into());
    screen.wait();
    let place = screen.find("not refreshed");
    screen.frame(vec![Event::PointerMoved(place)]);
    screen.time += 2.0;
    screen.wait();
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("trade answered 400")));
    screen.click_at(place);
    assert!(screen.state().entries[0].is_queued());
}

#[test]
fn a_price_of_weaker_waystones_says_so() {
    let mut screen = Screen::with_stones(Settings::default());
    assert!(!screen.sees("Likely more"));
    let mut state = screen.state();
    let (rates, settings) = (state.rates.clone().unwrap(), state.settings.clone());
    let result = state.entries[0].result.as_mut().unwrap();
    result.own = vec![(Measure::Property(0), 43), (Measure::Property(1), 20)];
    result.stage = 1;
    let last = Arc::make_mut(result.listings.last_mut().unwrap());
    (last.values, last.amount) = (result.own.clone(), 60.0);
    result.estimate_again(&rates, &settings);
    drop(state);
    screen.wait();
    assert_eq!(screen.texts.iter().filter(|(text, _)| text == "Likely more").count(), 2, "in the list and in the details");
    assert!(screen.texts.iter().any(|(text, _)| text.contains("weaker: 200") && text.contains("equal: from 2 div")), "{:?}", screen.texts);
    assert!(!screen.sees("~22"));
    screen.state().settings.compact = true;
    screen.wait();
    assert!(screen.sees("~22"), "one line has only the sign");
}

#[test]
fn a_long_price_note_does_not_widen_the_details() {
    let mut screen = Screen::with_stones(Settings::default());
    let before = screen.find("Trade");
    screen.state().entries[0].item.note = Some("~price 1 greater-orb-of-transmutation and then some more words".into());
    screen.wait();
    assert_eq!(screen.find("Trade").x, before.x);
}

#[test]
fn listings_scroll_evenly_to_the_last_one() {
    let mut screen = Screen::with_stones(Settings::default());
    let table = screen.find("Listed") + vec2(-100.0, 60.0);
    let last = |screen: &Screen| screen.texts.iter().filter(|(t, _)| t == "42").map(|(_, r)| r.center().y).fold(0.0, f32::max);
    screen.frame(vec![Event::PointerMoved(table)]);
    for _ in 0..100 {
        let delta = vec2(0.0, -8.0);
        screen.frame(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, modifiers: Modifiers::NONE }]);
    }
    screen.wait();
    assert!(screen.sees("31"), "the most expensive listing");
    let footer = screen.find("Newest").y;
    assert!(footer - last(&screen) < 80.0, "no gap below the last listing");
}

#[test]
fn the_stone_stays_in_sight_when_its_price_moves_it() {
    let mut screen = Screen::with_stones(Settings { sort: Sort::Price, ..Default::default() });
    let mut state = screen.state();
    let (listings, spec) = state.entries[0].result.as_ref().map(|r| (r.listings.clone(), r.spec.clone())).unwrap();
    for i in 0..20 {
        assert!(state.add(&format!("Item Class: Waystones\nRarity: Rare\nDear {i}\nWaystone (Tier 15)\n--------\nPack Size: +20%\n")));
    }
    let settings = state.settings.clone();
    let rates = state.rates.clone().unwrap();
    let result = |factor: f64| {
        let times = |l: &Arc<Listing>| Arc::new(Listing { amount: l.amount * factor, ..Listing::clone(l) });
        let listings: Vec<Arc<Listing>> = listings.iter().map(times).collect();
        let estimate = estimate(&listings, &[], &rates, &settings, 0);
        PriceResult {
            spec: spec.clone(),
            own: Vec::new(),
            url: String::new(),
            total: None,
            stage: 0,
            estimate,
            listings,
            found_at: Instant::now(),
        }
    };
    for entry in state.entries.iter_mut().filter(|e| e.item.name.starts_with("Dear")) {
        (entry.status, entry.result) = (Status::Done, Some(result(5.0)));
    }
    assert!(state.add("Item Class: Waystones\nRarity: Rare\nCheap One\nWaystone (Tier 15)\n--------\nPack Size: +20%\n"));
    drop(state);
    screen.wait();
    let rows = |screen: &Screen| screen.texts.iter().filter(|(t, _)| t == "Cheap One").count();
    assert_eq!(rows(&screen), 2, "in the list and in the details");
    let mut state = screen.state();
    (state.entries[0].status, state.entries[0].result) = (Status::Done, Some(result(0.5)));
    drop(state);
    for _ in 0..20 {
        screen.wait(); // the list scrolls smoothly
    }
    assert_eq!(rows(&screen), 2);
}

#[test]
fn a_panel_dragged_during_the_settings_can_be_put_back() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Panel");
    screen.app.change_settings(|s| (s.side, s.free_position) = (Side::Free, Some([10, 10])));
    screen.wait();
    screen.click("Where I leave it");
    screen.click("Beside the inventory");
    screen.click("Save");
    assert_eq!(screen.state().settings.side, Side::Right);

    // A choice that is not saved yet stays, and the original place can be chosen after it.
    screen.open_settings("Panel");
    screen.click("Beside the inventory");
    screen.click("On the side of the cursor");
    screen.app.change_settings(|s| s.side = Side::Free);
    screen.wait();
    screen.click("On the side of the cursor");
    screen.click("Beside the inventory");
    screen.click("Save");
    assert_eq!(screen.state().settings.side, Side::Right);
}

#[test]
fn defaults_come_back_except_what_is_personal() {
    let warn_mods = std::collections::BTreeSet::from(["Monsters are #% Armoured".to_string()]);
    let personal = Settings { league: "Standard".into(), account: "Me".into(), warn_mods, ..Default::default() };
    let changed = Settings { compare_by: vec!["pack".into()], sort: Sort::Kind, undercut: 10, ..personal.clone() };
    let mut screen = Screen::with_stones(changed);
    screen.open_settings("Pricing");
    screen.click("Reset to defaults");
    screen.click("Save");
    assert_eq!(screen.state().settings, personal);
}

#[test]
fn cancel_discards_everything() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Panel");
    screen.click("Abyss");
    screen.click("Compact list");
    screen.click("Cancel");
    assert_eq!(screen.state().settings, Settings::default());
}

#[test]
fn saved_choices_reach_the_settings() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Pricing");
    screen.click("Quick sale");
    screen.click("Leave out suspiciously cheap listings");
    screen.click("Search");
    screen.click("Detected automatically");
    screen.click("Hardcore");
    screen.click("Save");
    let state = screen.state();
    let s = &state.settings;
    assert_eq!((s.price_target, s.skip_bait, s.league.as_str()), (crate::settings::PriceTarget::Quick, false, "Hardcore"));
}

#[test]
fn proxies_are_added_and_removed() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Proxies");
    assert!(!screen.sees("Use my own connection too"));
    screen.click(super::proxies::EXAMPLE);
    screen.frame(vec![Event::Paste("10.0.0.1:80:me:secret\nwrong\nsocks5://10.0.0.2:1080\n".into())]);
    screen.wait();
    screen.click("Add");
    screen.wait();
    let proxies = |screen: &Screen| screen.state().settings.proxies.clone();
    assert_eq!(proxies(&screen), ["http://me:secret@10.0.0.1:80", "socks5://10.0.0.2:1080"]);
    // The wrong line stays to be corrected, and passwords are never shown.
    assert!(screen.sees("wrong") && screen.sees("10.0.0.1:80: loading…"));
    assert!(!screen.texts.iter().any(|(t, _)| t.contains("secret")));
    let unused = vec![("socks5://10.0.0.2:1080".to_string(), "already used by another line")];
    screen.state().network = Network { unused, ..Default::default() };
    screen.wait();
    assert!(screen.sees("10.0.0.2:1080: already used by another line"));

    // It would be lost, so Save waits for a decision.
    assert!(screen.sees("Press Add on the Proxies tab, or clear the field there"));
    screen.click("Save");
    assert!(screen.sees("wrong"));

    // They are in use before the settings are saved, and stay when they are not.
    screen.click("Use my own connection too");
    screen.click("Cancel");
    screen.wait();
    assert!(!screen.state().settings.own_connection && proxies(&screen).len() == 2);

    screen.open_settings("Proxies");
    screen.click("Reset to defaults");
    screen.click("Save");
    screen.wait();
    assert_eq!(proxies(&screen).len(), 2);
    screen.open_settings("Proxies");
    screen.click("Remove all");
    screen.wait();
    // Without proxies the own connection is needed again.
    assert!(proxies(&screen).is_empty() && screen.state().settings.own_connection);

    // More than can be used are not taken.
    screen.click(super::proxies::EXAMPLE);
    let many: Vec<String> = (0..103).map(|n| format!("10.0.1.{n}:80")).collect();
    screen.frame(vec![Event::Paste(many.join("\n"))]);
    screen.wait();
    screen.click("Add");
    screen.wait();
    assert_eq!(proxies(&screen).len(), 100);
    assert!(screen.sees("Press Add on the Proxies tab, or clear the field there"), "the rest stays in the field");
}

#[test]
fn the_footer_tells_what_the_queue_waits_for() {
    let mut screen = Screen::with_stones(Settings::default());
    let later = Instant::now() + Duration::from_secs(59);
    let route = |health, limited_until| RouteStatus {
        source: "http://10.0.0.1:80".into(),
        name: "10.0.0.1:80".into(),
        health,
        limited_until,
        usage: Vec::new(),
    };
    let down = Health::Down { until: later, why: "no connection".into() };
    screen.state().waiting_until = Some(later);
    let mut footer = |routes| {
        screen.state().network = Network { routes, ..Default::default() };
        screen.wait();
        let starts = ["Trade limit: ", "Next try in ", "Checking the proxies, "];
        starts.into_iter().filter(|start| screen.texts.iter().any(|(t, _)| t.starts_with(start))).collect::<Vec<_>>()
    };
    let used_up = || route(Health::Works, Some(later));
    assert_eq!(footer(vec![used_up()]), ["Trade limit: "]);
    assert_eq!(footer(vec![used_up(), route(down.clone(), None)]), ["Trade limit: "]);
    assert_eq!(footer(vec![route(down, None)]), ["Next try in "]);
    assert_eq!(footer(vec![route(Health::Checking, None)]), ["Checking the proxies, "]);
    assert_eq!(footer(vec![used_up(), route(Health::Checking, None)]), ["Checking the proxies, "]);
}

#[test]
fn a_private_league_needs_its_number() {
    let mut screen = Screen::with_stones(Settings { league: "Standard".into(), ..Default::default() });
    screen.open_settings("Search");
    screen.click("Standard");
    screen.click("Private league…");
    assert!(screen.sees("The name of a private league ends with its number, for example (PL12345)"));
    assert!(screen.sees("Exactly as it is written on the trade site"));
    screen.click("Cancel");
    assert_eq!(screen.state().settings.league, "Standard");
}

/// A route in every state there is, with the longest texts.
fn every_state() -> Network {
    let source = "http://a.very.long.name.of.a.proxy.example.com:8080";
    let later = Instant::now() + Duration::from_secs(3500);
    let down = Health::Down { until: later, why: "this is not an HTTP proxy, or it is out of order".into() };
    let usage = |used, max, period| Usage { max, period, ends: vec![later; used] };
    let usage = vec![usage(5, 5, 10), usage(599, 600, 21600)];
    let route = |source: &str, health, limited_until, usage| RouteStatus {
        source: source.into(),
        name: if source.is_empty() { "Your own connection".into() } else { source[7..].into() },
        health,
        limited_until,
        usage,
    };
    let list = "https://example.com/list";
    let routes = vec![
        route("", Health::Works, Some(later), usage.clone()),
        route(source, down, None, usage),
        route(list, Health::Checking, None, Vec::new()),
        route(list, Health::Works, None, Vec::new()),
    ];
    Network { routes, failed_lists: vec![(list.into(), "the address was not found".into())], unused: Vec::new() }
}

/// egui writes a warning over the panel when two widgets have the same id, and a text that is too
/// wide is cut off by the edge.
#[test]
fn every_page_fits_in_every_look() {
    for compact in [false, true] {
        for (theme, height) in [(ThemeName::Ember, 820.0), (ThemeName::Slate, 540.0), (ThemeName::Abyss, 1400.0)] {
            let mut warn_mods = std::collections::BTreeSet::new();
            warn_mods.insert("Monsters are #% Armoured".to_string());
            let proxies = vec!["http://a.very.long.name.of.a.proxy.example.com:8080".into(), "https://example.com/list".into()];
            let mut screen = Screen::with_stones(Settings { compact, theme, warn_mods, proxies, ..Default::default() });
            screen.state().network = every_state();
            screen.size.y = height;
            screen.wait();
            let mut pages = vec![screen.texts.clone()];
            screen.click("Modifiers 1");
            pages.push(screen.texts.clone());
            // Every type of tablets, and the longest names of their modifiers.
            for tablet in crate::item::table::types() {
                assert!(screen.state().add(&TABLET.replace("Breach Tablet", tablet.name())));
            }
            screen.wait();
            pages.push(screen.texts.clone());
            let mut priced = Screen::with_tablet(screen.state().settings.clone());
            priced.size.y = height;
            priced.wait();
            pages.push(priced.texts.clone());
            priced.click("Modifiers 4");
            pages.push(priced.texts.clone());
            for tab in ["Search", "Pricing", "Panel", "Hotkeys", "Proxies"] {
                screen.open_settings(tab);
                pages.push(screen.texts.clone());
            }
            for (text, place) in pages.iter().flatten() {
                assert!(!text.contains("use of"), "{text}");
                assert!(place.left() >= 0.0 && place.right() <= SIZE.x - 4.0, "{text:?} at {place:?}");
            }
        }
    }
}
