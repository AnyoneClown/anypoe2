//! What is in the file of the settings when the program ends.

use super::*;
use crate::actions::HASTY;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::thread::sleep;
use trade::Offer;

/// A made-up disk. Every write takes this long, and the first ones fail.
fn disk(screen: &Screen, slow: Duration, failures: usize) -> Arc<Mutex<Option<Settings>>> {
    let (file, tries) = (Arc::new(Mutex::new(None)), AtomicUsize::new(0));
    let written = file.clone();
    screen.app.shared.save_with(move |settings| {
        sleep(slow);
        if tries.fetch_add(1, SeqCst) < failures {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        *written.lock().unwrap() = Some(settings.clone());
        Ok(())
    });
    file
}

fn close(screen: &mut Screen) {
    eframe::App::on_exit(&mut screen.app, None);
}

#[test]
fn a_change_is_written_when_the_program_is_closed_right_after_it() {
    for (slow, failures) in [(0, 0), (80, 0), (5, 4)] {
        let mut screen = Screen::with_stones(Settings::default());
        let file = disk(&screen, Duration::from_millis(slow), failures);
        let change = |screen: &mut Screen, change: fn(&mut Settings)| screen.app.change_settings(change);
        change(&mut screen, |s| s.undercut = 7);
        change(&mut screen, |s| s.free_position = Some([1, 2]));
        screen.app.apply(&screen.context.clone(), Action::CloseDetails);
        change(&mut screen, |s| s.opacity = 70);
        if failures > 0 {
            // None of the four threads has managed to write anything.
            sleep(Duration::from_millis(200));
            assert_eq!(*file.lock().unwrap(), None);
        }
        close(&mut screen);
        let saved = file.lock().unwrap().clone().expect("nothing is written");
        assert_eq!(saved, screen.state().settings, "{slow} ms, {failures} failures");
        assert_eq!((saved.undercut, saved.opacity, saved.free_position, saved.details_open), (7, 70, Some([1, 2]), false));
    }
}

#[test]
fn threads_that_save_late_do_not_bring_an_older_change_back() {
    for round in 0..150 {
        let mut screen = Screen::new(Settings::default());
        let file = disk(&screen, Duration::from_micros(round % 5 * 150), 0);
        for undercut in 1..8 {
            screen.app.change_settings(|s| s.undercut = undercut);
            screen.app.shared.show_details(undercut % 2 == 0);
            if undercut as u64 == round % 9 {
                sleep(Duration::from_micros(200));
            }
        }
        close(&mut screen);
        let at_exit = file.lock().unwrap().clone().unwrap();
        assert_eq!(at_exit, screen.state().settings);
        sleep(Duration::from_millis(3));
        assert_eq!(*file.lock().unwrap(), Some(at_exit), "round {round}");
    }
}

/// The thread that writes tells about it, and nothing else draws the panel.
#[test]
fn a_failure_to_write_is_told_without_another_change() {
    let mut screen = Screen::with_stones(Settings::default());
    let _file = disk(&screen, Duration::from_millis(20), usize::MAX);
    let (told, heard) = std::sync::mpsc::channel();
    screen.app.shared.watch(move || {
        let _ = told.send(());
    });
    screen.app.change_settings(|s| s.undercut = 7);
    while !screen.sees("The settings could not be saved") {
        heard.recv_timeout(Duration::from_secs(5)).expect("the panel is not drawn again");
        screen.frame(Vec::new());
    }
    assert_eq!(screen.state().settings.undercut, 7);
    screen.hover(screen.find("The settings could not be saved"));
    assert!(screen.sees("The settings could not be saved: permission denied"), "why it is so stands in the hint");
}

#[test]
fn what_is_lost_at_the_end_is_told_unless_the_player_knows_it() {
    let unsaved = |screen: &mut Screen| {
        close(screen);
        screen.app.shared.unsaved.get().cloned()
    };
    let refuse = |_: &str| Err(std::io::ErrorKind::PermissionDenied.into());
    // Windows closes the panel, and nobody has asked anything.
    let mut screen = Screen::with_stones(Settings::default());
    let _file = disk(&screen, Duration::ZERO, usize::MAX);
    screen.app.shared.save_list_with(refuse);
    screen.state().settings.undercut = 7;
    let wanted = "The last settings could not be saved: permission denied\n\nThe list could not be saved: permission denied";
    assert_eq!(unsaved(&mut screen).as_deref(), Some(wanted));
    // An empty list is no loss, and settings that have not changed are none either.
    let mut screen = Screen::new(Settings::default());
    let _file = disk(&screen, Duration::ZERO, usize::MAX);
    screen.app.shared.save_list_with(refuse);
    assert_eq!(unsaved(&mut screen), None);

    let cross = egui::pos2(SIZE.x - 17.0, TITLE_HEIGHT / 2.0);
    for (has_items, question) in [
        (false, "The settings cannot be saved. Close again to lose the changes"),
        (true, "Nothing can be saved. Close again to lose 3 waystones"),
    ] {
        let mut screen = if has_items { Screen::with_stones(Settings::default()) } else { Screen::new(Settings::default()) };
        let _file = disk(&screen, Duration::ZERO, usize::MAX);
        screen.app.shared.save_list_with(refuse);
        screen.state().settings.undercut = 7;
        screen.click_at(cross);
        assert!(!screen.is_closed && screen.sees(question), "{:?}", screen.texts);
        screen.wait();
        screen.click_at(cross);
        assert!(screen.is_closed);
        assert_eq!(unsaved(&mut screen), None, "the player has clicked again");
    }
}

#[test]
fn a_hidden_panel_comes_with_the_question_when_something_would_be_lost() {
    let mut screen = Screen::with_stones(Settings::default()); // nothing writes them down
    screen.app.apply(&screen.context.clone(), Action::HidePanel);
    screen.asked();
    screen.close_from_outside();
    assert!(!screen.is_closed && !screen.app.desktop.is_hidden());
    assert_eq!(screen.asked(), ["show"]);
    assert!(screen.sees("The list cannot be saved. Close again to lose 3 waystones"));
    screen.wait();
    screen.close_from_outside();
    assert!(!screen.is_closed, "nobody has read it so soon");
    screen.time += HASTY;
    screen.close_from_outside();
    assert!(screen.is_closed);
}

#[test]
fn a_hidden_panel_closes_without_a_word_when_nothing_is_lost() {
    let mut screen = Screen::with_stones(Settings::default());
    let file = disk(&screen, Duration::ZERO, 0);
    screen.app.shared.save_list_with(|_| Ok(()));
    screen.state().settings.undercut = 7;
    screen.app.apply(&screen.context.clone(), Action::HidePanel);
    screen.asked();
    screen.close_from_outside();
    assert!(screen.is_closed && screen.asked().is_empty());
    assert_eq!(file.lock().unwrap().as_ref().unwrap().undercut, 7);
}

/// The settings are open when the program is closed: what is on that page and not saved is not wanted.
#[test]
fn an_open_page_of_settings_is_not_saved_at_the_end() {
    let mut screen = Screen::with_stones(Settings::default());
    let file = disk(&screen, Duration::ZERO, 0);
    screen.open_settings("Panel");
    screen.app.settings.as_mut().unwrap().draft.scale = 125;
    screen.wait();
    close(&mut screen);
    assert!(file.lock().unwrap().as_ref().is_none_or(|settings| settings.scale == 100));
}

#[test]
fn the_list_is_written_once_and_only_when_it_is_different() {
    let mut screen = Screen::with_stones(Settings::default());
    let written = Arc::new(Mutex::new(Vec::new()));
    let file = written.clone();
    screen.app.shared.save_list_with(move |text| {
        file.lock().unwrap().push(text.to_string());
        Ok(())
    });
    close(&mut screen);
    close(&mut screen);
    screen.state().notify("Something that is not in the list");
    close(&mut screen);
    assert_eq!(written.lock().unwrap().len(), 1);
    screen.state().remove(1);
    close(&mut screen);
    let written = written.lock().unwrap();
    assert!(written.len() == 2 && written[0].contains("First Stone") && !written[1].contains("First Stone"));
}

/// The log of the game does not tell it, so nothing brings it back.
#[test]
fn the_experience_is_not_lost_without_a_question_either() {
    let mut screen = Screen::new(Settings::default()); // nothing writes it down
    screen.state().maps.look(unix_now(), journal::Experience::new(2_958_905_000).unwrap());
    let cross = egui::pos2(SIZE.x - 17.0, TITLE_HEIGHT / 2.0);
    screen.click_at(cross);
    assert!(!screen.is_closed && screen.sees("The list cannot be saved. Close again to lose the experience you looked at"));
    screen.wait();
    screen.click_at(cross);
    assert!(screen.is_closed);
}

#[test]
fn the_sales_are_not_lost_without_a_question_either() {
    let mut screen = Screen::new(Settings::default()); // nothing writes them down
    let offer =
        |name: &str| Offer { id: name.into(), text: stone(name), amount: 5.0, currency: "chaos".into(), listed_at: None, spot: None };
    screen.state().show_shop(vec![offer("First Stone")], unix_now() - 60);
    screen.state().show_shop(Vec::new(), unix_now());
    let cross = egui::pos2(SIZE.x - 17.0, TITLE_HEIGHT / 2.0);
    screen.click_at(cross);
    assert!(!screen.is_closed && screen.sees("The list cannot be saved. Close again to lose the data of your shop"));
    screen.wait();
    screen.click_at(cross);
    assert!(screen.is_closed);
}
