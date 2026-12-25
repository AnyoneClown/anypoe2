//! The texts for the search field of the stash that the player keeps.

use super::*;
use settings::SavedRegex;

const SAFE: &str = r#""!mage p|imum p""#;
const HIGH: &str = r#""tier 1[56]""#;

fn screen_with(regexes: &[(&str, &str)]) -> Screen {
    let regexes = regexes.iter().map(|(name, text)| SavedRegex::new(name, text).unwrap()).collect();
    let mut screen = Screen::with_stones(Settings { regexes, ..Settings::default() });
    screen.click("Regex");
    assert!(!screen.sees("Third Stone"));
    screen.asked();
    screen
}

fn write(screen: &mut Screen, text: &str) {
    screen.frame(vec![Event::Text(text.into())]);
    screen.wait();
}

/// Clicks on the pencil in the row with this text.
fn edit(screen: &mut Screen, title: &str) {
    let row = screen.find(title);
    screen.click_at(egui::pos2(SIZE.x - 30.0, row.y));
    assert!(screen.sees("Change the regex"));
}

fn saved(screen: &Screen) -> Vec<(String, String)> {
    screen.state().settings.regexes.iter().map(|regex| (regex.name.clone(), regex.text.clone())).collect()
}

#[test]
fn a_regex_is_written_once_and_copied_with_a_click() {
    let mut screen = screen_with(&[]);
    assert!(screen.sees("Nothing saved yet"));
    screen.click("New");
    assert_eq!(screen.asked(), ["take the keyboard"]);
    // The field is ready for Ctrl+V.
    screen.frame(vec![Event::Paste(format!("{SAFE}\r\n"))]);
    screen.wait();
    assert!(screen.sees("16 of 250"));
    screen.key(Key::Tab, Modifiers::NONE);
    write(&mut screen, "Safe");
    screen.click("Save");
    assert_eq!(screen.asked().last().unwrap(), "give the keyboard back");
    assert_eq!(saved(&screen), [("Safe".to_string(), SAFE.to_string())]);
    screen.click("Safe");
    assert_eq!(screen.asked(), [format!("copy {SAFE}")], "the game keeps the keyboard");
    assert!(screen.sees("Copied, now paste it into the search field of the stash"));
    assert!(!screen.state().entries[0].is_outdated(), "it has nothing to do with the prices");
}

#[test]
fn a_regex_needs_no_name_and_enter_saves_it() {
    let mut screen = screen_with(&[("Safe", SAFE)]);
    screen.click("New");
    screen.click("Save");
    assert!(screen.sees("New regex"), "there is nothing to save yet");
    screen.click(r#""!mage p|imum p" "tier 1[56]""#);
    write(&mut screen, HIGH);
    screen.key(Key::Enter, Modifiers::NONE);
    assert_eq!(saved(&screen).last().unwrap(), &(String::new(), HIGH.to_string()));
    screen.asked();
    screen.click(HIGH);
    assert_eq!(screen.asked(), [format!("copy {HIGH}")]);
}

#[test]
fn a_regex_is_changed_and_deleted_in_its_form() {
    let mut screen = screen_with(&[("Safe", SAFE), ("High", HIGH)]);
    edit(&mut screen, "High");
    assert_eq!(screen.asked(), ["take the keyboard"], "the pencil copies nothing");
    screen.key(Key::A, Modifiers::COMMAND);
    write(&mut screen, "tier 16");
    screen.key(Key::Enter, Modifiers::NONE);
    assert_eq!(saved(&screen)[1], ("High".to_string(), "tier 16".to_string()), "it keeps its name and its place");
    edit(&mut screen, "Safe");
    screen.click("Delete");
    assert_eq!(saved(&screen).len(), 1);
    assert!(screen.sees("High") && !screen.sees("Safe"));
}

#[test]
fn a_form_that_is_left_changes_nothing() {
    let mut screen = screen_with(&[("Safe", SAFE)]);
    for leave in ["Cancel", "Escape"] {
        edit(&mut screen, "Safe");
        write(&mut screen, "something else");
        screen.asked();
        if leave == "Cancel" {
            screen.click(leave);
        } else {
            screen.key(Key::Escape, Modifiers::NONE);
            assert!(screen.sees("Change the regex"), "it only leaves the field");
            screen.key(Key::Escape, Modifiers::NONE);
        }
        assert_eq!(screen.asked(), ["give the keyboard back"]);
        assert_eq!(saved(&screen), [("Safe".to_string(), SAFE.to_string())]);
    }
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Third Stone"), "and then the page");
}

#[test]
fn a_press_in_the_game_waits_for_the_form() {
    let mut screen = screen_with(&[]);
    screen.click("New");
    write(&mut screen, HIGH);
    screen.app.shared.show_details(true);
    screen.wait();
    assert!(screen.sees(HIGH), "what was written is still there");
    screen.click("Save");
    assert!(screen.sees("Third Stone") && screen.shows_details());
    assert_eq!(saved(&screen).len(), 1);
}

#[test]
fn a_text_the_game_would_cut_is_kept_with_a_warning() {
    let mut screen = screen_with(&[]);
    screen.click("New");
    write(&mut screen, &"a".repeat(251));
    assert!(screen.sees("251 of 250") && screen.sees("The game takes only the beginning of it"));
    screen.click("Save");
    assert_eq!(saved(&screen).len(), 1);
}

#[test]
fn the_settings_leave_the_regexes_alone() {
    let mut screen = screen_with(&[("Safe", SAFE)]);
    screen.open_settings("Panel");
    screen.click("Reset to defaults");
    screen.click("Save");
    assert!(screen.sees("Safe"), "the page is still there");
    assert_eq!(saved(&screen).len(), 1);
}
