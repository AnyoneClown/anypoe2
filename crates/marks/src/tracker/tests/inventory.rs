//! The prices over the inventory: what a click on an item means, and when its price can be seen.

use super::*;
use crate::Tabs;
use settings::Settings;

#[test]
fn a_click_with_ctrl_tells_that_the_inventory_is_open() {
    let (state, now) = (state(&["A", "B", "C"]), Instant::now());
    let mut marks = Marks::default();
    (0..3).for_each(|i| put(&mut marks, (i, 0), i as u64 + 1));
    marks.on_keys(INVENTORY);
    // A merchant has opened it, and the program does not know that.
    click(&mut marks, (1, 0), false, now); // or this may be a step
    click(&mut marks, (7, 0), true, now);
    assert_eq!(shown(&mut marks, &state, now), []);
    click(&mut marks, (0, 0), true, now);
    assert_eq!(shown(&mut marks, &state, now), [(0, true), (1, false), (2, false)]);
    // While the prices are hidden by hand, a waystone that is sent away leaves none.
    marks.set_hidden(true);
    click(&mut marks, (1, 0), true, now);
    marks.set_hidden(false);
    assert_eq!(shown(&mut marks, &state, now), [(0, true), (2, false)]);
    marks.put_other(Container::Inventory, (0, 0));
    marks.put_other(Container::Inventory, (2, 0));
    assert!(marks.board.marks.is_empty());
}

#[test]
fn a_taken_waystone_keeps_its_price_for_the_dialog() {
    let (state, now) = (state(&["A", "B", "C"]), Instant::now());
    let mut marks = Marks::default();
    (0..3).for_each(|i| put(&mut marks, (i, 0), i as u64 + 1));
    click(&mut marks, (7, 3), false, now);
    click_elsewhere(&mut marks, now);
    assert!(shown(&mut marks, &state, now).iter().all(|(_, taken)| !taken));
    click(&mut marks, (0, 0), true, now);
    assert_eq!(shown(&mut marks, &state, now), [(0, true), (1, false), (2, false)]);
    // The next one takes its place, clicks elsewhere do not matter.
    click_elsewhere(&mut marks, now);
    click(&mut marks, (1, 0), false, now);
    assert_eq!(shown(&mut marks, &state, now), [(1, true), (2, false)]);
    assert_eq!(shown(&mut marks, &state, now + TAKEN_TIME), [(2, false)]);
    // Or it is gone when the dialog is closed.
    click(&mut marks, (2, 0), true, now);
    marks.on_keys(ESCAPE);
    assert!(marks.board.marks.is_empty());
}

#[test]
fn marks_follow_the_list() {
    let (mut state, now) = (state(&["A", "B"]), Instant::now());
    let mut marks = Marks::default();
    put(&mut marks, (0, 0), 1);
    put(&mut marks, (1, 0), 2);
    state.clear();
    assert_eq!(shown(&mut marks, &state, now), []);
    state.undo();
    assert_eq!(shown(&mut marks, &state, now).len(), 2);
    state.remove(1);
    state.forget_removed();
    assert_eq!(shown(&mut marks, &state, now), [(1, false)]);
    assert_eq!(marks.board.marks.len(), 1);
}

#[test]
fn a_price_is_over_its_item_only_while_it_can_be_seen() {
    let (tabs, now) = (Tabs::of(&Settings::default()), Instant::now());
    let bag = |cell: Cell| {
        let grid = *Layout::of(FULL_HD, tabs.waystones).grid(Container::Inventory).unwrap();
        let (whole, place) = (grid.whole(), grid.place(cell));
        (whole.left + place.left + place.width / 2, whole.top + place.top + place.height / 2)
    };
    let known = |id| Item::Known(waystone(id));
    let mut marks = Marks::default();
    let (first, second) = (bag((2, 1)), middle(tabs.waystones, (3, 3)));
    assert!(!marks.shows(FULL_HD, first, 1));
    marks.put_at(FULL_HD, &tabs, first, known(1));
    marks.put_at(FULL_HD, &tabs, second, known(2));
    assert!(marks.shows(FULL_HD, first, 1) && marks.shows(FULL_HD, second, 2));
    // Another item, another cell, and a place without cells.
    for (point, id) in [(first, 2), (bag((3, 1)), 1), (second, 1), ((960, 300), 1)] {
        assert!(!marks.shows(FULL_HD, point, id), "{point:?} {id}");
    }
    // Everything the player hides with the second hotkey is brought back by the next press.
    marks.set_hidden(true);
    assert!(!marks.shows(FULL_HD, first, 1) && !marks.shows(FULL_HD, second, 2));
    marks.put_at(FULL_HD, &tabs, first, known(1));
    assert!(marks.shows(FULL_HD, first, 1) && marks.shows(FULL_HD, second, 2));
    // Another tab has been opened, and then the stash has been closed.
    marks.on_click(Target::Tabs, false, now);
    assert!(marks.shows(FULL_HD, first, 1) && !marks.shows(FULL_HD, second, 2));
    marks.on_keys(ESCAPE);
    assert!(!marks.shows(FULL_HD, first, 1));

    // What is asked is how it was before the press, because the press itself brings the price.
    let mut marks = Marks::default();
    let press = |marks: &mut Marks| marks.answer_at(FULL_HD, &tabs, second, known(2));
    assert_eq!([press(&mut marks), press(&mut marks)], [(false, Placed::Over), (true, Placed::Over)]);
    marks.set_hidden(true);
    assert_eq!([press(&mut marks), press(&mut marks)], [(false, Placed::Over), (true, Placed::Over)]);
    marks.on_click(Target::Tabs, false, now);
    assert_eq!(press(&mut marks), (false, Placed::Over));
}
