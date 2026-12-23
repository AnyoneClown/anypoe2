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
