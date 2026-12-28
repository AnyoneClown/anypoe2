//! The five pages by their names, and what is said below every name.

use super::*;
use app::Log;
use journal::{Played, Reached, Run};
use settings::SavedRegex;

const NAMES: [&str; 5] = ["Prices", "Shop", "Maps", "XP", "Regex"];

#[test]
fn every_page_is_found_by_its_name() {
    let mut screen = Screen::with_stones(Settings::default());
    let places = NAMES.map(|name| screen.find(name));
    let pages = [("Shop", "Sales"), ("Maps", "30 days"), ("XP", "Which level?"), ("Regex", "Paste a regex"), ("Prices", "Sort")];
    for (name, what) in pages {
        screen.click(name);
        assert!(screen.sees(what), "{name}: {:?}", screen.texts);
        // An open one is written thicker, but it begins at the same place.
        let moved = NAMES.iter().zip(places).filter(|(name, place)| (screen.find(name).x - place.x).abs() > 3.0).count();
        assert_eq!(moved, 0);
    }
}

#[test]
fn the_tabs_tell_what_is_going_on() {
    let mut screen = Screen::new(Settings::default());
    for text in ["Ctrl+Q", "not checked", "no log yet", "no level yet", "none saved"] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    let now = unix_now();
    let run = |ago: i64| Run { started: now - ago, ended: now - ago + 100, seconds: 100, is_map: true, ..Run::default() };
    let mut state = screen.state();
    state.maps.log = Log::Read;
    let levels = vec![Reached { level: 95, at: now - 5 * 86_400, who: 0 }];
    state.maps.played = Played { runs: vec![run(4 * 86_400), run(3 * 86_400)], levels, ..Played::default() }.into();
    state.settings.regexes = vec![SavedRegex::new("Safe", "one").unwrap()];
    drop(state);
    screen.wait();
    for text in ["2 played", "level 95", "1 saved"] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
}

#[test]
fn a_page_stays_as_it_was_left() {
    let mut screen = Screen::new(Settings { account: "Me#1234".into(), ..Settings::default() });
    screen.click("Shop");
    screen.click("Sales");
    assert!(screen.sees("No sales yet"));
    screen.click("Prices");
    screen.click("Shop");
    assert!(screen.sees("No sales yet"));
}

#[test]
fn a_page_that_was_opened_once_is_nothing_new() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Shop");
    assert!(screen.state().settings.seen_pages.is_empty(), "it was there before the tabs");
    screen.click("Maps");
    screen.click("XP");
    let seen: Vec<_> = screen.state().settings.seen_pages.iter().cloned().collect();
    assert_eq!(seen, ["maps", "xp"]);
    assert!(!screen.state().entries[0].is_outdated(), "it has nothing to do with the prices");
    let before = screen.app.shared.revision();
    screen.click("Maps");
    assert_eq!(screen.app.shared.revision(), before, "nothing is written the second time");
}

#[test]
fn nothing_else_opens_while_something_is_being_written() {
    let mut screen = Screen::new(Settings::default());
    screen.click("Regex");
    screen.click("Paste a regex");
    assert!(!screen.sees("Prices") && !screen.sees("Maps"));
    screen.click("Cancel");
    assert!(screen.sees("Prices"));
    screen.open_settings("Panel");
    assert!(!screen.sees("Prices"));
    screen.click("Cancel");
    assert!(screen.sees("Paste a regex"), "the settings go back to where they were opened");
}
