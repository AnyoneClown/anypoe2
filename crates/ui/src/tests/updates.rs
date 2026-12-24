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
fn a_loaded_setup_is_started_once_and_closes_the_program() {
    let mut screen = Screen::new(Settings::default());
    screen.state().update = Update::Loaded("setup.exe".into());
    screen.wait();
    assert_eq!(screen.state().update, Update::None);
    assert_eq!(screen.asked.0.lock().unwrap().iter().filter(|asked| *asked == "start setup.exe").count(), 1);
    assert!(screen.is_closed);
}
