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
    click(&mut marks, (7, 0), false, now);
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
fn a_price_does_not_come_back_over_what_was_clicked_while_the_inventory_seemed_closed() {
    let (state, now) = (state(&["A", "B", "C", "D"]), Instant::now());
    let priced = |close: Pressed| {
        let mut marks = Marks::default();
        (0..3).for_each(|i| put(&mut marks, (i, 0), i as u64 + 1));
        marks.on_keys(close);
        // This click opens the stash, which may stand where an item of the open inventory would be.
        if close == SPACE {
            click(&mut marks, (0, 0), false, now)
        } else {
            marks.on_click(Target::World, false, now)
        }
        marks
    };
    for close in [ESCAPE, INVENTORY, SPACE] {
        // The stash has opened it, and an orb is used on two of the waystones.
        let mut marks = priced(close);
        (0..2).for_each(|column| click(&mut marks, (column, 0), false, now));
        assert_eq!(marks.inventory(), [3]);
        // The next item that is copied tells that it is open.
        marks.on_press();
        put(&mut marks, (0, 0), 4);
        assert_eq!(shown(&mut marks, &state, now), [(2, false), (0, false)]);

        // Or everything is closed before that, and the inventory is opened with its key later.
        for end in [ESCAPE, WALK, SPACE] {
            let mut marks = priced(close);
            (0..2).for_each(|column| click(&mut marks, (column, 0), false, now));
            marks.on_keys(end);
            marks.on_keys(INVENTORY);
            assert_eq!(shown(&mut marks, &state, now), [(2, false)]);
        }

        // In a map nothing but its key opens the inventory, so these are steps and skills.
        let mut marks = priced(close);
        marks.in_map = true;
        (0..3).for_each(|column| click(&mut marks, (column, 0), column == 2, now));
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now).len(), 3);
    }
}

#[test]
fn one_step_in_the_hideout_takes_no_price_from_the_closed_inventory() {
    let (state, now) = (state(&["A", "B", "C", "D"]), Instant::now());
    type Close = fn(&mut Marks);
    let ways: [(&str, Close); 4] = [
        ("Space", |marks| marks.on_keys(SPACE)),
        ("Escape", |marks| marks.on_keys(ESCAPE)),
        ("the inventory key", |marks| marks.on_keys(INVENTORY)),
        ("the cross", |marks| marks.on_click(Target::Cross, false, Instant::now())),
    ];
    for (name, close) in ways {
        let mut marks = Marks::default();
        // The player has walked here with the mouse, and has opened the inventory with its key.
        (0..3).for_each(|column| click(&mut marks, (column, 0), false, now));
        marks.on_keys(INVENTORY);
        (0..3).for_each(|i| put(&mut marks, (i, 0), i as u64 + 1));
        marks.put(Container::Inventory, (3, 0), (0, 0), Known { class: Class::Good, ..waystone(4) });
        // The key opens what is closed too, and the others close it whatever was clicked before.
        if name != "the inventory key" {
            click_elsewhere(&mut marks, now);
        }
        close(&mut marks);
        // Now only a click can open the stash or a merchant, so the first one is on no item.
        marks.on_right_click(Target::Cell(Container::Inventory, (3, 0)), now);
        click(&mut marks, (1, 0), false, now);
        assert_eq!(marks.inventory(), [1, 2, 3], "{name}: the total of the inventory");
        marks.on_keys(INVENTORY);
        assert_eq!(shown(&mut marks, &state, now).len(), 4, "{name}");
    }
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
fn everything_priced_in_the_inventory_can_be_added_up() {
    let (mut state, now) = (state(&["A", "B", "C", "D", "E"]), Instant::now());
    let mut marks = Marks::default();
    put(&mut marks, (0, 0), 1);
    put(&mut marks, (1, 0), 1); // it reads the same
    marks.put(Container::Inventory, (2, 0), (0, 0), tablet(2));
    marks.put(Container::Inventory, (3, 0), (0, 0), Known { class: Class::Good, ..waystone(3) });
    put(&mut marks, (4, 0), 4);
    store(&mut marks, 0, 5);
    assert_eq!(marks.inventory(), [1, 1, 2, 4], "neither the stack nor what is in the stash");
    // It does not matter whether it is open, or whether its prices are hidden.
    marks.on_keys(ESCAPE);
    marks.set_hidden(true);
    assert_eq!(marks.inventory(), [1, 1, 2, 4]);
    marks.set_hidden(false);
    marks.on_keys(INVENTORY);
    click(&mut marks, (4, 0), true, now);
    assert_eq!(marks.inventory(), [1, 1, 2], "it has been sold or put away");
    state.remove(2);
    marks.tidy(&state, now);
    assert_eq!(marks.inventory(), [1, 1]);
}

#[test]
fn what_goes_to_a_tab_of_the_stash_needs_no_price_there() {
    let (state, now) = (state(&["A", "B", "C", "D"]), Instant::now());
    let tabs = Tabs::of(&Settings::default());
    let mut marks = Marks::default();
    (0..3).for_each(|i| put(&mut marks, (i, 0), i as u64 + 1));
    let send = |marks: &mut Marks, column: i32| {
        click(marks, (column, 0), true, now);
        marks.on_stored(Target::Cell(Container::Inventory, (column, 0)));
    };
    // The shop may be open, and it asks for the price.
    send(&mut marks, 0);
    assert_eq!(shown(&mut marks, &state, now), [(0, true), (1, false), (2, false)]);
    marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (0, 0)), listed(4));
    send(&mut marks, 0);
    assert_eq!(shown(&mut marks, &state, now), [(0, true), (1, false), (2, false)]);
    // Now it is a tab of the stash. What has no price itself says nothing about the last one.
    marks.on_keys(ESCAPE);
    marks.put_at(FULL_HD, &tabs, middle(tabs.waystones, (3, 3)), Item::Known(waystone(4)));
    click(&mut marks, (1, 0), false, now);
    send(&mut marks, 7);
    assert_eq!(shown(&mut marks, &state, now), [(1, true), (2, false)]);
    send(&mut marks, 2);
    assert_eq!(shown(&mut marks, &state, now), []);
    assert!(!marks.is_waiting());
}

#[test]
fn a_used_stack_loses_its_price() {
    let (state, now) = (state(&["A", "B"]), Instant::now());
    let mut marks = Marks::default();
    put(&mut marks, (0, 0), 1);
    marks.put(Container::Inventory, (1, 0), (0, 0), Known { class: Class::Good, ..waystone(2) });
    let press = |marks: &mut Marks, column: i32| marks.on_right_click(Target::Cell(Container::Inventory, (column, 0)), now);
    // In a map, while the inventory is closed, the right button is only a skill.
    marks.on_keys(INVENTORY);
    marks.in_map = true;
    press(&mut marks, 1);
    marks.on_keys(INVENTORY);
    assert_eq!(shown(&mut marks, &state, now), [(0, false), (1, false)]);
    press(&mut marks, 0);
    press(&mut marks, 1);
    assert_eq!(shown(&mut marks, &state, now), [(0, false)], "a waystone is not used like this");
    // Elsewhere the stash may have opened it.
    marks.put(Container::Inventory, (1, 0), (0, 0), Known { class: Class::Good, ..waystone(2) });
    marks.on_keys(INVENTORY);
    marks.on_click(Target::World, false, now);
    press(&mut marks, 1);
    marks.on_keys(INVENTORY);
    assert_eq!(shown(&mut marks, &state, now), [(0, false)]);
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

/// It takes one cell like a waystone, but nobody has told in which tab of the stash it is kept.
#[test]
fn what_is_sold_only_on_trade_gets_its_price_in_the_inventory() {
    let (mut marks, tabs, game) = (Marks::default(), Tabs::of(&Settings::default()), crate::testing::FULL_HD);
    let layout = crate::testing::of(game, StashTab::Waystones);
    let middle = |container, cell| {
        let grid = layout.grid(container).unwrap();
        let (whole, cell) = (grid.whole(), grid.place(cell));
        (whole.left + cell.left + cell.width / 2, whole.top + cell.top + cell.height / 2)
    };
    let key = Known { class: Class::Piece, ..waystone(2) };
    let in_inventory = middle(Container::Inventory, (2, 1));
    assert_eq!(marks.answer_at(game, &tabs, in_inventory, Item::Known(key)), (false, Placed::Over));
    assert_eq!(marks.answer_at(game, &tabs, in_inventory, Item::Known(key)), (true, Placed::Over));
    assert!(marks.inventory().is_empty(), "only waystones and tablets are added up");
    assert_eq!(marks.put_at(game, &tabs, middle(Container::Stash, (3, 3)), Item::Known(key)), Placed::Nowhere);
}

/// It takes more than one cell, and nobody knows which of them the cursor was on.
#[test]
fn a_rare_item_gets_no_price_over_it() {
    let mut marks = Marks::default();
    let tabs = Tabs::of(&Settings::default());
    let inventory = *crate::testing::of(crate::testing::FULL_HD, StashTab::Off).grid(Container::Inventory).unwrap();
    let point = |cell| {
        let (whole, cell) = (inventory.whole(), inventory.place(cell));
        (whole.left + cell.left + cell.width / 2, whole.top + cell.top + cell.height / 2)
    };
    let game = crate::testing::FULL_HD;
    assert_eq!(marks.put_at(game, &tabs, point((2, 1)), Item::Known(waystone(1))), Placed::Over);
    let boots = Known { class: Class::Gear, ..waystone(2) };
    assert_eq!(marks.put_at(game, &tabs, point((5, 1)), Item::Known(boots)), Placed::Nowhere);
    assert_eq!(marks.inventory(), [1]);
    // It lies where the waystone was, so that one is gone.
    assert_eq!(marks.put_at(game, &tabs, point((2, 1)), Item::Known(boots)), Placed::Nowhere);
    assert!(marks.inventory().is_empty());
}
