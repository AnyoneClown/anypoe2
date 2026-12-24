//! Which presses count. What they mean for the prices is tested in `marks`.

use super::*;

/// What Windows tells about a key that is held, and about one that was pressed and released since the last question.
const HELD: i16 = i16::MIN;
const TAPPED: i16 = 1;

/// Whether the left button counts as pressed now.
fn is_click(keys: &mut Keys, reported: Option<u16>, state: i16) -> bool {
    let mut watched = [0; WATCHED];
    watched[4] = VK_LBUTTON;
    let pressed = keys.compare(watched, reported, |key| if key == VK_LBUTTON { state } else { 0 });
    assert_eq!(pressed.iter().filter(|pressed| **pressed).count(), pressed[4] as usize, "nothing else was pressed");
    pressed[4]
}

#[test]
fn a_click_counts_once_whoever_sees_it_first() {
    let mut keys = Keys::default();
    // The report may come before the state of the button has changed, and then the timer looks at it too.
    for state in [0, HELD, HELD | TAPPED] {
        assert!(is_click(&mut keys, Some(VK_LBUTTON), state));
        assert!(!is_click(&mut keys, None, HELD));
        assert!(!is_click(&mut keys, None, 0));
    }
    // Or the timer is the first.
    assert!(is_click(&mut keys, None, HELD | TAPPED));
    assert!(!is_click(&mut keys, Some(VK_LBUTTON), HELD));
    assert!(!is_click(&mut keys, None, TAPPED), "it is released");
    // Without a report, a short click is still noticed.
    assert!(is_click(&mut keys, None, TAPPED));
    // The other button is not this one.
    assert!(!is_click(&mut keys, Some(VK_MBUTTON), 0));
}
