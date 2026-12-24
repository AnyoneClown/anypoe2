//! The page with the maps of this session and of the last days, and with the experience.

use super::*;
use app::Log;
use journal::{Experience, Played, Run};

/// This sign in the title has no words.
const MAPS: Pos2 = Pos2::new(358.0, 17.0);
const HOUR: i64 = 3600;

/// It ended so many seconds ago.
fn run(name: &str, level: u32, ago: i64, seconds: u32) -> Run {
    let ended = unix_now() - ago;
    Run { name: name.into(), level, started: ended - seconds as i64, ended, seconds, deaths: 0, is_map: true }
}

/// From the first to the last one. `inside`: the player is still in the last one.
fn played(screen: &mut Screen, runs: Vec<Run>, inside: bool) {
    let mut state = screen.state();
    let inside_since = inside.then(|| runs.last().unwrap().started);
    state.maps.log = Log::Read;
    state.maps.played = Played { runs, is_inside: inside, inside_since, tells_deaths: true }.into();
    drop(state);
    screen.wait();
}

fn page(runs: Vec<Run>, inside: bool) -> Screen {
    let mut screen = Screen::new(Settings::default());
    played(&mut screen, runs, inside);
    screen.click_at(MAPS);
    screen
}

fn three() -> Vec<Run> {
    vec![run("Augury", 80, 900, 100), run("Headland", 80, 600, 140), run("Seepage", 81, 60, 200)]
}

#[test]
fn the_maps_of_this_session_are_counted() {
    let screen = page(three(), false);
    for text in ["Maps", "This session", "3", "maps", "2:20", "usual map", "0", "deaths", "Augury", "1:40", "Seepage", "3:20"] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    assert!(screen.find("Seepage").y < screen.find("Augury").y, "the newest is the first one");
}

#[test]
fn the_map_the_player_is_in_is_not_counted_yet() {
    let mut runs = three();
    runs[1].deaths = 1;
    runs.push(run("Bluff", 79, 0, 0));
    let screen = page(runs, true);
    assert!(screen.sees("3") && screen.sees("Bluff") && screen.sees("now") && screen.sees("2:20"));
    assert!(screen.sees("death") && screen.sees("1 death"));
    assert!(screen.next_frame <= Duration::from_secs(1), "its clock goes on");
}

#[test]
fn nothing_is_drawn_every_second_between_the_maps() {
    let screen = page(three(), false);
    assert!(screen.next_frame > Duration::from_secs(1));
}

#[test]
fn without_a_log_it_says_what_to_do() {
    let mut screen = Screen::new(Settings::default());
    screen.click_at(MAPS);
    assert!(screen.sees("Start the game once"));
    screen.state().maps.log = Log::Read;
    screen.wait();
    assert!(screen.sees("No maps yet"));
    screen.state().maps.log = Log::Failed("access denied".into());
    screen.wait();
    assert!(screen.sees("The log cannot be read") && screen.sees("The log of the game cannot be read: access denied"));
}

#[test]
fn the_experience_tells_how_to_look_at_it() {
    let mut screen = page(three(), false);
    assert!(screen.sees("Experience") && screen.sees("Hold the cursor on the experience bar and press Ctrl+Q"));
    let now = unix_now();
    screen.state().maps.look(now - 1200, Experience::new(2_891_637_000).unwrap());
    screen.wait();
    assert!(screen.sees("Level 95") && screen.sees("look again after a few maps"));
    screen.state().maps.look(now - 30, Experience::new(2_958_905_000).unwrap());
    screen.wait();
    assert!(screen.sees("+28.6% in 3 maps, 9.5% each"), "{:?}", screen.texts);
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("next level: ≈ 7 maps")));
}

#[test]
fn a_long_break_ends_the_session() {
    let old = |name: &str, ago: i64| run(name, 80, ago, 120);
    let screen = page(vec![old("Augury", 5 * HOUR), old("Headland", 4 * HOUR)], false);
    assert!(screen.sees("Last session") && screen.sees("Headland") && !screen.sees("This session"));
}

#[test]
fn the_days_tell_which_maps_go_best() {
    let mut runs: Vec<_> = (0..10).map(|i| run("Augury", 80, (60 - i) * HOUR, 100 + i as u32)).collect();
    runs[4].deaths = 2;
    runs[5].deaths = 1;
    runs.push(run("Crypt", 72, 40 * HOUR, 300)); // one map of a level tells nothing
    runs.extend(three());
    let mut screen = page(runs, false);
    screen.click("30 days");
    for text in ["Which maps go best", "80", "T16", "12", "17%", "Sessions", "3 maps"] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    assert!(!screen.sees("72") && !screen.sees("81"));
}

#[test]
fn the_clock_over_the_game_is_a_button() {
    let mut screen = page(three(), false);
    screen.click("Clock over the game: off");
    assert!(screen.state().settings.clock && screen.sees("Clock over the game: on"));
    screen.click("Clock over the game: on");
    assert!(!screen.state().settings.clock);
}

#[test]
fn every_way_back_leads_to_the_list() {
    let mut screen = page(three(), false);
    screen.click("Back to the list");
    assert!(!screen.sees("This session") && screen.sees("Sort"));
    screen.click_at(MAPS);
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Sort"));
    // The cross leaves only the page.
    screen.click_at(MAPS);
    screen.click_at(egui::pos2(SIZE.x - 14.0, 17.0));
    assert!(screen.sees("Sort") && !screen.is_closed);
    // So does a press in the game that asks for the details of an item.
    screen.click_at(MAPS);
    screen.state().details_asked += 1;
    screen.wait();
    assert!(screen.sees("Sort"));
}

#[test]
fn nothing_moves_when_the_next_map_begins() {
    let mut screen = page(three(), false);
    let before = screen.find("usual map");
    let bar = screen.find("Experience");
    let mut runs = three();
    runs.push(run("Bluff", 79, 0, 0));
    played(&mut screen, runs, true);
    assert_eq!((screen.find("usual map"), screen.find("Experience")), (before, bar));
}
