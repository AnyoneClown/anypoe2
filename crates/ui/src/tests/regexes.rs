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
fn a_regex_is_pasted_once_and_copied_with_a_click() {
    let mut screen = screen_with(&[]);
    assert!(screen.sees("Your searches for the stash, one click away"));
    screen.on_the_clipboard(&format!("{SAFE}\r\n"));
    screen.click("Paste a regex");
    assert_eq!(screen.asked(), ["paste", "take the keyboard"]);
    assert!(screen.sees(SAFE) && screen.sees("16 of 250"));
    // Only the name is left to write.
    write(&mut screen, "Safe");
    screen.key(Key::Enter, Modifiers::NONE);
    assert_eq!(screen.asked().last().unwrap(), "give the keyboard back");
    assert_eq!(saved(&screen), [("Safe".to_string(), SAFE.to_string())]);
    screen.click("Safe");
    assert_eq!(screen.asked(), [format!("copy {SAFE}")], "the game keeps the keyboard");
    assert!(screen.sees("Now click the search field of the stash and press Ctrl+V"));
    assert!(!screen.state().entries[0].is_outdated(), "it has nothing to do with the prices");
}

#[test]
fn a_regex_is_told_in_words() {
    const WORDS: &str = "without mage p or imum p  ·  with tier 1[56]";
    let both = format!("{SAFE} {HIGH}");
    let mut screen = screen_with(&[("Safe", &both), ("", HIGH), ("Broken", "\"tier 15")]);
    assert!(screen.sees(WORDS), "{:?}", screen.texts);
    assert!(screen.sees("with tier 1[56]"), "without a name it is all there is");
    assert!(screen.sees("\"tier 15"), "nothing is claimed about a text with a mistake");
    edit(&mut screen, "Safe");
    assert!(screen.sees(WORDS));
    screen.key(Key::A, Modifiers::COMMAND);
    write(&mut screen, "\"tier 15");
    assert!(screen.sees("Check the quotes, the brackets and the | signs"));
}

#[test]
fn the_copied_one_is_marked_while_the_message_is_there() {
    let mut screen = screen_with(&[("Safe", SAFE), ("High", HIGH)]);
    let before = screen.texts.clone();
    screen.click("High");
    assert!(screen.sees("Copied") && screen.sees("Copy"), "only that one");
    assert_eq!(screen.moved(&before), Vec::<String>::new());
    screen.state().notice = None;
    screen.wait();
    assert!(!screen.sees("Copied"), "there may be something else on the clipboard now");
}

#[test]
fn whatever_else_was_copied_is_not_taken_for_a_regex() {
    let mut screen = screen_with(&[("Safe", SAFE)]);
    // The one that was copied here a moment ago is usually still there.
    for (copied, said) in [
        (TABLET, "Copy a regex first, then press Ctrl+V here"),
        ("", "Copy a regex first, then press Ctrl+V here"),
        (SAFE, "It is saved already. Copy another one, then press Ctrl+V"),
    ] {
        screen.on_the_clipboard(copied);
        screen.click("Paste a new one");
        assert!(screen.sees("New regex") && screen.sees(said) && screen.sees("0 of 250"), "{copied}");
        // The number of letters stands at the end of the same line.
        assert!(screen.texts.iter().any(|(text, place)| text == said && place.right() < screen.find("0 of 250").x - 30.0));
        screen.click("Cancel");
        assert!(!screen.sees(said), "there is no field any more");
    }
    // The field is ready for Ctrl+V.
    screen.click("Paste a new one");
    screen.frame(vec![Event::Paste(format!("{HIGH}\r\n"))]);
    screen.wait();
    assert!(!screen.sees("It is saved already. Copy another one, then press Ctrl+V"));
    screen.click("Save");
    assert_eq!(saved(&screen).last().unwrap(), &(String::new(), HIGH.to_string()));
}

#[test]
fn the_page_leads_to_where_regexes_are_made() {
    for (regexes, link) in [(&[][..], "Open poe2.re"), (&[("Safe", SAFE)][..], "Make one on poe2.re")] {
        let mut screen = screen_with(regexes);
        screen.click(link);
        assert_eq!(screen.asked(), ["open https://poe2.re"]);
    }
}

#[test]
fn a_regex_needs_no_name_and_enter_saves_it() {
    let mut screen = screen_with(&[("Safe", SAFE)]);
    screen.click("Paste a new one");
    screen.click("Save");
    assert!(screen.sees("New regex"), "there is nothing to save yet");
    screen.click(r#""!mage p|imum p" "tier 1[56]""#);
    write(&mut screen, HIGH);
    screen.key(Key::Enter, Modifiers::NONE);
    assert_eq!(saved(&screen).last().unwrap(), &(String::new(), HIGH.to_string()));
    screen.asked();
    screen.click("with tier 1[56]");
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
fn a_deleted_regex_comes_back_to_its_place() {
    let mut screen = screen_with(&[("Safe", SAFE), ("", HIGH), ("Third", "tier 16")]);
    let all = saved(&screen);
    for (title, said) in [("Safe", "Deleted Safe"), ("with tier 1[56]", "Deleted the regex")] {
        edit(&mut screen, title);
        screen.click("Delete");
        assert!(saved(&screen).len() == 2 && screen.sees(said) && !screen.sees(title));
        screen.click("Undo");
        assert!(!screen.sees("Undo") && !screen.sees(said));
        assert_eq!(saved(&screen), all);
    }
    // It has been pasted again in the meantime, and nobody needs it twice.
    edit(&mut screen, "Safe");
    screen.click("Delete");
    screen.on_the_clipboard(SAFE);
    screen.click("Paste a new one");
    screen.click("Save");
    screen.click("Undo");
    assert_eq!(saved(&screen).iter().filter(|(_, text)| text == SAFE).count(), 1);
    // Another page tells it too, and there is enough time for a second thought, but not for ever.
    edit(&mut screen, "Third");
    screen.click("Delete");
    screen.click("Prices");
    screen.click("Undo");
    screen.click("Regex");
    assert!(screen.sees("Third"));
    edit(&mut screen, "Third");
    screen.click("Delete");
    screen.state().removal.as_mut().unwrap().at = Instant::now().checked_sub(UNDO_TIME).unwrap();
    screen.wait();
    assert!(!screen.sees("Undo") && screen.state().take_regex().is_none());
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
    screen.click("Paste a regex");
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
    screen.click("Paste a regex");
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
