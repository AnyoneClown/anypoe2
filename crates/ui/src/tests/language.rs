//! The first item in a language that our own font has no letters for: the panel is drawn twice in that frame.

use super::*;
use eframe::egui::pos2;

fn scrolled_down() -> Screen {
    let mut screen = Screen::new(Settings::default());
    for i in 0..40 {
        assert!(screen.state().add(&stone(&format!("Stone {i}"))));
    }
    screen.wait();
    assert!(screen.sees("Stone 39") && !screen.sees("Stone 0"));
    screen.frame(vec![Event::PointerMoved(pos2(200.0, 300.0))]);
    for _ in 0..80 {
        screen.frame(vec![wheel(vec2(0.0, -200.0))]);
    }
    // The wheel goes on for a moment, and that would take the list away from the new item.
    (0..60).for_each(|_| screen.frame(Vec::new()));
    assert!(screen.sees("Stone 0") && !screen.sees("Stone 39"));
    screen
}

/// The same with letters of our own font and with others: how many frames it takes until the item is seen.
#[test]
fn the_list_scrolls_to_a_new_item_in_any_language() {
    let frames = |name: &str| {
        let mut screen = scrolled_down();
        assert!(!screen.app.has_system_fonts);
        assert!(screen.state().add(&stone(name)));
        let frames = (1..30).find(|_| {
            screen.frame(Vec::new());
            screen.sees(name)
        });
        assert!(screen.sees("Stone 39") && !screen.sees("Stone 0"), "{name}: {frames:?}");
        (frames.unwrap(), screen.app.has_system_fonts)
    };
    let (ours, others) = (frames("Another stone"), frames("어두운 길"));
    assert_eq!((ours.1, others.1), (false, true));
    assert!(others.0 <= ours.0, "{ours:?} {others:?}");
}

/// The click comes in the frame that is drawn twice, and does what it does only once.
#[test]
fn a_click_in_that_frame_counts_once() {
    let mut screen = scrolled_down();
    let (pos, before) = (screen.find("Stone 5"), screen.rows().len());
    screen.frame(vec![Event::PointerMoved(pos)]);
    let button = |pressed| Event::PointerButton { pos, button: PointerButton::Middle, pressed, modifiers: Modifiers::NONE };
    screen.frame(vec![button(true)]);
    screen.state().settings.league = "룬의 후예".into();
    screen.frame(vec![button(false)]);
    assert!(screen.app.has_system_fonts);
    screen.wait();
    assert_eq!(screen.rows().len(), before - 1);
    assert!(!screen.sees("Stone 5"));
}

/// The client may be English, and the seller of one of the listings from anywhere.
#[test]
fn the_name_of_a_seller_is_readable_too() {
    let mut screen = Screen::with_stones(Settings::default());
    let mut state = screen.state();
    let (rates, settings) = (state.rates.unwrap(), state.settings.clone());
    let result = state.entries[0].result.as_mut().unwrap();
    std::sync::Arc::make_mut(&mut result.listings[3]).seller = "판매자#1234".into();
    result.estimate_again(&rates, &settings);
    drop(state);
    screen.app.shared.show_details(false);
    screen.wait();
    assert!(!screen.app.has_system_fonts, "nobody can see it");
    screen.app.shared.show_details(true);
    screen.wait();
    assert!(screen.app.has_system_fonts);
}
