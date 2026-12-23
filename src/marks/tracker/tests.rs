use super::*;
use crate::marks::layout::tests::{layout, of, FULL_HD};
use crate::marks::Area;
use crate::settings::Settings;

fn state(names: &[&str]) -> State {
    let mut state = State::default();
    for name in names {
        assert!(state.add(&format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nPack Size: +20%\n")));
    }
    state
}

const NOTHING: Pressed = Pressed { inventory: false, escape: false, enter: false, search: false, arrow: false, walk: false };
const INVENTORY: Pressed = Pressed { inventory: true, ..NOTHING };
const ESCAPE: Pressed = Pressed { escape: true, ..NOTHING };
const ENTER: Pressed = Pressed { enter: true, ..NOTHING };
const SEARCH: Pressed = Pressed { search: true, ..NOTHING };
const ARROW: Pressed = Pressed { arrow: true, ..NOTHING };
const WALK: Pressed = Pressed { walk: true, ..NOTHING };

fn waystone(id: u64) -> Known {
    Known { id, class: Class::Waystone, is_distinct: true, is_listed: false }
}

fn tablet(id: u64) -> Known {
    Known { class: Class::Tablet, ..waystone(id) }
}

fn put(marks: &mut Marks, cell: Cell, id: u64) {
    marks.put(Container::Inventory, cell, (0, 0), waystone(id));
}

fn click(marks: &mut Marks, cell: Cell, ctrl: bool, now: Instant) {
    marks.on_click(Target::Cell(Container::Inventory, cell), ctrl, now);
}

fn click_elsewhere(marks: &mut Marks, now: Instant) {
    marks.on_click(Target::Nothing, false, now);
}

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

/// The left edges of the marks, and which of them is taken.
fn shown(marks: &mut Marks, state: &State, now: Instant) -> Vec<(i32, bool)> {
    shown_in(marks, state, now, Container::Inventory)
}

fn shown_in(marks: &mut Marks, state: &State, now: Instant, container: Container) -> Vec<(i32, bool)> {
    let layout = of(FULL_HD, StashTab::Waystones);
    let grid = layout.grid(container).unwrap();
    let column = |left: i32| (left as f32 / grid.cell).round() as i32;
    marks.tidy(state, now);
    marks.stamps(state, container, grid).iter().map(|s| (column(s.area.left), s.taken)).collect()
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

/// Prices a waystone in the first row of the stash.
fn store(marks: &mut Marks, column: i32, id: u64) {
    marks.put(Container::Stash, (column, 0), (0, 0), waystone(id));
}

fn stored(marks: &mut Marks, state: &State) -> Vec<i32> {
    let mut columns: Vec<i32> = shown_in(marks, state, Instant::now(), Container::Stash).iter().map(|(column, _)| *column).collect();
    columns.sort();
    columns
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

/// The prices of the stash by columns: the number of the entry in each.
fn entries(marks: &Marks) -> Vec<(i32, u64)> {
    let Stash::Page(page) = marks.stash else { return Vec::new() };
    let mut entries: Vec<_> = marks.board.marks.iter().filter(|m| m.place == Place::Page(page)).map(|m| (m.cell.0, m.item.id)).collect();
    entries.sort();
    entries
}

#[test]
fn a_crafted_waystone_never_gets_its_old_price_back() {
    let now = Instant::now();
    let tabs = |marks: &mut Marks| marks.on_click(Target::Tabs, false, now);
    let craft = |marks: &mut Marks, column: i32| marks.on_click(Target::Cell(Container::Stash, (column, 0)), false, now);
    let priced = || {
        let mut marks = Marks::default();
        (0..3).for_each(|i| store(&mut marks, i, i as u64 + 1));
        marks
    };

    // The orb comes from another tab.
    let mut marks = priced();
    tabs(&mut marks);
    craft(&mut marks, 0);
    store(&mut marks, 0, 11);
    assert_eq!(entries(&marks), [(0, 11)]);
    store(&mut marks, 1, 2);
    assert_eq!(entries(&marks), [(0, 11), (1, 2), (2, 3)]);

    // The same, but something new was priced before.
    let mut marks = priced();
    tabs(&mut marks);
    store(&mut marks, 5, 6);
    craft(&mut marks, 0);
    store(&mut marks, 0, 11);
    store(&mut marks, 1, 2);
    assert_eq!(entries(&marks), [(0, 11), (1, 2), (2, 3), (5, 6)]);

    // It was priced again or taken, and the tab was left before it was recognised.
    for leave in [ESCAPE, WALK, ARROW] {
        for again in [true, false] {
            let mut marks = priced();
            marks.on_keys(ESCAPE);
            store(&mut marks, 5, 6);
            craft(&mut marks, 0);
            if again {
                store(&mut marks, 0, 11);
            }
            marks.on_keys(leave);
            store(&mut marks, 1, 2);
            assert_eq!(entries(&marks), [(1, 2), (2, 3)]);
        }
    }

    // What is taken from another tab does not matter to this one.
    let mut marks = priced();
    tabs(&mut marks);
    (0..3).for_each(|i| store(&mut marks, i, i as u64 + 21));
    craft(&mut marks, 0);
    craft(&mut marks, 2);
    tabs(&mut marks);
    store(&mut marks, 1, 2);
    assert_eq!(entries(&marks), [(0, 1), (1, 2), (2, 3)]);

    // Two of them, with a visit to the orbs between.
    let mut marks = priced();
    for column in 0..2 {
        tabs(&mut marks);
        craft(&mut marks, column);
    }
    store(&mut marks, 2, 3);
    assert_eq!(entries(&marks), [(2, 3)]);

    // The orbs come from the inventory, and nobody has seen the stash open.
    for first in [0, 2] {
        let mut marks = priced();
        marks.on_keys(ESCAPE);
        (0..2).for_each(|column| craft(&mut marks, column));
        for column in [first, 0, 1, 2] {
            store(&mut marks, column, [11, 12, 3][column as usize]);
        }
        assert_eq!(entries(&marks), [(0, 11), (1, 12), (2, 3)], "{first}");
    }

    // These clicks were steps in the world.
    let mut marks = priced();
    marks.on_keys(ESCAPE);
    craft(&mut marks, 1);
    store(&mut marks, 1, 2);
    assert_eq!(entries(&marks), [(0, 1), (1, 2), (2, 3)]);
    for end in [ESCAPE, INVENTORY, WALK] {
        marks.on_keys(ESCAPE);
        craft(&mut marks, 1);
        marks.on_keys(end);
        assert!(marks.doubtful.is_empty());
    }
    craft(&mut marks, 1);
    marks.on_click(Target::World, false, now);
    assert!(marks.doubtful.is_empty());

    // This was the click that opened the stash.
    let mut marks = priced();
    marks.on_keys(ESCAPE);
    craft(&mut marks, 0);
    store(&mut marks, 0, 1);
    tabs(&mut marks);
    store(&mut marks, 0, 21);
    tabs(&mut marks);
    store(&mut marks, 1, 2);
    assert_eq!(entries(&marks), [(0, 1), (1, 2), (2, 3)]);

    // One was taken for a map, and another lies there now.
    let mut marks = priced();
    marks.on_keys(ESCAPE);
    marks.on_click(Target::Cell(Container::Stash, (0, 0)), true, now);
    marks.on_keys(ESCAPE);
    store(&mut marks, 1, 2);
    assert_eq!(entries(&marks), [(1, 2), (2, 3)]);
    store(&mut marks, 0, 11);
    assert_eq!(entries(&marks), [(0, 11), (1, 2), (2, 3)]);
}

/// Plays long sessions with three tabs of the stash, in which everything can be noticed.
#[test]
fn a_price_never_stands_over_another_waystone() {
    const CELLS: usize = 6;
    let now = Instant::now();
    let mut seed = 1u64;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % below
    };
    let (mut drawn, mut known) = (0, 0);
    for session in 0..2000 {
        let mut marks = Marks::default();
        let mut last_id = 0;
        let mut new_id = || {
            last_id += 1;
            last_id
        };
        let mut tabs = [[None; CELLS]; 3];
        tabs.iter_mut().flat_map(|tab| tab.iter_mut().skip(1)).for_each(|cell| *cell = Some(new_id()));
        let (mut open, mut tab, mut bag, mut priced) = (false, 0, Vec::new(), Vec::new());
        let mut story = Vec::new();
        for _ in 0..60 {
            let column = random(CELLS);
            let cell = Target::Cell(Container::Stash, (column as i32, 0));
            let action = random(if open { 12 } else { 3 });
            story.push((open, tab, column, action));
            match (open, action) {
                // A step, or the click that opens the stash.
                (false, 0) => marks.on_click(cell, false, now),
                (false, _) => open = true,
                (true, 0) => {
                    open = false;
                    match random(4) {
                        0 => marks.on_click(Target::World, false, now),
                        i => marks.on_keys([ESCAPE, INVENTORY, WALK][i - 1]),
                    }
                }
                (true, 1..=2) => {
                    tab = random(3);
                    match random(3) {
                        0 => marks.on_click(Target::Tabs, false, now),
                        1 => marks.on_keys(ARROW),
                        _ => marks.on_wheel(Target::Tabs, false),
                    }
                }
                (true, 3) => {
                    bag.extend(tabs[tab][column].take());
                    marks.on_click(cell, true, now);
                }
                (true, 4) => {
                    if let (Some(free), Some(id)) = (tabs[tab].iter().position(|c| c.is_none()), bag.pop()) {
                        tabs[tab][free] = Some(id);
                        marks.on_click(Target::Cell(Container::Inventory, (0, 0)), true, now);
                    }
                }
                (true, 5) if tabs[tab][column].is_some() => {
                    let id = new_id();
                    tabs[tab][column] = Some(id);
                    let unseen = marks.stash == Stash::Closed;
                    marks.on_click(cell, false, now);
                    // Until this waystone is priced again, nobody can know that it was no step.
                    if unseen {
                        store(&mut marks, column as i32, id);
                        priced.push(id);
                    }
                }
                _ => {
                    if let Some(id) = tabs[tab][column] {
                        store(&mut marks, column as i32, id);
                        priced.push(id);
                        known += tabs[tab].iter().flatten().filter(|id| priced.contains(id)).count();
                        drawn += entries(&marks).len();
                    }
                }
            }
            assert!(open || !marks.is_stash_shown(), "{session}: {story:?}");
            for (column, id) in entries(&marks) {
                assert_eq!(tabs[tab][column as usize], Some(id), "{session}: {story:?}");
            }
        }
    }
    // Some prices are given up on purpose, but not many.
    assert!(drawn * 3 > known * 2, "{drawn} of {known}");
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
fn a_waystone_removed_from_the_list_can_be_priced_again() {
    let mut state = state(&["A", "B"]);
    let mut marks = Marks::default();
    store(&mut marks, 0, 1);
    store(&mut marks, 1, 2);
    state.remove(1);
    assert_eq!(stored(&mut marks, &state), [1]);
    assert!(state.add("Item Class: Waystones\nRarity: Rare\nA\nWaystone (Tier 15)\n--------\nPack Size: +20%\n"));
    store(&mut marks, 0, state.selected.unwrap());
    assert_eq!(stored(&mut marks, &state), [0, 1], "it is the same tab");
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

#[test]
fn prices_move_when_the_kind_of_the_tab_is_corrected() {
    let (state, now) = (state(&["A", "B", "C"]), Instant::now());
    let normal = layout(FULL_HD, StashTab::Normal, false);
    let point = |cell| {
        let (whole, cell) = (normal.1.whole(), normal.1.place(cell));
        (whole.left + cell.left + cell.width / 2, whole.top + cell.top + cell.height / 2)
    };
    // They were put with the wrong setting. The last place has no cell in it at all.
    let wrong = layout(FULL_HD, StashTab::Waystones, false).0;
    let mut marks = Marks::default();
    for (id, cell) in [(1, (2, 6)), (2, (7, 9))] {
        let (x, y) = point(cell);
        let Target::Cell(container, cell) = wrong.target(x, y) else { panic!("{cell:?}") };
        marks.put(container, cell, (x, y), waystone(id));
    }
    put(&mut marks, (5, 0), 3);
    let tabs = |kind| Tabs { waystones: Tab::new(kind, false), tablets: Tab::new(StashTab::Quad, false), shop: false };
    let find = |tab| Some(Layout::of(FULL_HD, tab));
    marks.change_tabs(tabs(StashTab::Waystones), tabs(StashTab::Normal), find);
    let cells: Vec<_> = marks.board.marks.iter().map(|m| m.cell).collect();
    assert_eq!(cells, [(2, 6), (7, 9), (5, 0)]);
    marks.change_tabs(tabs(StashTab::Normal), tabs(StashTab::Off), find);
    assert_eq!(shown(&mut marks, &state, now), [(5, false)]);
    assert_eq!(marks.board.marks.len(), 1);
}

#[test]
fn the_last_of_two_prices_stays_when_their_cells_become_one() {
    let tabs = |kind| Tabs { waystones: Tab::new(kind, false), tablets: Tab::new(StashTab::Off, false), shop: false };
    let quad = layout(FULL_HD, StashTab::Quad, false).0;
    let mut marks = Marks::default();
    // The second waystone has replaced the first one, but the cursor was over another part of it.
    for (id, (x, y)) in [(1, (25, 140)), (2, (60, 140)), (3, (90, 140))] {
        let Target::Cell(container, cell) = quad.target(x, y) else { panic!("{id}") };
        marks.put(container, cell, (x, y), waystone(id));
    }
    assert_eq!(marks.board.marks.len(), 3);
    marks.change_tabs(tabs(StashTab::Quad), tabs(StashTab::Normal), |tab| Some(Layout::of(FULL_HD, tab)));
    assert_eq!(entries(&marks), [(0, 2), (1, 3)]);
}

#[test]
fn waystones_and_tablets_may_lie_in_different_tabs() {
    let now = Instant::now();
    let tabs = Tabs { waystones: Tab::new(StashTab::Waystones, false), tablets: Tab::new(StashTab::Normal, true), shop: true };
    assert_eq!(tabs, Tabs::of(&Settings { tablet_folder: true, ..Settings::default() }));
    let mut marks = Marks::default();
    let store = |marks: &mut Marks, item: Known, column: i32| {
        marks.open_tab(tabs.holding(item.class));
        marks.put(Container::Stash, (column, 0), (0, 0), item);
    };
    store(&mut marks, waystone(1), 0);
    store(&mut marks, waystone(2), 1);
    // Nobody has noticed how the tab was changed, but this one cannot hold a tablet.
    store(&mut marks, tablet(3), 1);
    store(&mut marks, tablet(4), 2);
    assert_eq!((marks.tab(), entries(&marks)), (tabs.tablets, vec![(1, 3), (2, 4)]));
    // The cells of one tab have nothing to do with those of the other.
    marks.on_click(Target::Cell(Container::Stash, (1, 0)), false, now);
    assert_eq!(entries(&marks), [(2, 4)]);
    store(&mut marks, waystone(1), 0);
    assert_eq!((marks.tab(), entries(&marks)), (tabs.waystones, vec![(0, 1), (1, 2)]));

    // While it is not known which tab is open, a click may be in either of them.
    marks.on_click(Target::Tabs, false, now);
    marks.on_unknown_click(tabs.tablets, (2, 0), false);
    marks.on_click(Target::Cell(Container::Stash, (0, 0)), false, now);
    store(&mut marks, tablet(5), 5);
    assert_eq!(entries(&marks), [(5, 5)]);
    store(&mut marks, waystone(2), 1);
    assert_eq!(entries(&marks), [(1, 2)]);

    // Both kinds are found to lie in one tab, and then again in two.
    let one = Tabs { tablets: tabs.waystones, ..tabs };
    let find = |tab| Some(Layout::of(FULL_HD, tab));
    marks.board.marks.iter_mut().for_each(|m| m.point = (100, 400));
    marks.change_tabs(tabs, one, find);
    assert_eq!((marks.board.marks.len(), marks.board.pages.clone()), (2, vec![tabs.waystones; 2]));
    marks.change_tabs(one, tabs, find);
    let kept = |marks: &Marks| marks.board.marks.iter().map(|m| (m.item.id, marks.board.tab_of(m.place.page()))).collect::<Vec<_>>();
    assert_eq!(kept(&marks), [(5, tabs.tablets), (2, tabs.waystones)]);
}

/// The middle of a cell in this tab.
fn middle(tab: Tab, cell: Cell) -> (i32, i32) {
    let layout = Layout::of(FULL_HD, tab);
    let grid = layout.grid(Container::Stash).unwrap();
    let (whole, place) = (grid.whole(), grid.place(cell));
    (whole.left + place.left + place.width / 2, whole.top + place.top + place.height / 2)
}

fn listed(id: u64) -> Item {
    Item::Known(Known { is_listed: true, ..waystone(id) })
}

#[test]
fn listed_items_get_their_prices_in_the_shop() {
    let (state, now) = (state(&["A", "B", "C", "D", "E"]), Instant::now());
    let tabs = Tabs::of(&Settings::default());
    let mut marks = Marks::default();
    // The first and the last cells, and those that lie in a cell of the waystone tab too.
    let cells = [(0, 0), (1, 3), (1, 4), (1, 7), (11, 11)];
    for (id, cell) in (1..).zip(cells) {
        assert_eq!(marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, cell), listed(id)), Placed::Over);
        let layout = Layout::of(FULL_HD, marks.tab());
        let grid = layout.grid(Container::Stash).unwrap();
        let stamps = marks.stamps(&state, Container::Stash, grid);
        assert_eq!(
            stamps.iter().map(|s| s.area).collect::<Vec<_>>(),
            cells[..id as usize].iter().map(|c| grid.place(*c)).collect::<Vec<_>>()
        );
    }
    assert_eq!((marks.tab(), marks.board.pages.len()), (Tab::SHOP, 1));

    // An item that has no price yet lies beside them. After the shop is closed, it is in the stash.
    let own = middle(tabs.waystones, (3, 3));
    marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 5)), Item::Known(waystone(1)));
    assert_eq!((marks.tab(), marks.board.pages.len()), (Tab::SHOP, 1));
    for close in [ESCAPE, INVENTORY, WALK] {
        marks.on_keys(close);
        assert!(!marks.is_stash_shown());
        marks.put_at(FULL_HD, &tabs, own, Item::Known(waystone(1)));
        assert_eq!((marks.tab(), entries(&marks)), (tabs.waystones, vec![(3, 1)]));
        // Both are recognised by one of their items.
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 4)), listed(3));
        assert_eq!((marks.tab(), entries(&marks).len()), (Tab::SHOP, 6));
    }
    // Another tab of the shop looks like a change of the tab in the stash.
    marks.on_click(Layout::of(FULL_HD, Tab::SHOP).target(300, 130), false, now);
    assert!(!marks.is_stash_shown() && marks.stash != Stash::Closed);
    marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 4)), listed(5));
    assert_eq!(entries(&marks), [(1, 5)]);

    // An item in the inventory stays there, and one in a place that is no cell of the shop is
    // in the stash.
    let inventory = *Layout::of(FULL_HD, Tab::SHOP).grid(Container::Inventory).unwrap();
    let (whole, cell) = (inventory.whole(), inventory.place((2, 1)));
    assert_eq!(marks.put_at(FULL_HD, &tabs, (whole.left + cell.left + 9, whole.top + cell.top + 9), listed(2)), Placed::Over);
    assert_eq!(marks.board.marks.last().map(|m| (m.place, m.cell)), Some((Place::Inventory, (2, 1))));
    let normal = Tabs { waystones: Tab::new(StashTab::Normal, false), ..tabs };
    assert_eq!(marks.put_at(FULL_HD, &normal, (40, 130), listed(2)), Placed::Over);
    assert_eq!((marks.tab(), entries(&marks)), (normal.waystones, vec![(0, 2)]));
    // Without a price nothing tells that this is not a tab with wrong settings.
    marks.on_keys(ESCAPE);
    assert_eq!(marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 1)), Item::Known(waystone(4))), Placed::WrongTab);
    assert_eq!(marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 1)), Item::Unread), Placed::Nowhere);
    // In the world, and in the window of somebody else.
    for point in [(960, 300), (1500, 300)] {
        assert_eq!(marks.put_at(FULL_HD, &tabs, point, listed(4)), Placed::Nowhere, "{point:?}");
    }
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

/// The items whose prices are shown over the stash now, by their cells, and the tab they are in.
fn seen(marks: &Marks) -> (Tab, Vec<(u64, Cell)>) {
    let Stash::Page(page) = marks.stash else { return (marks.tab(), Vec::new()) };
    let mut seen: Vec<_> = marks.board.marks_of(page).map(|m| (m.item.id, m.cell)).collect();
    seen.sort_unstable();
    (marks.board.tab_of(page), seen)
}

#[test]
fn prices_in_the_stash_stay_in_its_cells_after_the_shop() {
    let tabs = Tabs::of(&Settings::default());
    let stash = tabs.waystones;
    let unlisted = |id| Item::Known(waystone(id));
    let in_shop = [(1, (0, 0)), (2, (1, 3)), (3, (1, 4))];
    let shop = || {
        let mut marks = Marks::default();
        for (id, cell) in in_shop {
            marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, cell), listed(id));
        }
        assert_eq!(seen(&marks), (Tab::SHOP, in_shop.to_vec()));
        marks
    };
    // What was taken back from the shop still has its price.
    let mut marks = shop();
    marks.on_keys(ESCAPE);
    for (id, item, cell) in [(4, listed(4), (0, 0)), (5, listed(5), (1, 0)), (6, unlisted(6), (6, 5)), (7, listed(7), (2, 2))] {
        marks.put_at(FULL_HD, &tabs, middle(stash, cell), item);
        let (tab, seen) = seen(&marks);
        assert_eq!((tab, seen.last()), (stash, Some(&(id, cell))));
    }
    assert_eq!(seen(&marks).1.len(), 4);

    // Here the cells of both are in the same place, so only the next item tells where the first one is.
    let mut marks = shop();
    marks.on_keys(ESCAPE);
    marks.put_at(FULL_HD, &tabs, middle(stash, (6, 5)), listed(4));
    marks.put_at(FULL_HD, &tabs, middle(stash, (7, 5)), unlisted(5));
    assert_eq!(seen(&marks), (stash, vec![(4, (6, 5)), (5, (7, 5))]));

    // Nobody has noticed how the shop was closed.
    let mut marks = shop();
    marks.put_at(FULL_HD, &tabs, middle(stash, (3, 1)), unlisted(4));
    marks.put_at(FULL_HD, &tabs, middle(stash, (4, 1)), unlisted(5));
    assert_eq!(seen(&marks), (stash, vec![(4, (3, 1)), (5, (4, 1))]));
    // The prices in the shop are still there.
    marks.on_keys(ESCAPE);
    marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 3)), listed(2));
    assert_eq!(seen(&marks), (Tab::SHOP, in_shop.to_vec()));
    // An item without a price beside them does not lead to the stash.
    marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (2, 5)), unlisted(6));
    assert_eq!(seen(&marks), (Tab::SHOP, [&in_shop[..], &[(6, (2, 5))]].concat()));
}

#[test]
fn the_shop_asks_for_prices() {
    let (state, now) = (state(&["A", "B"]), Instant::now());
    let tabs = Tabs::of(&Settings::default());
    let mut marks = Marks::default();
    put(&mut marks, (3, 0), 1);
    marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (0, 0)), listed(2));
    // An item is sent to the shop or put there, or one that is there gets another price. Enter
    // ends all of them, so the next key means what it always does.
    type Ask = fn(&mut Marks, Instant);
    let asks: [Ask; 3] = [
        |m, now| click(m, (7, 0), true, now),
        |m, now| m.on_click(Target::Cell(Container::Stash, (5, 5)), false, now),
        |m, now| m.on_shop_click(Target::Cell(Container::Stash, (0, 0)), now),
    ];
    for ask in asks {
        ask(&mut marks, now);
        marks.on_keys(ENTER);
        assert_eq!((shown(&mut marks, &state, now).len(), entries(&marks)), (1, vec![(0, 2)]));
        marks.on_keys(WALK);
        assert_eq!((shown(&mut marks, &state, now).len(), entries(&marks)), (0, vec![]));
        marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (0, 0)), listed(2));
    }
    // Otherwise it opens the chat, and the letters of the message mean nothing.
    for key in [ENTER, WALK, INVENTORY, ENTER] {
        marks.on_keys(key);
        assert_eq!((shown(&mut marks, &state, now).len(), entries(&marks)), (1, vec![(0, 2)]));
    }
    assert!(!marks.typing);
    // There is nothing beside it but the world.
    marks.on_click(Layout::of(FULL_HD, marks.tab()).target(700, 300), false, now);
    assert_eq!(marks.stash, Stash::Closed);
    marks.on_shop_click(Target::Cell(Container::Stash, (0, 0)), now);
    assert!(marks.dialog.is_none(), "a step in the world");
}

#[test]
fn prices_in_the_shop_do_not_depend_on_the_tabs_of_the_stash() {
    let tabs = Tabs::of(&Settings::default());
    let find = |tab| Some(Layout::of(FULL_HD, tab));
    let all = |marks: &Marks| marks.board.marks.iter().map(|m| (m.item.id, marks.board.tab_of(m.place.page()), m.cell)).collect::<Vec<_>>();
    let mut marks = Marks::default();
    marks.put_at(FULL_HD, &tabs, middle(tabs.waystones, (5, 1)), Item::Known(waystone(1)));
    marks.on_keys(ESCAPE);
    marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 4)), listed(2));
    marks.put_at(FULL_HD, &tabs, middle(Tab::SHOP, (1, 1)), Item::Known(waystone(3)));
    let in_shop = [(2, Tab::SHOP, (1, 4)), (3, Tab::SHOP, (1, 1))];

    // The tab in the stash is corrected while the shop is open.
    let quad = Tabs { waystones: Tab::new(StashTab::Quad, false), ..tabs };
    marks.change_tabs(tabs, quad, find);
    assert_eq!(all(&marks)[1..], in_shop);
    assert_eq!((all(&marks)[0].1, marks.tab(), marks.stash), (quad.waystones, Tab::SHOP, Stash::Page(2)));
    let off = Tabs { waystones: Tab::new(StashTab::Off, false), tablets: Tab::new(StashTab::Off, false), shop: true };
    marks.change_tabs(quad, off, find);
    assert_eq!((all(&marks), marks.tab(), marks.stash), (in_shop.to_vec(), Tab::SHOP, Stash::Page(1)));

    // It turns out that the player sells from the stash, and then that this was wrong.
    let stash = Tabs { shop: false, waystones: Tab::new(StashTab::Normal, false), ..off };
    marks.change_tabs(off, stash, find);
    assert_eq!(all(&marks), [(2, stash.waystones, (1, 5)), (3, stash.waystones, (1, 2))]);
    assert_eq!((marks.tab(), marks.stash), (stash.waystones, Stash::Page(1)));
    marks.put_at(FULL_HD, &stash, middle(stash.waystones, (4, 4)), listed(4));
    assert_eq!(marks.tab(), stash.waystones);
    // The first row of that tab is above the cells of the shop, but the player wants no prices in it.
    assert_eq!(Marks::default().put_at(FULL_HD, &off, middle(stash.waystones, (3, 0)), listed(5)), Placed::Nowhere);
    marks.change_tabs(stash, off, find);
    assert_eq!(all(&marks).iter().map(|m| m.1).collect::<Vec<_>>(), [Tab::SHOP; 2]);
}

#[test]
fn every_price_follows_the_tab_of_its_own_kind() {
    let tab = Tab::new;
    let normal = tab(StashTab::Normal, false);
    let both = Tabs { waystones: normal, tablets: normal, shop: true };
    let layout = |tab| Layout::of(FULL_HD, tab);
    let find = |tab| Some(layout(tab));
    let priced = |items: &[(Known, Cell)]| {
        let mut marks = Marks::default();
        marks.open_tab(normal);
        for (item, cell) in items {
            let layout = layout(normal);
            let grid = layout.grid(Container::Stash).unwrap();
            let (whole, place) = (grid.whole(), grid.place(*cell));
            marks.put(Container::Stash, *cell, (whole.left + place.left + 20, whole.top + place.top + 20), *item);
        }
        marks
    };
    let ids = |marks: &Marks| marks.board.marks.iter().map(|m| (m.item.id, m.cell)).collect::<Vec<_>>();

    // Only the tab of the waystones is corrected, and there are no tablets at all.
    let mut marks = priced(&[(waystone(1), (0, 1)), (waystone(2), (3, 4))]);
    marks.change_tabs(both, Tabs { waystones: tab(StashTab::Normal, true), ..both }, find);
    assert_eq!(ids(&marks), [(1, (0, 0)), (2, (3, 3))]);
    assert_eq!((marks.board.pages.clone(), marks.stash), (vec![tab(StashTab::Normal, true)], Stash::Page(1)));
    // The same with tablets only: it is their tab that is open.
    let mut marks = priced(&[(tablet(1), (0, 1))]);
    marks.change_tabs(both, Tabs { waystones: tab(StashTab::Quad, false), ..both }, find);
    assert_eq!((ids(&marks), marks.tab(), marks.stash), (vec![(1, (0, 1))], normal, Stash::Page(1)));

    // The tablets of the same page go to a page of their own, and the waystones stay as they
    // are, even if the game has another size now.
    let mut marks = priced(&[(waystone(1), (0, 1)), (tablet(2), (1, 1)), (waystone(3), (2, 1))]);
    let quad = Tabs { tablets: tab(StashTab::Quad, false), ..both };
    marks.change_tabs(both, quad, |tab| Some(Layout::of(Area { width: 2560, height: 1440, ..FULL_HD }, tab)));
    assert_eq!(
        (marks.board.pages.clone(), marks.board.marks[0].cell, marks.board.marks[2].cell),
        (vec![normal, quad.tablets], (0, 1), (2, 1))
    );
    assert!(marks.board.marks[0].place == marks.board.marks[2].place && marks.board.marks[0].place != marks.board.marks[1].place);
    assert_eq!(marks.stash, Stash::Unknown, "either of them may be open");

    // One of the tabs is not followed any more, but the stash is still open.
    let mut marks = priced(&[(waystone(1), (0, 1))]);
    marks.change_tabs(both, Tabs { tablets: tab(StashTab::Off, false), ..both }, find);
    assert_eq!((marks.stash, marks.tab(), marks.board.marks.len()), (Stash::Page(1), normal, 1));
    marks.change_tabs(Tabs { tablets: tab(StashTab::Off, false), ..both }, both, find);
    marks.change_tabs(both, Tabs { waystones: tab(StashTab::Off, false), ..both }, find);
    assert_eq!((marks.stash, marks.tab(), marks.board.marks.len()), (Stash::Unknown, normal, 0));
    let off = Tabs { waystones: tab(StashTab::Off, false), tablets: tab(StashTab::Off, false), ..both };
    marks.change_tabs(both, off, find);
    assert_eq!(marks.stash, Stash::Closed);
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
