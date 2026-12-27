//! What the panel asks the system for.

use super::*;
use eframe::egui::pos2;

#[test]
fn saved_settings_reach_the_window_and_the_hotkeys() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.asked();
    screen.open_settings("Hotkeys");
    assert_eq!(screen.asked(), ["take the keyboard"]);
    screen.app.settings.as_mut().unwrap().draft.scale = 120;
    screen.click("Save");
    assert_eq!(screen.asked(), ["look 120% 100%", "read the settings", "give the keyboard back"]);
}

#[test]
fn another_opacity_is_shown_at_once_and_taken_back() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Panel");
    screen.asked();
    screen.app.settings.as_mut().unwrap().draft.opacity = 70;
    let preview = Settings { opacity: 70, ..screen.state().settings.clone() };
    screen.app.apply(&screen.context.clone(), Action::Preview(Box::new(preview)));
    assert_eq!(screen.asked(), ["look 100% 70%"]);
    screen.click("Cancel");
    assert_eq!(screen.asked(), ["look 100% 100%", "give the keyboard back"]);
}

#[test]
fn the_panel_is_moved_by_its_title() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.asked();
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let (from, to) = (pos2(200.0, 17.0), pos2(230.0, 40.0));
    screen.frame(vec![Event::PointerMoved(from)]);
    screen.frame(vec![button(from, true)]);
    screen.frame(vec![Event::PointerMoved(to)]);
    screen.frame(vec![Event::PointerMoved(to + vec2(5.0, 0.0))]);
    screen.frame(vec![button(to, false)]);
    let asked = screen.asked();
    assert_eq!((asked.first().unwrap().as_str(), asked.contains(&"drag".into())), ("begin to drag", true));
    assert_eq!(asked[asked.len() - 3..], ["drop", "look 100% 100%", "read the settings"]);
    assert_eq!(screen.state().settings.free_position, Some([7, 8]));
}

#[test]
fn a_price_is_copied_and_its_search_is_opened() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.asked();
    screen.click("Note");
    assert_eq!(screen.asked(), ["copy ~b/o 22 chaos"]);
    assert_eq!(screen.footer()[0], "Copied ~b/o 22 chaos");
    screen.click("Trade");
    assert_eq!(screen.asked(), ["open "]);
}

#[test]
fn an_item_on_the_clipboard_is_added() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.asked();
    screen.click("Paste");
    assert_eq!(screen.asked(), ["paste"]);
    assert_eq!(screen.rows()[0], "Planar Challenge");
}

#[test]
fn the_panel_is_minimized_by_its_button() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.asked();
    screen.click_at(pos2(SIZE.x - 51.0, 17.0));
    // The title is under the button, and only the window knows whether it has been moved.
    assert_eq!(screen.asked(), ["begin to drag", "drop", "minimize"]);
}

#[test]
fn the_name_of_the_league_is_whole_beside_the_rate() {
    let league = "Conquerors of Wraeclast";
    let mut screen = Screen::with_stones(Settings { league: league.into(), ..Default::default() });
    let place = |screen: &Screen, name: &str| screen.texts.iter().find(|(text, _)| text == name).unwrap().1;
    let beside = place(&screen, league);
    screen.app.open_shop(false);
    screen.state().rates = None;
    screen.wait();
    assert_eq!(place(&screen, league), beside, "alone it is not longer");
    screen.hover(beside.center());
    assert_eq!(screen.texts.iter().filter(|(text, _)| text == league).count(), 1, "there is nothing to add");
    // The hint has the whole name of a longer one.
    let longer = "Hardcore Conquerors of the whole of Wraeclast (PL12345)";
    screen.state().settings.league = longer.into();
    screen.click("Prices");
    screen.wait();
    screen.hover(place(&screen, longer).center());
    assert_eq!(screen.texts.iter().filter(|(text, _)| text == longer).count(), 2);
}
