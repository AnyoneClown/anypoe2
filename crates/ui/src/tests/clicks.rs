//! Double clicks: the second click is not meant for what the first one has put under the mouse.

use super::*;
use eframe::egui::pos2;
use settings::{Choice, ListingStatus};

#[test]
fn a_double_click_only_opens_the_details() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Third Stone");
    screen.size.y = 580.0;
    screen.wait();
    for name in ["First Stone", "Second Stone", "Third Stone"] {
        let settings = screen.state().settings.clone();
        screen.double_click(screen.find(name));
        assert!(screen.shows_details(), "the second click has not closed them");
        assert_eq!(screen.state().settings, Settings { details_open: true, ..settings }, "and has hit nothing else");
        screen.click(name);
        assert!(!screen.shows_details(), "a later click counts");
    }
    screen.click("Third Stone");
    screen.double_click(screen.find("Second Stone"));
    assert!(screen.shows_details(), "they are about another item now");
    assert_eq!(screen.state().selected, Some(2));
    screen.double_click(screen.find("Second Stone"));
    assert!(!screen.shows_details(), "the second click has not opened them again");
}

#[test]
fn a_double_click_removes_only_one() {
    let mut screen = Screen::with_stones(Settings::default());
    // The button has no text. It is on the right of the name in the details.
    let y = screen.texts.iter().filter(|(text, _)| text == "Third Stone").map(|(_, r)| r.center().y).fold(0.0, f32::max);
    let trash = pos2(SIZE.x - 51.0, y);
    screen.double_click(trash);
    assert_eq!(screen.rows(), ["Second Stone", "First Stone"]);
    screen.click_at(trash);
    assert_eq!(screen.rows(), ["First Stone"], "a later click removes the next one");

    // Rows are removed one after another without moving the mouse, as quickly as the player likes.
    let mut screen = Screen::with_stones(Settings::default());
    let row = screen.find("Third Stone");
    screen.frame(vec![Event::PointerMoved(row)]);
    for _ in 0..2 {
        for pressed in [true, false] {
            screen.frame(vec![Event::PointerButton { pos: row, button: PointerButton::Middle, pressed, modifiers: Modifiers::NONE }]);
        }
        screen.frame(Vec::new());
    }
    assert_eq!(screen.rows(), ["First Stone"]);

    let mut screen = Screen::new(Settings {
        proxies: ["http://10.0.0.1:80", "http://10.0.0.2:80", "http://10.0.0.3:80"].map(String::from).to_vec(),
        ..Default::default()
    });
    screen.open_settings("Proxies");
    let trash = pos2(SIZE.x - 27.0, screen.find("10.0.0.1:80: loading…").y);
    screen.click_at(trash); // it only asks
    screen.time += crate::actions::HASTY;
    screen.double_click(trash);
    assert_eq!(screen.state().settings.proxies, ["http://10.0.0.2:80", "http://10.0.0.3:80"]);

    let marks = ["Monsters are #% Armoured", "Monsters have #% more Life", "Players are Cursed"].map(String::from);
    let mut screen = Screen::new(Settings { warn_mods: marks.clone().into(), ..Default::default() });
    screen.open_settings("Search");
    screen.size.y = 1400.0;
    screen.wait();
    screen.double_click(pos2(screen.find("Remove").x, screen.find(&marks[0]).y));
    assert!(screen.state().settings.warn_mods.iter().eq(&marks[1..]));
}

#[test]
fn a_quick_click_somewhere_else_counts() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Third Stone");
    screen.quick_clicks([screen.find("Second Stone"), screen.find("First Stone")]);
    assert!(screen.shows_details());
    assert_eq!(screen.state().selected, Some(1), "the list was not deaf to the second one");
}

#[test]
fn a_double_click_only_closes_the_settings() {
    let mut screen = Screen::new(Settings::default());
    let cross = pos2(SIZE.x - 17.0, 17.0);
    screen.open_settings("Panel");
    screen.double_click(cross);
    assert!(screen.sees("Nothing to price yet") && !screen.is_closed, "without a list the program would have ended");

    let mut screen = Screen::with_stones(Settings::default());
    screen.price(1, 500.0);
    let rows = screen.rows();
    for button in ["Save", "Cancel"] {
        screen.open_settings("Panel");
        screen.double_click(screen.find(button));
        assert!(screen.sees("Third Stone"));
        assert_eq!(screen.rows(), rows, "the list has not been sorted");
    }
    // After Cancel everything is where it was, so a quick click on something else counts.
    let (row, clear) = (screen.find("Third Stone"), screen.find("Clear"));
    assert!(screen.shows_details());
    screen.open_settings("Panel");
    screen.quick_clicks([screen.find("Cancel"), row]);
    assert!(!screen.shows_details());
    // When the panel gets another size, the same point of the screen is another one of the panel.
    screen.open_settings("Panel");
    screen.quick_clicks([screen.find("Save"), clear]);
    assert_eq!(screen.rows(), rows);
    // After a key, a click is just a click, also where the mouse was at that moment.
    screen.open_settings("Panel");
    screen.frame(vec![Event::PointerMoved(clear)]);
    let key = Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    screen.frame(vec![key]);
    screen.click_at(clear);
    assert!(screen.sees("Nothing to price yet"));
    screen.click("Undo");
    assert_eq!(screen.rows(), rows);
    // Under the button that opens them there is nothing to press, and they stay open.
    screen.double_click(pos2(SIZE.x - 85.0, 17.0));
    assert!(screen.sees("Save"));
}

#[test]
fn a_double_click_only_chooses_from_a_list() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Search");
    let mut wanted = Settings::default();
    for (choice, label) in ListingStatus::ALL {
        // The first one opens the list, and it does not close at once.
        screen.double_click(screen.find(wanted.listing_status.label()));
        screen.double_click(screen.find(label));
        wanted.listing_status = *choice;
        assert_eq!(screen.app.settings.as_ref().unwrap().draft, wanted, "nothing below {label:?} has been pressed");
    }
    // The first one closes the list that is open and opens another.
    let label = wanted.listing_status.label();
    screen.click("Any time");
    screen.double_click(screen.find(label));
    let (_, other) = ListingStatus::ALL.iter().find(|(_, other)| *other != label).unwrap();
    assert!(!screen.sees("Last hour") && screen.sees(other));
}

#[test]
fn a_double_click_is_one_click_however_long_a_frame_takes() {
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    // How many of its four events come together, one frame after another.
    for frames in [&[1, 1, 1, 1][..], &[1, 2, 1], &[2, 2], &[2, 1, 1], &[3, 1], &[1, 3], &[4]] {
        let mut screen = Screen::with_stones(Settings::default());
        screen.click("Third Stone");
        assert!(!screen.shows_details());
        let double_click = |screen: &mut Screen, pos: Pos2| {
            let mut events = [true, false, true, false].map(|pressed| button(pos, pressed)).into_iter();
            screen.frame(vec![Event::PointerMoved(pos)]);
            for together in frames {
                screen.time += if *together > 1 { 0.5 } else { 0.0 };
                screen.frame(events.by_ref().take(*together).collect());
            }
            screen.wait();
        };
        let row = screen.find("Second Stone");
        double_click(&mut screen, row);
        assert!(screen.shows_details(), "{frames:?}");
        let y = screen.texts.iter().filter(|(text, _)| text == "Second Stone").map(|(_, r)| r.center().y).fold(0.0, f32::max);
        double_click(&mut screen, pos2(SIZE.x - 51.0, y));
        assert_eq!(screen.rows(), ["Third Stone", "First Stone"], "{frames:?}");
        // Two clicks on different things are two clicks.
        let [undo, sort] = ["Undo", "Clear"].map(|text| screen.find(text));
        screen.frame(vec![Event::PointerMoved(undo), button(undo, true), button(undo, false), button(sort, true), button(sort, false)]);
        screen.wait();
        assert!(screen.sees("Nothing to price yet"));
        screen.click("Undo");
        assert_eq!(screen.rows(), ["Third Stone", "Second Stone", "First Stone"], "the first one counted too");
    }
}

#[test]
fn closing_a_list_that_cannot_be_saved_needs_two_clicks() {
    let mut screen = Screen::with_stones(Settings::default());
    let cross = pos2(SIZE.x - 17.0, TITLE_HEIGHT / 2.0);
    let click = |screen: &mut Screen| {
        for pressed in [true, false] {
            let button = PointerButton::Primary;
            screen
                .frame(vec![Event::PointerMoved(cross), Event::PointerButton { pos: cross, button, pressed, modifiers: Modifiers::NONE }]);
        }
    };
    let warning = "The list cannot be saved. Close again to lose 3 waystones";
    click(&mut screen);
    click(&mut screen);
    assert!(!screen.is_closed, "a double click is one click");
    // The disk was busy, so the second click was seen only after the first one had taken a second.
    let mut slow = Screen::with_stones(Settings::default());
    click(&mut slow);
    slow.time += 1.0;
    click(&mut slow);
    assert!(!slow.is_closed, "nobody has read the question yet");
    screen.wait();
    assert!(screen.sees(warning));
    // Too late: this is the first click again.
    screen.time += NOTICE_TIME.as_secs_f64();
    click(&mut screen);
    assert!(!screen.is_closed);
    // On the settings page the same button only leaves the page.
    screen.open_settings("Search");
    screen.click_at(cross);
    assert!(screen.sees("Third Stone"));
    screen.wait();
    click(&mut screen);
    assert!(screen.is_closed, "the player has read it and clicks again");
    // There is nothing to lose here.
    let mut screen = Screen::new(Settings::default());
    click(&mut screen);
    assert!(screen.is_closed);
    let mut screen = Screen::with_stones(Settings::default());
    screen.app.shared.save_list_with(|_| Ok(()));
    click(&mut screen);
    assert!(screen.is_closed, "they are there the next time");
}

#[test]
fn a_double_click_leaves_a_modifier_out_only_once() {
    let mut screen = Screen::with_tablet(Settings::default());
    let rarity = "12% increased Rarity of Items found in Map";
    assert!(screen.state().add(&TABLET.replace("20(15-25)% increased Pack Size in Map", rarity)));
    let id = screen.state().entries[0].id;
    screen.price(id, Some(20.0));
    screen.click("Modifiers 4");
    screen.double_click(screen.find(rarity));
    assert_eq!(screen.state().settings.ignored_mods.len(), 1);
}
