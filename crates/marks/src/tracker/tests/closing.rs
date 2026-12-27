//! Whatever closes the inventory in the game takes its prices away, and nothing but an open inventory brings them back.

use super::*;
use crate::Tabs;
use journal::{Played, Run};
use settings::Settings;

/// Two items have been priced in the inventory.
fn priced() -> (State, Marks) {
    let mut marks = Marks::default();
    put(&mut marks, (0, 0), 1);
    put(&mut marks, (1, 0), 2);
    (state(&["A", "B"]), marks)
}

fn count(marks: &mut Marks, state: &State) -> usize {
    shown(marks, state, Instant::now()).len()
}

/// The player has come to a map or to the hideout this many seconds ago.
fn travel(state: &mut State, seconds: i64, is_map: bool) {
    let runs = vec![Run { is_map: true, ..Run::default() }];
    let moved = Some(state.maps.now() - seconds);
    state.maps.played = Played { runs, is_inside: is_map, moved, ..Played::default() }.into();
}

#[test]
fn the_prices_go_with_the_inventory_however_it_is_closed() {
    type Close = fn(&mut Marks, &mut State);
    let ways: [(&str, Close); 5] = [
        ("Space", |m, _| m.on_keys(SPACE)),
        ("Escape", |m, _| m.on_keys(ESCAPE)),
        ("the inventory key", |m, _| m.on_keys(INVENTORY)),
        ("the cross", |m, _| m.on_click(Target::Cross, false, Instant::now())),
        ("another area", |_, state| travel(state, 0, true)),
    ];
    for (name, close) in ways {
        let (mut state, mut marks) = priced();
        assert_eq!(count(&mut marks, &state), 2);
        close(&mut marks, &mut state);
        assert_eq!(count(&mut marks, &state), 0, "{name}");
        // The key still means the same: it opens the inventory now, and then it closes it.
        marks.on_keys(INVENTORY);
        assert_eq!(count(&mut marks, &state), 2, "{name}");
        marks.on_keys(INVENTORY);
        assert_eq!(count(&mut marks, &state), 0, "{name}");
        // The stash goes with it.
        store(&mut marks, 0, 1);
        assert_eq!(stored(&mut marks, &state), [0], "{name}");
        close(&mut marks, &mut state);
        if name != "another area" {
            assert!(stored(&mut marks, &state).is_empty() && marks.stash == Stash::Closed, "{name}");
        }
    }
}

#[test]
fn what_closes_everything_opens_nothing() {
    let (state, mut marks) = priced();
    for _ in 0..3 {
        marks.on_keys(SPACE);
        marks.on_click(Target::Cross, false, Instant::now()); // a step, because the inventory is closed
        assert_eq!(count(&mut marks, &state), 0);
    }
    // In a message it is only a space.
    put(&mut marks, (0, 0), 1);
    marks.on_keys(ENTER);
    marks.on_keys(SPACE);
    assert_eq!(count(&mut marks, &state), 2);
}

#[test]
fn another_area_closes_only_what_was_open_before() {
    let (mut state, mut marks) = priced();
    // The log is read a moment later, and the player may have opened the inventory in the new area by then.
    travel(&mut state, 3, false);
    assert_eq!(count(&mut marks, &state), 2);
    // The same area is told about with everything else that is new.
    state.maps.ahead += 7200;
    assert_eq!(count(&mut marks, &state), 2);
    travel(&mut state, 0, false);
    assert_eq!(count(&mut marks, &state), 0, "the clock on the wall is not that of the world");
    put(&mut marks, (0, 0), 1);
    assert_eq!(count(&mut marks, &state), 2, "it closes them once, even if the clocks do not agree");
}

#[test]
fn in_a_map_there_is_no_stash_to_search_and_nobody_to_sell_to() {
    let now = Instant::now();
    let search: [fn(&mut Marks); 2] = [|m| m.on_keys(SEARCH), |m| m.on_click(Target::Search, false, Instant::now())];
    for (is_map, left) in [(true, 0), (false, 2)] {
        for begin in search {
            let (mut state, mut marks) = priced();
            travel(&mut state, 9, is_map);
            assert_eq!(count(&mut marks, &state), 2);
            begin(&mut marks);
            marks.on_keys(INVENTORY);
            assert_eq!(count(&mut marks, &state), left, "is a map: {is_map}");
        }
        // A skill of the second row is used where a priced item lies when the inventory is open.
        let (mut state, mut marks) = priced();
        travel(&mut state, 9, is_map);
        count(&mut marks, &state);
        marks.on_keys(SPACE);
        click(&mut marks, (0, 0), true, now);
        assert_eq!(count(&mut marks, &state), left, "is a map: {is_map}");
    }
}

#[test]
fn an_answer_that_comes_after_everything_was_closed_brings_nothing_back() {
    let (state, tabs) = (state(&["A", "B"]), Tabs::of(&Settings::default()));
    let inventory = *Layout::of(FULL_HD, tabs.waystones).grid(Container::Inventory).unwrap();
    let (whole, place) = (inventory.whole(), inventory.place((3, 0)));
    let bag = (whole.left + place.left + place.width / 2, whole.top + place.top + place.height / 2);
    let answer = |marks: &mut Marks, point| marks.answer_at(FULL_HD, &tabs, point, Item::Known(waystone(2)));
    for close in [SPACE, ESCAPE, INVENTORY] {
        for point in [bag, middle(tabs.waystones, (3, 3))] {
            let mut marks = Marks::default();
            put(&mut marks, (0, 0), 1);
            marks.on_press();
            marks.on_keys(close);
            answer(&mut marks, point);
            assert!(count(&mut marks, &state) == 0 && stored(&mut marks, &state).is_empty());
            // It is known all the same, and the next press counts again.
            marks.on_press();
            answer(&mut marks, point);
            assert_eq!(count(&mut marks, &state) + stored(&mut marks, &state).len(), 2);
        }
    }
}
