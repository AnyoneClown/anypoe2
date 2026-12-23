//! What the keys mean: typing, walking, and opening and closing the inventory.

use super::*;

#[test]
fn typing_does_not_hide_the_prices() {
    let (state, now) = (state(&["A"]), Instant::now());
    let mut marks = Marks::default();
    put(&mut marks, (0, 0), 1);
    // A message in the chat, a search ended with a click, and one ended with Enter.
    for (start, end) in [(ENTER, Some(ENTER)), (SEARCH, None)] {
        marks.on_keys(start);
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now).len(), 1);
        match end {
            Some(end) => marks.on_keys(end),
            None => click_elsewhere(&mut marks, now),
        }
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now), []);
        marks.on_keys(INVENTORY);
    }
    // Here Enter confirms the price of an item with no mark, and nothing is typed after it.
    click(&mut marks, (5, 0), true, now);
    click_elsewhere(&mut marks, now);
    marks.on_keys(ENTER);
    marks.on_keys(INVENTORY);
    assert_eq!(shown(&mut marks, &state, now), []);
    marks.on_keys(INVENTORY);
    // The same for a marked one, and then a message is written.
    put(&mut marks, (1, 0), 1);
    click(&mut marks, (0, 0), true, now);
    marks.on_keys(ENTER);
    for key in [ENTER, INVENTORY, ENTER] {
        marks.on_keys(key);
        assert_eq!(shown(&mut marks, &state, now).len(), 2);
    }
    marks.on_keys(INVENTORY);
    assert_eq!(shown(&mut marks, &state, now), []);
    marks.on_keys(INVENTORY);

    // Nobody follows the keys without marks, so the end of a search may be missed.
    marks.on_keys(SEARCH);
    [(0, 0), (1, 0)].into_iter().for_each(|cell| marks.put_other(Container::Inventory, cell));
    put(&mut marks, (0, 0), 1);
    marks.on_keys(INVENTORY);
    assert_eq!(shown(&mut marks, &state, now), []);
}

#[test]
fn marks_are_shown_with_the_inventory() {
    let (state, now) = (state(&["A", "B"]), Instant::now());
    let mut marks = Marks::default();
    marks.on_keys(INVENTORY);
    assert_eq!(shown(&mut marks, &state, now), []);
    put(&mut marks, (0, 0), 1);
    put(&mut marks, (3, 1), 2);
    assert_eq!(shown(&mut marks, &state, now), [(0, false), (3, false)]);
    for closing in [INVENTORY, ESCAPE] {
        marks.on_keys(closing);
        assert_eq!(shown(&mut marks, &state, now), []);
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now).len(), 2);
    }
    // Hidden by hand, they come back only when the inventory is open.
    marks.set_hidden(true);
    assert_eq!(shown(&mut marks, &state, now), []);
    marks.on_keys(INVENTORY);
    marks.set_hidden(false);
    assert_eq!(shown(&mut marks, &state, now), []);
    marks.on_keys(INVENTORY);
    assert_eq!(shown(&mut marks, &state, now).len(), 2);
    // Another waystone in the same cell, and the same one in two cells.
    put(&mut marks, (0, 0), 2);
    assert_eq!(shown(&mut marks, &state, now), [(3, false), (0, false)]);
}

#[test]
fn a_search_shows_no_prices_that_were_hidden() {
    let (state, now) = (state(&["A"]), Instant::now());
    let mut marks = Marks::default();
    put(&mut marks, (3, 0), 1);
    marks.on_keys(ESCAPE);
    marks.on_click(Target::Search, false, now);
    marks.on_keys(INVENTORY);
    assert_eq!(shown(&mut marks, &state, now), []);
}

#[test]
fn the_stash_opens_and_closes_the_inventory() {
    let (state, now) = (state(&["A", "B"]), Instant::now());
    let mut marks = Marks::default();
    put(&mut marks, (3, 0), 1);
    // Without the stash one may walk with an open inventory.
    for key in [WALK, ARROW] {
        marks.on_keys(key);
        assert_eq!(shown(&mut marks, &state, now).len(), 1);
    }
    marks.on_click(Target::World, false, now);
    assert_eq!(shown(&mut marks, &state, now).len(), 1);
    marks.on_keys(ESCAPE);
    store(&mut marks, 0, 2);
    assert_eq!(shown(&mut marks, &state, now), [(3, false)]);
    // Another tab does not close it, but walking away does.
    marks.on_keys(ARROW);
    assert_eq!(shown(&mut marks, &state, now), [(3, false)]);
    marks.on_keys(WALK);
    assert_eq!(shown(&mut marks, &state, now), []);

    // The only waystone is taken out of the stash, which is still open.
    let mut marks = Marks::default();
    store(&mut marks, 0, 2);
    marks.on_click(Target::Cell(Container::Stash, (0, 0)), true, now);
    assert!(marks.board.marks.is_empty() && marks.needs_keys());
    marks.on_keys(WALK);
    assert!(!marks.needs_keys());
    put(&mut marks, (3, 0), 1);
    marks.on_keys(WALK);
    assert_eq!(shown(&mut marks, &state, now), [(3, false)]);
}

#[test]
fn what_is_written_does_not_move_the_character() {
    let (state, now) = (state(&["A", "B"]), Instant::now());
    let mut marks = Marks::default();
    put(&mut marks, (3, 0), 1);
    let written = |marks: &mut Marks| [INVENTORY, WALK, ARROW].into_iter().for_each(|key| marks.on_keys(key));
    // The stash was opened, but nothing is priced in it.
    marks.on_click(Target::Search, false, now);
    written(&mut marks);
    assert_eq!(shown(&mut marks, &state, now).len(), 1);
    // No tab of the stash asks for a price, so Enter opens the chat.
    store(&mut marks, 0, 2);
    click(&mut marks, (7, 0), true, now);
    marks.on_keys(ENTER);
    written(&mut marks);
    marks.on_keys(ENTER);
    assert_eq!((shown(&mut marks, &state, now).len(), stored(&mut marks, &state)), (1, vec![0]));
    marks.on_keys(WALK);
    assert_eq!(shown(&mut marks, &state, now), []);

    // A dialog that did not appear is forgotten.
    put(&mut marks, (3, 0), 1);
    click(&mut marks, (7, 0), true, now);
    assert_eq!(shown(&mut marks, &state, now + TAKEN_TIME).len(), 1);
    marks.on_keys(ENTER);
    written(&mut marks);
    assert_eq!(shown(&mut marks, &state, now).len(), 1);
}
