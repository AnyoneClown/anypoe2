//! The page with the levels.

use super::*;
use app::Log;
use journal::{Experience, Happened, Moment, Played, Reached, Run};

const HOUR: i64 = 3600;

/// Twenty maps of three minutes on level 94 and ten on level 95, the last one just now.
fn page() -> Screen {
    let now = unix_now();
    let run = |i: i64| {
        let started = now - (30 - i) * 300;
        let (ended, stays) = (started + 180, vec![(started, started + 180)]);
        Run { name: "Augury".into(), level: 80, started, ended, seconds: 180, is_map: true, stays, ..Run::default() }
    };
    let mut runs: Vec<_> = (0..30).map(run).collect();
    runs[3].deaths = 2;
    let levels = vec![Reached { level: 94, at: now - 30 * 300 - 1, who: 0 }, Reached { level: 95, at: now - 10 * 300 - 1, who: 0 }];
    let mut screen = Screen::new(Settings::default());
    let mut state = screen.state();
    state.maps.log = Log::Read;
    state.maps.played = Played { runs, levels, tells_deaths: true, ..Played::default() }.into();
    drop(state);
    screen.wait();
    screen.click("XP");
    screen
}

/// So much of level 95.
fn share(share: f64) -> Experience {
    let start = Experience::at(95).unwrap();
    Experience::new(start.points() + (start.whole() as f64 * share).ceil() as u64).unwrap()
}

#[test]
fn before_a_look_it_tells_what_was_played() {
    let mut screen = page();
    for text in [
        "10 maps",
        "on level 95 so far",
        "30 min in maps",
        "One look tells how many are left to level 96",
        "What every level took",
        "Level 94",
        "20 maps, 1 h",
        "2 deaths",
    ] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    assert!(screen.sees("Point at the experience bar") && screen.sees("Q"));
    screen.state().settings.hotkey_add = String::new();
    screen.wait();
    assert!(screen.sees("Choose the first hotkey in the settings"));
}

#[test]
fn right_after_a_new_level_a_look_is_not_asked_for_yet() {
    let mut screen = page();
    let before = screen.texts.clone();
    let play = |maps: usize, screen: &mut Screen| {
        let mut state = screen.state();
        let mut played = (*state.maps.played).clone();
        played.levels[1].at = played.runs.get(30 - maps).map_or(unix_now(), |run| run.started - 1);
        state.maps.played = played.into();
        drop(state);
        screen.wait();
    };
    let (later, now) = ("After a few more maps one look tells how many are left", "One look tells how many are left to level 96");
    for maps in [0, 1, 4] {
        play(maps, &mut screen);
        assert!(screen.sees(later) && !screen.sees(now), "{maps}: {:?}", screen.texts);
    }
    play(5, &mut screen);
    assert!(screen.sees(now) && !screen.sees(later), "{:?}", screen.texts);
    play(10, &mut screen);
    assert!(screen.moved(&before).is_empty());
}

#[test]
fn one_look_tells_how_many_maps_are_left() {
    let mut screen = page();
    let before = screen.texts.clone();
    screen.state().maps.look(unix_now(), share(0.4));
    screen.wait();
    // The time that is left has the breaks in it, and the other ones have not.
    for text in [
        "≈ 15 maps",
        "to level 96",
        "40.0%",
        "1 h 15 min with breaks, 4.0% a map, 48.0% an hour",
        "seen just now",
        "10 maps on level 95, 30 min in maps",
        "time in maps, one block is one map",
    ] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    let moved: Vec<_> = screen.moved(&before);
    assert!(moved.is_empty(), "{moved:?}");
    screen.click("Prices");
    assert!(screen.sees("≈ 15 maps"), "the tab tells it on every page");
}

#[test]
fn the_longest_words_about_the_next_level_have_their_place() {
    // Up to two hours between the maps, which have brought hardly anything or nearly all of the level.
    for (pause, gained) in [(7000, 0.0999), (7000, 0.5), (3300, 0.888), (7000, 0.888)] {
        let mut screen = page();
        let mut state = screen.state();
        let mut played = (*state.maps.played).clone();
        let count = played.runs.len() as i64;
        for (run, i) in played.runs.iter_mut().zip(0..) {
            let started = run.started - (count - i) * pause;
            (run.started, run.ended, run.stays) = (started, started + 180, vec![(started, started + 180)]);
        }
        played.levels[1].at = played.runs[20].started - 1;
        played.levels[0].at = played.runs[0].started - 1;
        state.maps.look(unix_now() - 59 * 60, share(gained));
        state.maps.played = played.into();
        drop(state);
        screen.wait();
        let place =
            |part: &str| screen.texts.iter().find(|(text, _)| text.contains(part)).unwrap_or_else(|| panic!("{part}: {:?}", screen.texts));
        let (words, seen) = (place(" with breaks, "), place("seen 59 min ago"));
        assert!(words.1.right() + 10.0 < seen.1.left() && words.0.contains(" an hour"), "{words:?} {seen:?}");
    }
}

#[test]
fn a_death_after_the_look_asks_for_another_one() {
    let mut screen = page();
    screen.state().maps.look(unix_now() - 700, share(0.4));
    let mut state = screen.state();
    let mut played = (*state.maps.played).clone();
    for number in [28, 29] {
        played.runs[number].deaths = 1;
        played.runs[number].moments = vec![Moment { at: 60, what: Happened::Death }];
    }
    state.maps.played = played.into();
    drop(state);
    screen.wait();
    assert!(screen.sees("2 deaths since, seen 11 min ago") && screen.sees("2 deaths"), "{:?}", screen.texts);
    let place = |part: &str| screen.texts.iter().find(|(text, _)| text.contains(part)).unwrap().1;
    assert!(place(" a map").right() + 20.0 < place("since, seen").left(), "they are on the same line");
}

#[test]
fn the_last_level_has_no_next_one() {
    let mut screen = page();
    let mut state = screen.state();
    let mut played = (*state.maps.played).clone();
    played.levels[0].level = 99;
    played.levels[1].level = 100;
    state.maps.played = played.into();
    drop(state);
    screen.wait();
    assert!(screen.sees("on the last level") && screen.sees("Level 99"), "{:?}", screen.texts);
    assert!(!screen.texts.iter().any(|(text, _)| text.contains("101")), "{:?}", screen.texts);
}

#[test]
fn a_long_hotkey_has_its_place() {
    let mut screen = page();
    screen.state().settings.hotkey_add = "Ctrl+Alt+Shift+F12".into();
    screen.wait();
    let place = |part: &str| screen.texts.iter().find(|(text, _)| text == part).unwrap().1;
    assert!(place("Point at the experience bar").right() < place("Ctrl").left(), "{:?}", screen.texts);
}

#[test]
fn a_level_nobody_knows_has_no_numbers() {
    let mut screen = Screen::new(Settings::default());
    screen.click("XP");
    assert!(screen.sees("Which level?") && !screen.sees("What every level took"));
}

#[test]
fn after_an_early_look_it_says_when_another_one_is_enough() {
    let mut screen = page();
    // Two of the ten maps were played before it.
    screen.state().maps.look(unix_now() - 8 * 300 - 10, share(0.08));
    screen.wait();
    assert!(screen.sees("One look tells how many are left to level 96"), "{:?}", screen.texts);
    screen.state().maps.look(unix_now(), share(0.4));
    screen.wait();
    assert!(screen.sees("≈ 15 maps") && !screen.sees("One look tells how many are left to level 96"));
}

#[test]
fn a_new_level_is_promised_only_when_the_log_can_tell_it() {
    let mut screen = Screen::new(Settings::default());
    screen.click("XP");
    let (both, one) = ("The next new level tells it, or one look at the experience", "One look at the experience tells it");
    assert!(screen.sees(one) && !screen.sees(both) && screen.sees("The levels come from the log of the game"));
    let known = |log: Log, is_english: bool, screen: &mut Screen| {
        let mut state = screen.state();
        state.maps.log = log;
        state.maps.played = Played { tells_deaths: is_english, ..Played::default() }.into();
        drop(state);
        screen.wait();
    };
    known(Log::Read, true, &mut screen);
    assert!(screen.sees(both) && !screen.sees(one));
    known(Log::Read, false, &mut screen);
    assert!(screen.sees(one) && !screen.sees(both));
    known(Log::Failed("access denied".into()), true, &mut screen);
    assert!(screen.sees(one) && screen.sees("The log of the game cannot be read: access denied"), "{:?}", screen.texts);
}

#[test]
fn a_look_a_long_time_ago_still_counts() {
    let mut screen = Screen::new(Settings::default());
    screen.state().maps.look(unix_now() - 30 * HOUR, share(0.4));
    screen.click("XP");
    assert!(
        screen.sees("0 maps") && screen.sees("seen 1 d ago") && screen.sees("After a few more maps another look tells how many are left"),
        "{:?}",
        screen.texts
    );
}
