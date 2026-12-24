//! The lines below the list: the messages and how long they stay, Undo, and the hint of a button.

use super::*;
use eframe::egui::pos2;

#[test]
fn the_hint_tells_how_many_are_searched_for_again() {
    let mut screen = Screen::with_stones(Settings::default());
    let place = |screen: &Screen| screen.texts.iter().find(|(text, _)| text == "Reprice").unwrap().1;
    let before = place(&screen);
    let mut hint = |status: Status, wanted: &str| {
        screen.state().entries.iter_mut().skip(1).for_each(|e| e.status = status.clone());
        screen.wait();
        assert_eq!(place(&screen), before, "{status:?}");
        screen.hover(before.center());
        assert!(screen.sees(wanted), "{status:?}");
    };
    hint(Status::Pending, "Search again for items with an old price or a failed search");
    hint(Status::Failed("trade answered 400".into()), "Search again for 2 waystones with an old price or a failed search");
    screen.state().entries.truncate(1);
    screen.wait();
    screen.hover(before.center());
    assert!(screen.sees("Everything was searched for less than 10 minutes ago"));
}

#[test]
fn a_long_text_pushes_nothing_away() {
    const LONG: &str = "No price on the item: see Settings, Panel. If this is your stash, choose the right kind of its tab there.";
    let place =
        |screen: &Screen, start: &str| screen.texts.iter().rev().find(|(text, _)| text.starts_with(start)).map(|(_, r)| *r).unwrap();
    for compact in [false, true] {
        let mut screen = Screen::with_stones(Settings { compact, ..Default::default() });
        screen.press_button(screen.find("First Stone"), PointerButton::Middle);
        // The buttons are below the line and the sum is at its end.
        let before = ["Sort", "≈ ", "1 priced"].map(|text| place(&screen, text));
        screen.state().notify(LONG);
        screen.wait();
        assert_eq!(["Sort", "≈ ", "1 priced"].map(|text| place(&screen, text)), before);
        let (undo, message) = (place(&screen, "Undo"), place(&screen, "No price on the item"));
        assert!(message.right() <= undo.left() && undo.right() <= before[2].left(), "{message} {undo} {}", before[2]);
        screen.click("Undo");
        assert!(screen.sees("First Stone"));

        // The name of an item is cut where its price is going to be, and its numbers before the range below.
        let long_name = stone("Terror Edge with a Very Long Name That Goes On and On");
        for (id, item, start) in [(4, long_name.as_str(), "Terror"), (5, TABLET, "7 uses")] {
            assert!(screen.state().add(item));
            screen.wait();
            let before = place(&screen, start);
            for ex in [None, Some(250.0), Some(250.0)] {
                for status in [Status::Working, Status::Failed("trade answered 400".into())] {
                    screen.state().entries.iter_mut().find(|e| e.id == id).unwrap().status = status.clone();
                    screen.wait();
                    assert_eq!(place(&screen, start), before, "{status:?}");
                }
                screen.price(id, ex);
                assert_eq!(place(&screen, start), before, "{ex:?}");
            }
        }
    }
}

#[test]
fn a_removed_waystone_comes_back() {
    let mut screen = Screen::with_stones(Settings::default());
    let rows = screen.rows();
    screen.press_button(screen.find("Second Stone"), PointerButton::Middle);
    assert!(!screen.sees("Second Stone") && screen.sees("Removed Second Stone"));
    // Something else that is said in the meantime does not take the chance away.
    screen.state().notify("Copied ~price 3 exalted");
    screen.wait();
    assert!(screen.sees("Copied ~price 3 exalted"));
    screen.click("Undo");
    assert_eq!(screen.rows(), rows);
    screen.click("Clear");
    assert!(screen.sees("Nothing to price yet") && screen.sees("Cleared 3 waystones"));
    screen.click("Undo");
    assert_eq!(screen.rows(), rows);
    assert!(!screen.sees("Undo"));

    // Each of them leaves in its own time.
    let ago = |time: Duration| Instant::now().checked_sub(time).unwrap();
    screen.click("Clear");
    screen.state().notify("Copied ~price 3 exalted");
    screen.state().notice.as_mut().unwrap().at = ago(NOTICE_TIME);
    screen.wait();
    assert!(!screen.sees("Copied ~price 3 exalted") && screen.sees("Undo"));
    screen.state().removal.as_mut().unwrap().at = ago(UNDO_TIME);
    screen.wait();
    assert!(!screen.sees("Undo") && !screen.state().remembers(1));
}

#[test]
fn a_message_stays_while_it_is_read() {
    let mut screen = Screen::with_stones(Settings::default());
    let long_ago = Instant::now().checked_sub(UNDO_TIME * 2).unwrap();
    for in_settings in [false, true] {
        if in_settings {
            screen.open_settings("Panel");
        }
        screen.state().notify("Something that is long");
        screen.wait();
        screen.hover(screen.find("Something that is long"));
        screen.state().notice.as_mut().unwrap().at = long_ago;
        screen.wait();
        assert_eq!(screen.texts.iter().filter(|(text, _)| text == "Something that is long").count(), 2, "the line and its hint");
        screen.frame(vec![Event::PointerMoved(pos2(200.0, 200.0))]);
        assert!(!screen.sees("Something that is long"), "and leaves together with the mouse");
    }
}

#[test]
fn only_what_has_failed_is_a_warning() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Note");
    assert!(screen.sees("Copied ~b/o 22 chaos"));
    assert!(!screen.state().notice.as_ref().unwrap().is_warning);
    screen.state().notify("The clipboard is busy, try again");
    assert!(screen.state().notice.as_ref().unwrap().is_warning);
}

#[test]
fn what_does_not_work_is_told_in_the_settings_too() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Search");
    let save = screen.find("Save");
    for (problem, text) in [("Another program is using Ctrl+Q. Close it.", "Another program is using Ctrl+Q"), ("", "")] {
        screen.state().hotkey_problem = (!problem.is_empty()).then(|| problem.into());
        screen.wait();
        assert!(text.is_empty() || screen.sees(text));
        assert_eq!(screen.find("Save"), save, "the buttons stay where they are");
    }
    screen.state().notify("Copied");
    screen.wait();
    assert!(screen.sees("Copied") && screen.find("Save") == save);
}

#[test]
fn what_counts_down_is_drawn_again_by_itself() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.wait(); // until nothing is moving any more
    assert!(screen.next_frame > Duration::from_secs(50), "only the ages of the prices change");
    screen.state().waiting_until = Some(Instant::now() + Duration::from_secs(100));
    screen.wait();
    assert!(screen.next_frame <= Duration::from_secs(1));
}
