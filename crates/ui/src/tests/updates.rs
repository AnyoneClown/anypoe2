//! A newer version of the program is offered below the list.

use super::*;
use app::Update;
use update::Release;

fn release() -> Release {
    Release { version: "9.1.0".into(), page: "https://page".into(), setup: None }
}

#[test]
fn a_newer_version_is_told_when_there_is_nothing_else_to_say() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().update = Update::Ready(release());
    screen.wait();
    assert!(!screen.sees("Version 9.1.0 is out"), "the prices are on their way");
    screen.state().clear();
    screen.state().forget_removed();
    screen.wait();
    assert!(screen.sees("Version 9.1.0 is out"));
    // This copy was not installed, so its place is unknown to a setup.
    screen.click("See it");
    assert_eq!(screen.asked.0.lock().unwrap().last().unwrap(), "open https://page");
    screen.state().update = Update::Failed(release(), "no connection".into());
    screen.wait();
    assert!(screen.sees("The update has failed: no connection"));
}

#[test]
fn a_long_reason_leaves_room_for_the_link() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().clear();
    screen.state().forget_removed();
    let why = "the server has closed the connection before it had sent all of the file";
    screen.state().update = Update::Failed(release(), why.into());
    screen.wait();
    let place = |start: &str| screen.texts.iter().find(|(text, _)| text.starts_with(start)).unwrap().1;
    let (text, link) = (place("The update has failed"), place("See it"));
    assert!(text.right() < link.left() && text.height() < 20.0, "{text} {link}");
    screen.hover(text.center());
    assert!(screen.sees(&format!("The update has failed: {why}")));
}

#[test]
fn a_loaded_setup_is_started_once_and_closes_the_program() {
    let mut screen = Screen::new(Settings::default());
    screen.state().update = Update::Loaded(release(), "setup.exe".into());
    screen.wait();
    assert_eq!(screen.state().update, Update::None);
    assert_eq!(screen.asked.0.lock().unwrap().iter().filter(|asked| *asked == "start setup.exe").count(), 1);
    assert!(screen.is_closed);
}

#[test]
fn a_setup_that_does_not_start_is_offered_again() {
    let mut screen = Screen::new(Settings::default());
    screen.app.desktop = Box::new(()); // nothing can be started there
    screen.state().update = Update::Loaded(release(), "setup.exe".into());
    screen.wait();
    assert_eq!(screen.state().update, Update::Failed(release(), "the setup could not be started".into()));
    assert!(!screen.is_closed && screen.sees("The update has failed: the setup could not be started"));
}

#[test]
fn an_update_does_not_lose_settings_that_cannot_be_saved() {
    let mut screen = Screen::new(Settings::default());
    screen.app.shared.save_with(|_| Err(std::io::ErrorKind::PermissionDenied.into()));
    screen.state().settings.undercut = 7;
    screen.state().update = Update::Loaded(release(), "setup.exe".into());
    screen.wait();
    assert_eq!(screen.state().update, Update::Failed(release(), "the settings cannot be saved".into()));
    assert!(!screen.is_closed && !screen.asked().contains(&"start setup.exe".to_string()));
}

#[test]
fn an_update_does_not_lose_a_list_that_cannot_be_saved() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().update = Update::Loaded(release(), "setup.exe".into());
    screen.wait();
    assert_eq!(screen.state().update, Update::Failed(release(), "the list cannot be saved".into()));
    assert!(!screen.is_closed && !screen.asked().contains(&"start setup.exe".to_string()));
}

/// Whoever hides the panel after the click would wait for the new version for nothing.
#[test]
fn a_loaded_setup_is_started_while_the_panel_is_hidden() {
    let mut screen = Screen::new(Settings::default());
    screen.state().update = Update::Loaded(release(), "setup.exe".into());
    screen.hidden_frame();
    assert_eq!(screen.state().update, Update::None);
    assert!(screen.is_closed && screen.asked().contains(&"start setup.exe".to_string()));
}
