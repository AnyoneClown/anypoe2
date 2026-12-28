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
fn no_key_closes_the_program() {
    // The window library has a key of its own for that, and it is the one that prices an item.
    let mut screen = Screen::new(Settings { hotkey_add: "F4".into(), hotkey_toggle: "F5".into(), ..Default::default() });
    let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
    let all = [Modifiers::NONE, ctrl, Modifiers { shift: true, ..ctrl }, Modifiers { alt: true, ..ctrl }];
    for in_settings in [false, true] {
        if in_settings {
            screen.open_settings("Hotkeys");
        }
        for (key, modifiers) in Key::ALL.iter().flat_map(|key| all.map(|modifiers| (*key, modifiers))) {
            if !in_settings || key != Key::Escape {
                screen.key(key, modifiers);
            }
            assert!(!screen.is_closed, "{key:?} with {modifiers:?}");
        }
    }
    for (old, new) in [("F4", "Ctrl+Q"), ("F5", "Ctrl+Shift+Q")] {
        screen.click(old);
        screen.key(Key::Q, if new == "Ctrl+Q" { ctrl } else { all[2] });
        assert!(!screen.is_closed && !screen.sees("Press the keys…"), "{new}");
    }
    screen.click("Save");
    let state = screen.state();
    assert_eq!((state.settings.hotkey_add.as_str(), state.settings.hotkey_toggle.as_str()), ("Ctrl+Q", "Ctrl+Shift+Q"));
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
    let problem = "Same hotkey: “Add an item” and “Open the search on trade”";
    assert!(screen.sees(problem), "{:?}", screen.texts);
    screen.click("Save");
    assert!(screen.sees("Settings"), "the page stays open");
    screen.click("Remove");
    assert!(!screen.sees(problem));
}

/// Both may be far from each other on the tab, so their names are needed.
#[test]
fn any_two_actions_with_the_same_hotkey_are_named_on_one_line() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Search");
    let usual = Settings::default();
    for (number, first) in settings::Command::ALL.into_iter().enumerate() {
        for second in &settings::Command::ALL[number + 1..] {
            let draft = &mut screen.app.settings.as_mut().unwrap().draft;
            *draft = usual.clone();
            (*first.hotkey_mut(draft), *second.hotkey_mut(draft)) = ("F9".into(), "F9".into());
            screen.wait();
            let text = format!("Same hotkey: “{}” and “{}”", first.words().0, second.words().0);
            let place = screen.texts.iter().find(|(shown, _)| *shown == text).unwrap_or_else(|| panic!("{text}")).1;
            assert!(place.height() < 20.0 && place.width() < SIZE.x - 22.0, "{text}: {place}");
        }
    }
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
