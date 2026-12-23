//! The prices in the tabs of the stash, and how the open one is recognised by what was copied in it.

use super::*;

#[test]
fn prices_in_the_stash_are_shown_with_their_tab() {
    let (state, now) = (state(&["A", "B", "C"]), Instant::now());
    let mut marks = Marks::default();
    let store = |marks: &mut Marks, cell, id| marks.put(Container::Stash, cell, (0, 0), waystone(id));
    let columns = |marks: &mut Marks| shown_in(marks, &state, now, Container::Stash).iter().map(|(c, _)| *c).collect::<Vec<_>>();
    type Change = fn(&mut Marks, Instant);
    let other_tab: [(&str, Change); 8] = [
        ("a click on a tab", |m, now| m.on_click(Target::Tabs, false, now)),
        ("an arrow", |m, _| m.on_keys(ARROW)),
        ("the wheel over the tabs", |m, _| m.on_wheel(Target::Tabs, false)),
        ("the wheel with Ctrl", |m, _| m.on_wheel(Target::World, true)),
        ("Escape", |m, _| m.on_keys(ESCAPE)),
        ("the inventory key", |m, _| m.on_keys(INVENTORY)),
        ("a step", |m, _| m.on_keys(WALK)),
        ("a click in the world", |m, now| m.on_click(Target::World, false, now)),
    ];
    store(&mut marks, (0, 0), 1);
    store(&mut marks, (1, 0), 2);
    assert_eq!(columns(&mut marks), [0, 1]);
    for (name, change) in other_tab {
        change(&mut marks, now);
        assert!(columns(&mut marks).is_empty(), "{name}");
        assert!(!marks.is_stash_shown());
        // One waystone in its place is enough to recognise the tab.
        store(&mut marks, (1, 0), 2);
        assert_eq!(columns(&mut marks), [0, 1], "{name}");
    }
    // None of these change the tab.
    marks.on_wheel(Target::Nothing, false);
    marks.on_click(Target::Nothing, false, now);
    marks.on_click(Target::Search, false, now);
    [INVENTORY, WALK, ARROW].into_iter().for_each(|key| marks.on_keys(key));
    assert_eq!(columns(&mut marks), [0, 1]);
    marks.on_click(Target::Nothing, false, now);

    // Another tab has its own prices, and the first one is still known.
    marks.on_click(Target::Tabs, false, now);
    store(&mut marks, (0, 0), 3);
    store(&mut marks, (4, 2), 1);
    assert_eq!(columns(&mut marks), [0, 4]);
    store(&mut marks, (1, 0), 2);
    assert_eq!(columns(&mut marks), [1], "a change of the tab nobody noticed");
    store(&mut marks, (1, 0), 3);
    assert_eq!(columns(&mut marks), [1], "it was a third tab");
    marks.put_other(Container::Stash, (1, 0));
    assert!(columns(&mut marks).is_empty());
    marks.put_other(Container::Stash, (1, 0));

    // A clicked item is not there any more.
    store(&mut marks, (1, 0), 2);
    store(&mut marks, (0, 0), 1);
    marks.on_click(Target::Cell(Container::Stash, (0, 0)), true, now);
    assert_eq!(columns(&mut marks), [1]);
    store(&mut marks, (0, 0), 2);
    assert_eq!(columns(&mut marks), [1, 0]);
    marks.set_hidden(true);
    assert!(columns(&mut marks).is_empty());
    marks.clear();
    assert!(!marks.needs_keys());
}

#[test]
fn a_tab_priced_in_parts_gets_all_its_prices() {
    let (state, now) = (state(&["A", "B", "C", "D"]), Instant::now());
    let mut marks = Marks::default();
    store(&mut marks, 0, 1);
    store(&mut marks, 1, 2);
    marks.on_click(Target::Tabs, false, now);
    // Back again, but this is a waystone it does not know yet.
    store(&mut marks, 2, 3);
    assert_eq!(stored(&mut marks, &state), [2]);
    store(&mut marks, 0, 1);
    assert_eq!(stored(&mut marks, &state), [0, 1, 2]);
    marks.on_keys(ESCAPE);
    store(&mut marks, 2, 3);
    assert_eq!(stored(&mut marks, &state), [0, 1, 2]);

    // What was clicked before the tab was recognised has probably changed.
    marks.on_click(Target::Tabs, false, now);
    marks.on_click(Target::Cell(Container::Stash, (0, 0)), false, now);
    store(&mut marks, 3, 4);
    store(&mut marks, 1, 2);
    assert_eq!(stored(&mut marks, &state), [1, 2, 3]);
    // This was in an unknown tab, perhaps in this one: no price is better than a wrong one.
    marks.on_click(Target::Tabs, false, now);
    marks.on_click(Target::Cell(Container::Stash, (1, 0)), false, now);
    marks.on_click(Target::Tabs, false, now);
    store(&mut marks, 2, 3);
    assert_eq!(stored(&mut marks, &state), [2, 3]);
    // While the stash seems to be closed, a click may be a step, but not one with Ctrl.
    marks.on_keys(WALK);
    marks.on_click(Target::Cell(Container::Stash, (2, 0)), false, now);
    marks.on_click(Target::Cell(Container::Stash, (3, 0)), true, now);
    marks.on_keys(ESCAPE);
    store(&mut marks, 2, 3);
    assert_eq!(stored(&mut marks, &state), [2]);
}

#[test]
fn a_waystone_removed_from_the_list_can_be_priced_again() {
    let mut state = state(&["A", "B"]);
    let mut marks = Marks::default();
    store(&mut marks, 0, 1);
    store(&mut marks, 1, 2);
    state.remove(1);
    assert_eq!(stored(&mut marks, &state), [1]);
    assert!(state.add(&text("A")));
    store(&mut marks, 0, state.selected.unwrap());
    assert_eq!(stored(&mut marks, &state), [0, 1], "it is the same tab");
}

#[test]
fn items_that_read_the_same_do_not_tell_which_tab_is_open() {
    let (plain, now) = (Known { is_distinct: false, ..tablet(1) }, Instant::now());
    let mut marks = Marks::default();
    let put = |marks: &mut Marks, item: Known, column: i32| marks.put(Container::Stash, (column, 0), (0, 0), item);
    put(&mut marks, plain, 0);
    put(&mut marks, tablet(2), 1);
    put(&mut marks, plain, 0);
    assert_eq!(entries(&marks), [(0, 1), (1, 2)]);
    // Another tab has the same tablet in the same cell.
    marks.on_click(Target::Tabs, false, now);
    put(&mut marks, plain, 0);
    assert_eq!(entries(&marks), [(0, 1)]);
    put(&mut marks, tablet(3), 1);
    assert_eq!(entries(&marks), [(0, 1), (1, 3)]);
    // This one there is only once.
    marks.on_click(Target::Tabs, false, now);
    put(&mut marks, tablet(2), 1);
    assert_eq!(entries(&marks), [(0, 1), (1, 2)]);

    let mut state = State::default();
    for (rarity, name, distinct) in [("Normal", "", false), ("Magic", "Teeming ", true), ("Unique", "Visions of Paradise\n", false)] {
        let base = if rarity == "Unique" { "Ritual Tablet" } else { "Breach Tablet" };
        assert!(state.add(&format!("Item Class: Tablet\nRarity: {rarity}\n{name}{base}\n--------\n10 uses remaining\n")));
        let known = Known::of(&state.entries[0]);
        assert_eq!((known.class, known.is_distinct), (Class::Tablet, distinct), "{rarity}");
    }
}
