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

/// The places of the keys in what was pressed.
const INVENTORY: usize = 0;
const CLOSE: usize = 1;
const UP: usize = SINGLE + ARROWS.len();

/// What this one key means without Ctrl and with it.
fn alone_and_with_ctrl(bindings: &Bindings, key: usize) -> [Pressed; 2] {
    let pressed = std::array::from_fn(|i| i == key);
    [false, true].map(|ctrl| meaning(pressed, bindings, Held { ctrl, ..Held::default() }))
}

#[test]
fn a_key_the_player_has_combined_with_ctrl_counts_only_with_it() {
    let with_ctrl = |key: u8| Binding { key: key as u16, with_ctrl: true };
    let usual = Bindings::default();
    let mut walk = usual.walk;
    walk[0] = with_ctrl(b'E');
    let own = Bindings { inventory: with_ctrl(b'B'), close: with_ctrl(b'X'), walk };
    let means = |bindings: &Bindings, key| alone_and_with_ctrl(bindings, key).map(|p| (p.inventory, p.close, p.walk));
    let none = (false, false, false);
    assert_eq!(means(&own, INVENTORY), [none, (true, false, false)]);
    assert_eq!(means(&own, CLOSE), [none, (false, true, false)]);
    assert_eq!(means(&own, UP), [none, (false, false, true)]);
    // The usual ones are as they were: the character rolls with Ctrl held too.
    assert_eq!(means(&usual, INVENTORY), [(true, false, false), none]);
    assert_eq!(means(&usual, CLOSE), [(false, true, false); 2]);
    assert_eq!(means(&usual, UP), [(false, false, true), none]);
    assert_eq!(means(&own, UP + 1), [(false, false, true), none], "only what is written with Ctrl needs it");
}

#[test]
fn alt_and_the_key_of_windows_are_not_for_the_game() {
    for held in [Held { alt: true, ..Held::default() }, Held { windows: true, ..Held::default() }] {
        for with_ctrl in [false, true] {
            let inventory = Binding { key: b'B' as u16, with_ctrl };
            let own = Bindings { inventory, close: inventory, ..Bindings::default() };
            let pressed = std::array::from_fn(|i| [INVENTORY, CLOSE, UP].contains(&i));
            assert_eq!(meaning(pressed, &own, Held { ctrl: with_ctrl, ..held }), Pressed::default());
        }
    }
}
