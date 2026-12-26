//! The page with the maps of this session and of the last days.

use super::*;
use app::Log;
use journal::{Happened, Moment, Played, Run};

const HOUR: i64 = 3600;

/// It ended so many seconds ago.
fn run(name: &str, level: u32, ago: i64, seconds: u32) -> Run {
    let ended = unix_now() - ago;
    let started = ended - seconds as i64;
    Run { name: name.into(), level, started, ended, seconds, is_map: true, stays: vec![(started, ended)], ..Run::default() }
}

/// From the first to the last one. `inside`: the player is still in the last one.
fn played(screen: &mut Screen, runs: Vec<Run>, inside: bool) {
    let mut state = screen.state();
    let inside_since = inside.then(|| runs.last().unwrap().started);
    state.maps.log = Log::Read;
    state.maps.played = Played { runs, is_inside: inside, inside_since, tells_deaths: true, ..Played::default() }.into();
    drop(state);
    screen.wait();
}

fn page(runs: Vec<Run>, inside: bool) -> Screen {
    let mut screen = Screen::new(Settings::default());
    played(&mut screen, runs, inside);
    screen.click("Maps");
    screen
}

fn three() -> Vec<Run> {
    vec![run("Augury", 80, 900, 100), run("Headland", 80, 600, 140), run("Seepage", 81, 60, 200)]
}

#[test]
fn the_maps_of_this_session_are_counted() {
    let screen = page(three(), false);
    // The first one began 1000 seconds ago, and 440 of them were spent in the maps.
    let words = ["3", "maps", "2:20", "usual map", "4:10", "between maps", "7 min", "in maps", "In the hideout 9 min"];
    for text in ["This session", "Augury", "1:40", "Seepage", "3:20"].into_iter().chain(words) {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    assert!(screen.find("Seepage").y < screen.find("Augury").y, "the newest is the first one");
}

#[test]
fn a_game_that_is_not_english_does_not_tell_when_nobody_is_there() {
    let mut screen = page(three(), false);
    for (is_english, hint) in [
        (true, "Without the hideout, and without the time away from the keyboard"),
        (false, "Without the hideout. The time away from the keyboard is left out only when the game is in English"),
    ] {
        let known = Played { tells_deaths: is_english, ..(*screen.state().maps.played).clone() };
        screen.state().maps.played = known.into();
        screen.wait();
        screen.hover(screen.find("in maps"));
        assert!(screen.sees(hint), "{:?}", screen.texts);
        screen.frame(vec![Event::PointerMoved(egui::pos2(200.0, 860.0))]);
    }
}

#[test]
fn the_map_the_player_is_in_is_not_counted_yet() {
    let mut runs = three();
    runs[1].deaths = 1;
    runs.push(run("Bluff", 79, 0, 0));
    let screen = page(runs, true);
    assert!(screen.sees("3") && screen.sees("Bluff") && screen.sees("now") && screen.sees("2:20"));
    assert!(screen.sees("1 death"));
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
    screen.click("Maps");
    assert!(screen.sees("Start the game once"));
    screen.state().maps.log = Log::Read;
    screen.wait();
    assert!(screen.sees("No maps yet"));
    screen.state().maps.log = Log::Failed("access denied".into());
    screen.wait();
    assert!(screen.sees("The log cannot be read") && screen.sees("The log of the game cannot be read: access denied"));
}

#[test]
fn a_map_opens_with_a_click_and_closes_with_the_same() {
    let mut runs = three();
    runs[1].bosses = &["Tycho, the Black Praetor"];
    runs[1].moments = vec![Moment { at: 53, what: Happened::Delirium }, Moment { at: 100, what: Happened::Death }];
    runs[1].deaths = 1;
    // The same map some days ago.
    runs.insert(0, run("Headland", 79, 100 * HOUR, 90));
    let mut screen = page(runs, false);
    assert!(screen.sees("Tycho, 1 death, Delirium"), "{:?}", screen.texts);
    let before = screen.texts.clone();
    screen.click("Headland");
    let words = ["0:53", "a mirror was touched", "1:40", "You died", "Tycho, the Black Praetor", "boss of this map", "You left"];
    for text in ["Headland in the last 30 days", "your usual 1:55", "quickest", "1:30"].into_iter().chain(words) {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    // Only the hours below the line of the session go on, as time does.
    let moved: Vec<_> = screen.moved(&before).into_iter().filter(|text| text.find(':') != Some(2)).collect();
    assert!(moved.is_empty(), "{moved:?}");
    // Another one takes its place.
    screen.click("Augury");
    assert!(screen.sees("Augury in the last 30 days") && !screen.sees("You died"));
    screen.click("Augury");
    assert!(!screen.sees("You left"));
    screen.click("Headland");
    // The title of the details is drawn before the rows.
    let title = screen.texts.iter().find(|(text, _)| text == "Headland").unwrap().1.center();
    let cross = egui::pos2(SIZE.x - 21.0, title.y);
    screen.click_at(cross);
    assert!(!screen.sees("You left"), "the cross closes it too");
    // The second click of a double click is not meant for what the first one has put under the mouse.
    screen.double_click(screen.find("Headland"));
    assert!(screen.sees("You left"));
    screen.double_click(cross);
    assert!(!screen.sees("You left"));
}

#[test]
fn a_double_click_on_the_cross_opens_no_other_map() {
    let mut screen = page((0..30).map(|i| run(&format!("Map {i}"), 80, 9000 - i * 300, 100)).collect(), false);
    screen.click("Map 29");
    let title = screen.texts.iter().find(|(text, _)| text == "Map 29").unwrap().1.center();
    screen.double_click(egui::pos2(SIZE.x - 21.0, title.y));
    assert!(!screen.sees("You left"), "there is a row now where the cross was");
}

#[test]
fn a_map_far_below_is_seen_when_it_is_opened() {
    let mut screen = page((0..30).map(|i| run(&format!("Map {i}"), 80, 9000 - i * 300, 100)).collect(), false);
    let last = screen.texts.iter().filter(|(text, _)| text.starts_with("Map ")).max_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    let name = last.unwrap().0.clone();
    screen.click(&name);
    let rows = screen.texts.iter().filter(|(text, _)| *text == name).count();
    assert_eq!(rows, 2, "the row and the title of the details: {:?}", screen.texts);
}

#[test]
fn a_long_break_ends_the_session() {
    let old = |name: &str, ago: i64| run(name, 80, ago, 120);
    let screen = page(vec![old("Augury", 5 * HOUR), old("Headland", 4 * HOUR)], false);
    assert!(screen.sees("Last session") && screen.sees("Headland") && !screen.sees("This session"));
}

#[test]
fn the_days_tell_which_level_goes_best_and_what_was_there() {
    let mut runs: Vec<_> = (0..10).map(|i| run("Augury", 80, (60 - i) * HOUR, 100 + i as u32)).collect();
    runs[4].deaths = 2;
    runs[5].deaths = 1;
    for run in &mut runs[..4] {
        run.moments = vec![Moment { at: 5, what: Happened::Ritual }];
    }
    runs.push(run("Crypt", 72, 40 * HOUR, 300)); // one map of a level tells nothing
    runs.extend(three());
    let mut screen = page(runs, false);
    screen.click("30 days");
    for text in ["14", "3", "deaths", "Area level", "80", "T16", "12", "2", "What was in them", "Ritual", "4"] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    assert!(!screen.sees("72") && !screen.sees("81"));
    screen.click("This session");
    assert!(screen.sees("Seepage"));
}

#[test]
fn the_clock_over_the_game_has_a_switch() {
    let mut screen = page(three(), false);
    let switch = egui::pos2(SIZE.x - 28.0, SIZE.y - 29.0);
    screen.click_at(switch);
    assert!(screen.state().settings.clock && screen.sees("map 3"));
    let place = screen.find("Clock over the game");
    screen.state().notify("Something to read");
    screen.wait();
    assert!(screen.sees("Something to read") && screen.find("Clock over the game") == place);
    screen.click_at(switch);
    assert!(!screen.state().settings.clock);
}

#[test]
fn every_way_back_leads_to_the_list() {
    let mut screen = page(three(), false);
    screen.click("Prices");
    assert!(!screen.sees("This session") && screen.sees("Sort"));
    screen.click("Maps");
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Sort"));
    // The cross leaves only the page.
    screen.click("Maps");
    screen.click_at(egui::pos2(SIZE.x - 14.0, 17.0));
    assert!(screen.sees("Sort") && !screen.is_closed);
    // So does a press in the game that asks for the details of an item.
    screen.click("Maps");
    screen.state().details_asked += 1;
    screen.wait();
    assert!(screen.sees("Sort"));
}

#[test]
fn the_clock_does_not_move_with_the_seconds() {
    let left = |seconds: u32, shown: &str| {
        let screen = page(vec![run("Augury", 80, 60, seconds)], false);
        // It is also in the row of the map, which is above it.
        let clock = screen.texts.iter().filter(|(text, _)| text == shown).max_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        clock.unwrap().1.left()
    };
    assert_eq!(left(71, "1:11"), left(84, "1:24"));
}

#[test]
fn nothing_moves_when_the_next_map_begins() {
    let mut screen = page(three(), false);
    let before = screen.find("usual map");
    let clock = screen.find("Clock over the game");
    let mut runs = three();
    runs.push(run("Bluff", 79, 0, 0));
    played(&mut screen, runs, true);
    assert_eq!((screen.find("usual map"), screen.find("Clock over the game")), (before, clock));
}
