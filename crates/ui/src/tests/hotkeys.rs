//! The keys: those that are chosen for the game, and Escape in the settings.

use super::*;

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
fn the_key_that_clicks_is_a_function_key() {
    // Everything else has a key, so "Not set" is the one that clicks.
    let mut screen = Screen::new(Settings { hotkey_trade: "F7".into(), hotkey_clear: "F8".into(), ..Default::default() });
    screen.open_settings("Hotkeys");
    screen.click("Not set");
    screen.key(Key::F6, Modifiers { ctrl: true, command: true, ..Default::default() });
    assert!(screen.sees("Use F1–F24, alone or with Shift: Ctrl and Alt change what a click does"));
    screen.key(Key::F6, Modifiers::NONE);
    screen.click("Save");
    assert_eq!(screen.state().settings.hotkey_click, "F6");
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
fn the_keyboard_does_not_change_the_size() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.key(Key::Plus, Modifiers { ctrl: true, command: true, ..Default::default() });
    assert_eq!(screen.context.zoom_factor(), 1.0, "the window would stay as it is");
}
