//! The settings: what Save, Cancel and the reset do, and the choice of the league.

use super::*;

#[test]
fn a_place_chosen_by_dragging_is_kept_until_everything_is_reset() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Panel");
    // The panel is dragged by its title while the page is open.
    screen.app.change_settings(|s| s.free_position = Some([10, 20]));
    screen.wait();
    screen.click("Compact list");
    screen.click("Save");
    let saved = screen.state().settings.clone();
    assert_eq!((saved.free_position, saved.compact), (Some([10, 20]), true));
    screen.open_settings("Panel");
    screen.click("Reset to defaults");
    screen.click("Cancel");
    assert_eq!(screen.state().settings.free_position, Some([10, 20]));
    // What is done last counts.
    screen.open_settings("Panel");
    screen.click("Reset to defaults");
    screen.app.change_settings(|s| s.free_position = Some([30, 40]));
    screen.click("Save");
    assert_eq!(screen.state().settings.free_position, Some([30, 40]));
    screen.open_settings("Panel");
    screen.click("Reset to defaults");
    screen.click("Save");
    assert_eq!(screen.state().settings.free_position, None);
}

#[test]
fn the_clock_over_the_game_is_reset_too() {
    let place = Some([300, 200]);
    let mut screen = Screen::with_stones(Settings { clock: true, clock_place: place, ..Settings::default() });
    screen.open_settings("Panel");
    screen.click("Compact list");
    screen.click("Save");
    assert_eq!(screen.state().settings.clock_place, place);
    screen.open_settings("Panel");
    screen.click("Reset to defaults");
    screen.click("Save");
    let saved = screen.state().settings.clone();
    assert_eq!((saved.clock, saved.clock_place), (false, None));
}

#[test]
fn defaults_come_back_except_what_is_personal() {
    let warn_mods = std::collections::BTreeSet::from(["Monsters are #% Armoured".to_string()]);
    let personal = Settings { league: "Standard".into(), account: "Me".into(), warn_mods, details_open: true, ..Default::default() };
    let changed = Settings { compare_by: vec!["pack".into()], undercut: 10, ..personal.clone() };
    let mut screen = Screen::with_stones(changed);
    screen.open_settings("Pricing");
    screen.click("Reset to defaults");
    screen.click("Save");
    assert_eq!(screen.state().settings, personal);
}

#[test]
fn enter_in_a_field_saves_what_was_written() {
    let mut screen = Screen::with_stones(Settings::default());
    let write = |screen: &mut Screen, example: &str, text: &str| {
        screen.click(example);
        screen.frame(vec![Event::Text(text.into())]);
        screen.wait();
        screen.key(Key::Enter, Modifiers::NONE);
    };
    screen.open_settings("Search");
    write(&mut screen, "Name#1234", "Me#1");
    assert!(!screen.sees("Your account"), "the page is closed, as after Save");
    assert_eq!(screen.state().settings.account, "Me#1");
    // Nothing is lost when Escape follows by habit.
    screen.key(Key::Escape, Modifiers::NONE);
    assert_eq!(screen.state().settings.account, "Me#1");

    // What cannot be saved yet is not left either.
    screen.open_settings("Search");
    screen.click("Detected automatically");
    screen.click("Private league…");
    write(&mut screen, "Friends (PL12345)", "Friends");
    assert!(screen.sees("The name of a private league ends with its number, for example (PL12345)"));
    screen.frame(vec![Event::Text(" (PL1)".into())]);
    screen.wait();
    screen.key(Key::Enter, Modifiers::NONE);
    assert!(!screen.sees("Your account"));
    assert_eq!(screen.state().settings.league, "Friends (PL1)");
}

#[test]
fn cancel_discards_everything() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Panel");
    screen.click("Abyss");
    screen.click("Compact list");
    screen.click("Cancel");
    assert_eq!(screen.state().settings, Settings { details_open: true, ..Default::default() });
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
    assert_eq!((s.price_target, s.skip_bait, s.league.as_str()), (settings::PriceTarget::Quick, false, "Hardcore"));
}

#[test]
fn the_leagues_move_nothing_when_they_arrive() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Search");
    let before = screen.texts.clone();
    screen.state().leagues = vec!["Standard".into()];
    screen.wait();
    assert_eq!(screen.texts, before);
    screen.state().leagues.clear();
    screen.wait();
    screen.click("Detected automatically");
    screen.wait();
    assert!(screen.sees("The list has not loaded yet"), "why there is so little to choose from");
}

#[test]
fn a_private_league_needs_its_number() {
    let mut screen = Screen::with_stones(Settings { league: "Standard".into(), ..Default::default() });
    screen.open_settings("Search");
    screen.click("Standard");
    screen.click("Private league…");
    assert!(screen.sees("The name of a private league ends with its number, for example (PL12345)"));
    assert!(screen.sees("Exactly as it is written on the trade site"));
    // The name of the public one is not in the way of the new one.
    screen.click("Friends (PL12345)");
    screen.frame(vec![Event::Paste("Friends (PL1)".into())]);
    screen.wait();
    assert!(screen.sees("Friends (PL1)"), "{:?}", screen.texts);
    screen.click("Cancel");
    assert_eq!(screen.state().settings.league, "Standard");
    // One that is private already stays.
    screen.state().settings.league = "Friends (PL1)".into();
    screen.open_settings("Search");
    screen.click("Private league…");
    screen.click_at(screen.find("Private league…"));
    assert!(screen.sees("Friends (PL1)"));
}

#[test]
fn a_league_that_is_detected_later_does_not_get_into_the_field_of_a_private_one() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Search");
    screen.click("Detected automatically");
    screen.click("Private league…");
    screen.app.change_settings(|s| s.league = "Standard".into());
    screen.wait();
    assert!(screen.sees("Friends (PL12345)"), "the field is still empty: {:?}", screen.texts);
    screen.click("Cancel");
    assert_eq!(screen.state().settings.league, "Standard");
}

/// The program is in Standard only because there is no other league now, and it leaves for the next one.
#[test]
fn only_whoever_chooses_the_league_stays_in_it() {
    let mut screen = Screen::with_stones(Settings { league: "Standard".into(), league_is_stand_in: true, ..Default::default() });
    let is_stand_in = |screen: &Screen| screen.state().settings.league_is_stand_in;
    screen.open_settings("Pricing");
    screen.click("Reset to defaults");
    screen.click("Quick sale");
    screen.click("Save");
    assert!(is_stand_in(&screen), "that has nothing to do with the league");
    for (button, leaves) in [("Cancel", true), ("Save", false)] {
        screen.open_settings("Search");
        screen.click("Standard");
        screen.click("Standard"); // in the list that has opened
        screen.click(button);
        assert_eq!((is_stand_in(&screen), screen.state().settings.league.as_str()), (leaves, "Standard"));
    }
}

/// The page is open while the league ends, and the player wants to stay where the program has gone.
#[test]
fn a_league_that_comes_while_the_page_is_open_can_be_chosen_too() {
    for (is_clicked, leaves) in [(false, true), (true, false)] {
        let mut screen = Screen::with_stones(Settings { league: "Runes".into(), ..Default::default() });
        screen.open_settings("Search");
        screen.app.change_settings(|s| s.league = "Standard".into());
        screen.app.change_settings(|s| s.league_is_stand_in = true);
        screen.wait();
        if is_clicked {
            screen.click("Standard");
            screen.click("Standard"); // in the list that has opened
        }
        screen.click("Save");
        let state = screen.state();
        assert_eq!((state.settings.league.as_str(), state.settings.league_is_stand_in), ("Standard", leaves));
    }
}

/// The columns of the list, the marks in the details and the tab of the proxies take effect at once.
#[test]
fn what_changes_behind_the_page_stays_changed() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Pricing");
    screen.click("Quick sale");
    screen.app.change_settings(|s| {
        s.league = "Hardcore".into(); // the program has detected another one
        s.compare_by = vec!["pack".into()];
        s.warn_mods = ["Monsters are #% Armoured".to_string()].into();
        (s.ignored_mods, s.wanted_mods) = ([1].into(), [2].into());
        (s.proxies, s.own_connection) = (vec!["http://10.0.0.1:80".into()], false);
        (s.free_position, s.details_open) = (Some([10, 20]), false);
    });
    screen.state().settings.league_message = "Now comparing in Hardcore: Runes is over".into();
    screen.wait();
    let expected = Settings { price_target: settings::PriceTarget::Quick, ..screen.state().settings.clone() };
    screen.click("Search");
    let shown = screen.texts.iter().filter(|(text, _)| text == "Hardcore").count();
    assert_eq!(shown, 2, "in the title and in the field");
    screen.click("Save");
    assert_eq!(screen.state().settings, expected);
}

#[test]
fn a_click_on_the_number_beside_a_slider_changes_nothing() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Pricing");
    let number = screen.find("5");
    screen.click_at(number);
    assert_eq!(screen.app.settings.as_ref().unwrap().draft.sample, 5);
    // The track ends to the left of it, and a click there gives the most.
    screen.click_at(number - vec2(72.0, 0.0));
    assert_eq!(screen.app.settings.as_ref().unwrap().draft.sample, 10);
}

#[test]
fn the_settings_open_where_they_were_left() {
    let mut screen = Screen::new(Settings::default());
    for button in ["Save", "Cancel"] {
        screen.open_settings("Panel");
        screen.click(button);
        screen.app.apply(&screen.context.clone(), Action::OpenSettings);
        screen.wait();
        assert!(screen.sees("Look"));
        screen.click("Search");
        screen.click(button);
    }
}

#[test]
fn every_switch_is_one_stop_of_the_keyboard() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Pricing");
    // Before the first stop comes the last one: the switch at the end of the page, and before it the slider.
    let back = Modifiers { shift: true, ..Default::default() };
    screen.key(Key::Tab, Modifiers::NONE);
    screen.key(Key::Tab, back);
    screen.key(Key::Space, Modifiers::NONE);
    screen.key(Key::Tab, back);
    screen.key(Key::ArrowRight, Modifiers::NONE);
    let draft = &screen.app.settings.as_ref().unwrap().draft;
    assert_eq!((draft.skip_bait, draft.sample), (false, 6));
    // The arrows are for the slider alone, and Tab still leaves it.
    screen.key(Key::ArrowRight, Modifiers::NONE);
    screen.key(Key::ArrowRight, Modifiers::NONE);
    screen.key(Key::ArrowLeft, Modifiers::NONE);
    screen.key(Key::Tab, Modifiers::NONE);
    screen.key(Key::ArrowRight, Modifiers::NONE);
    screen.key(Key::Space, Modifiers::NONE);
    let draft = &screen.app.settings.as_ref().unwrap().draft;
    assert_eq!((draft.skip_bait, draft.sample), (true, 7));
}

#[test]
fn every_slider_goes_on_with_every_press() {
    for (tab, sliders) in [("Search", 6), ("Pricing", 2), ("Panel", 2)] {
        let mut screen = Screen::new(Settings::default());
        screen.size.y = 1600.0; // what is not on the screen has no place in the order of the keyboard
        screen.open_settings(tab);
        let press = |screen: &mut Screen, key: Key| {
            screen.key(key, Modifiers::NONE);
            let d = &screen.app.settings.as_ref().unwrap().draft;
            let values = [d.similarity, d.undercut, d.sample, d.scale, d.opacity].into_iter().chain(d.ignore_below.values().copied());
            (values.collect::<Vec<_>>(), screen.context.memory(|memory| memory.focused()))
        };
        let mut found = std::collections::BTreeSet::new();
        for _ in 0..40 {
            let (mut before, at) = press(&mut screen, Key::Tab);
            // One that is at its end already goes only the other way.
            for key in [Key::ArrowLeft, Key::ArrowRight] {
                let (first, second) = (press(&mut screen, key), press(&mut screen, key));
                if let Some(slider) = before.iter().zip(&first.0).position(|(old, new)| old != new) {
                    assert_eq!(second.1, at, "{tab}: the second press has left the slider");
                    found.insert(slider);
                    break;
                }
                before = second.0;
                screen.context.memory_mut(|memory| at.into_iter().for_each(|at| memory.request_focus(at)));
                screen.wait();
            }
        }
        assert_eq!(found.len(), sliders, "{tab}: {found:?}");
    }
}

#[test]
fn the_version_and_the_guide_are_in_the_settings() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Search");
    assert!(screen.sees(concat!("Version ", env!("CARGO_PKG_VERSION"))));
    screen.asked();
    screen.click("Guide");
    assert_eq!(screen.asked(), ["open https://github.com/AnyoneClown/anypoe2/blob/main/docs/guide.md"]);
}
