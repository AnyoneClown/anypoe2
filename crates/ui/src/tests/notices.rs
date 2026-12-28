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
fn what_must_not_be_missed_stays_until_it_was_read() {
    let mut screen = Screen::with_stones(Settings { account: "Me#1".into(), ..Settings::default() });
    let all = [
        (Trouble::UpdateFailed, "The update could not be installed. This is still version 1"),
        (Trouble::ListDamaged, "The list was damaged. It begins anew"),
        (Trouble::ListUnsaved, "The list could not be saved: the disk is full"),
    ];
    screen.state().troubles.extend(all.map(|(trouble, text)| (trouble, text.to_string())));
    // Neither the next message nor the prices on their way put it away, and it is told on every page.
    screen.state().notify("Something else");
    screen.wait();
    assert!(screen.sees("Something else") && !screen.sees("OK"));
    screen.state().notice = None;
    screen.wait();
    assert!(screen.state().entries.iter().any(|entry| entry.is_queued()));
    let first = "The list could not be saved";
    for page in ["Prices", "Shop", "Regex", "Maps", "XP"] {
        screen.click(page);
        assert!(screen.sees(first) && screen.sees("OK"), "{page}: {:?}", screen.texts);
    }
    screen.open_settings("Panel");
    assert!(screen.sees(first) && screen.sees("OK"));
    screen.click("Cancel");
    screen.click("Prices");
    // Each of them is put away on its own, the worst one first.
    screen.hover(screen.find(first));
    assert!(all.iter().all(|(_, text)| screen.sees(text)), "the hint has all of them: {:?}", screen.texts);
    screen.click("OK");
    assert!(!screen.sees(first) && screen.sees("The list was damaged"), "{:?}", screen.texts);
    screen.click("OK");
    assert!(screen.sees("The update could not be installed"));
    screen.click("OK");
    assert!(screen.state().troubles.is_empty() && !screen.sees("OK"));
}

#[test]
fn only_what_can_be_read_and_forgotten_has_a_link_to_put_it_away() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().troubles.insert(Trouble::ListUnsaved, "The list could not be saved because ".repeat(5));
    screen.state().game_problem = Some("The game runs as administrator. So it accepts no key presses.".into());
    screen.wait();
    assert!(screen.sees("The game runs as administrator") && !screen.sees("OK"));
    screen.state().game_problem = None;
    screen.wait();
    let place = |start: &str| screen.texts.iter().find(|(text, _)| text.starts_with(start)).unwrap().1;
    let (text, link) = (place("The list could not"), place("OK"));
    assert!(text.right() < link.left() && link.right() < place("≈ ").left() && text.height() < 20.0, "{text} {link}");

    // The next one has its link at the same place, and a double click is not meant for it.
    screen.state().troubles.extend([Trouble::ListUnsaved, Trouble::ListDamaged].map(|trouble| (trouble, "Something".to_string())));
    screen.wait();
    screen.double_click(screen.find("OK"));
    assert_eq!(screen.state().troubles.keys().copied().collect::<Vec<_>>(), [Trouble::ListDamaged]);
}

/// Everything has to be priced again in the other league, and on such a day trade is often down.
#[test]
fn the_message_about_the_league_hides_no_reason_why_there_are_no_prices() {
    let mut screen = Screen::with_stones(Settings { league: "Standard".into(), ..Settings::default() });
    let message = "Now comparing in Standard";
    screen.state().troubles.insert(Trouble::LeagueOver, format!("{message}: Runes is over"));
    screen.state().settings.league_message = format!("{message}: Runes is over");
    let first = |screen: &mut Screen| {
        screen.wait();
        screen.footer()[0].clone()
    };
    assert_eq!(first(&mut screen), "Pricing, 2 left");
    screen.state().trade_problem = Some("no connection (no answer in time)".into());
    assert_eq!(first(&mut screen), "No connection, trying again");
    screen.hover(screen.find("No connection, trying again"));
    assert!(screen.sees("Now comparing in Standard: Runes is over") && !screen.sees("OK"), "{:?}", screen.texts);
    // The same on a page where nobody waits for a price.
    screen.click("Regex");
    assert!(screen.sees("No connection") && !screen.sees(message));

    // A key is worth less: the message leaves with a click, and then the key is told.
    screen.state().trade_problem = None;
    screen.state().hotkey_problem = Some("Another program is using Ctrl+Q. Close it.".into());
    screen.wait();
    assert!(screen.sees(message));
    screen.click("OK");
    assert!(screen.sees("Another program is using Ctrl+Q") && !screen.sees(message) && !screen.sees("OK"));
    assert_eq!(screen.state().settings.league_message, "", "it does not come back with the next start");
}

#[test]
fn the_league_that_is_compared_in_now_can_be_read_beside_the_total() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().entries.retain(|entry| !entry.is_queued());
    let start = "Now comparing in HC Keepers of the Flame";
    screen.state().troubles.insert(Trouble::LeagueOver, format!("{start}: HC Conquerors of Wraeclast is over"));
    screen.wait();
    let place = screen.texts.iter().find(|(text, _)| text.starts_with("Now comparing")).unwrap().1;
    let font = crate::theme::regular(12.5);
    let whole = screen.context.fonts_mut(|fonts| fonts.layout_no_wrap(start.into(), font, egui::Color32::WHITE).size().x);
    assert!(screen.sees("1 priced") && place.width() > whole - 1.0, "{} of {whole} points", place.width());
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
