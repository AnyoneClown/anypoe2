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
    screen.click("Cancel");
    assert_eq!(screen.state().settings.league, "Standard");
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
