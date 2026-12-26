//! The prices in the tab of the currency, whose cells are not known.

use super::*;
use crate::Tabs;

fn omen(id: u64) -> Item {
    Item::Known(Known { id, class: Class::Good, is_distinct: false, is_listed: false, good: None })
}

/// The settings of a player whose waystones lie in such a tab.
fn tabs(waystones: StashTab) -> Tabs {
    Tabs { waystones: Tab::new(waystones, false), tablets: Tab::new(StashTab::Quad, false), shop: false }
}

/// Three stacks in different parts of the tab, a cell or more from each other.
const POINTS: [(i32, i32); 3] = [(120, 300), (175, 300), (400, 620)];

fn copy(marks: &mut Marks, point: (i32, i32), item: Item) -> (bool, Placed) {
    marks.answer_at(FULL_HD, &tabs(StashTab::Waystones), point, item)
}

fn priced() -> Marks {
    let mut marks = Marks::default();
    for (id, point) in (1..).zip(POINTS) {
        assert_eq!(copy(&mut marks, point, omen(id)), (false, Placed::Over));
    }
    marks
}

fn hanging(marks: &Marks) -> Vec<u64> {
    marks.loose.iter().map(|loose| loose.id).collect()
}

fn click_at(marks: &mut Marks, point: (i32, i32), ctrl: bool) {
    marks.on_loose_click(FULL_HD, point, !ctrl);
    marks.on_click(Layout::of(FULL_HD, marks.tab()).target(point.0, point.1), ctrl, Instant::now());
}

#[test]
fn going_over_a_stack_leaves_one_price_in_the_middle() {
    let mut marks = Marks::default();
    let mut sweep = |x, id| assert_eq!(marks.sweep_at(FULL_HD, &tabs(StashTab::Waystones), (x, 300), omen(id)), Placed::Over);
    // It comes in at the left edge, and is copied again before it goes out at the right one.
    sweep(100, 1);
    sweep(142, 1);
    sweep(170, 2);
    let hanging: Vec<_> = marks.loose.iter().map(|loose| (loose.id, loose.stack.point)).collect();
    assert_eq!(hanging, [(1, (121, 300)), (2, (170, 300))]);
}

#[test]
fn a_price_hangs_where_its_stack_was_copied() {
    let mut state = State::default();
    for name in ["Omen of Chance", "Omen of Gambling", "Omen of Resurgence"] {
        assert!(state.add(&format!("Item Class: Omen\nRarity: Currency\n{name}\n--------\nStack Size: 2/10\n")));
    }
    let mut marks = priced();
    assert!(marks.needs_keys() && marks.is_stash_shown(), "the wheel may open another tab");
    marks.tidy(&state, Instant::now());
    let (area, stamps) = marks.loose_stamps(&state, FULL_HD);
    assert_eq!(stamps.len(), 3);
    for ((x, y), stamp) in POINTS.into_iter().zip(&stamps) {
        let (left, top) = (area.left + stamp.area.left, area.top + stamp.area.top);
        assert!((left + stamp.area.width / 2 - x).abs() <= 1, "in the middle of the cell: {left}");
        assert!(top > y && top + stamp.area.height < y + 27, "in the lower part of the cell: {top}");
        assert_eq!(stamp.label.amount, "…");
    }
    // The window is no larger than they are together.
    assert_eq!((stamps[0].area.left, stamps[0].area.top), (0, 0));
    let last = stamps[2].area;
    assert_eq!((area.width, area.height), (last.left + last.width, last.top + last.height));
    // At the edge of the tab a price is still whole.
    copy(&mut marks, (3, 879), omen(3));
    let (area, stamps) = marks.loose_stamps(&state, FULL_HD);
    let (tab, last) = (Layout::of(FULL_HD, Tab::GOODS).tab_area().0, stamps.last().unwrap().area);
    assert_eq!((area.left + last.left, area.top + last.top + last.height), (tab.left, tab.top + tab.height));
    marks.set_hidden(true);
    assert!(marks.loose_stamps(&state, FULL_HD).1.is_empty());
    marks.set_hidden(false);
    state.clear();
    assert!(marks.loose_stamps(&state, FULL_HD).1.is_empty(), "the items were removed from the list");
    marks.tidy(&state, Instant::now());
    assert_eq!(hanging(&marks).len(), 4, "but they may come back");
}

#[test]
fn the_stack_under_the_cursor_is_the_nearest_one() {
    let mut marks = priced();
    let at = |marks: &Marks, x, y| marks.stack_at(FULL_HD, (x, y)).map(|(point, id)| (point.0, id));
    assert_eq!((at(&marks, 120, 300), at(&marks, 138, 318), at(&marks, 102, 285)), (Some((120, 1)), Some((120, 1)), Some((120, 1))));
    assert_eq!((at(&marks, 146, 300), at(&marks, 149, 300)), (Some((120, 1)), Some((175, 2))), "between two of them");
    assert_eq!((at(&marks, 90, 300), at(&marks, 400, 580)), (None, None), "the stack beside it has no price");
    marks.set_hidden(true);
    assert_eq!(at(&marks, 120, 300), None);
    marks.set_hidden(false);
    marks.on_keys(ESCAPE);
    assert_eq!(at(&marks, 120, 300), None, "the stash is closed");
}

/// The state with these stacks, and each of them as it is copied.
fn stacks(names: &[&str]) -> (State, Vec<Item>) {
    let mut state = State::default();
    let add = |name: &&str| {
        assert!(state.add(&format!("Item Class: Stackable Currency\nRarity: Currency\n{name}\n--------\nStack Size: 2/20\n")));
        Item::Known(Known::of(&state.entries[0]))
    };
    let items = names.iter().map(add).collect();
    (state, items)
}

#[test]
fn a_stack_in_a_known_cell_has_a_frame_like_in_the_inventory() {
    let (state, items) = stacks(&["Omen of Chance", "Divine Orb", "Omen of Gambling"]);
    let mut marks = Marks::default();
    let grid = |tab| *Layout::of(FULL_HD, tab).grid(Container::Stash).unwrap();
    let normal = Tab::new(StashTab::Normal, false);
    let cells = [(1, 1), (2, 1), (1, 2)];
    for (cell, item) in cells.into_iter().zip(&items) {
        assert_eq!(copy(&mut marks, middle(normal, cell), *item), (false, Placed::Over));
    }
    let (area, stamps) = marks.stack_stamps(&state);
    let (whole, grid) = (grid(normal).whole(), grid(normal));
    for (cell, stamp) in cells.into_iter().zip(&stamps) {
        let wanted = grid.place(cell);
        assert_eq!((area.left + stamp.area.left, area.top + stamp.area.top), (whole.left + wanted.left, whole.top + wanted.top));
        assert_eq!((stamp.area.width, stamp.area.height), (wanted.width, wanted.height));
    }
    assert_eq!((stamps.len(), marks.loose_stamps(&state, FULL_HD).1.len()), (3, 0), "none of them hangs");
    // The card comes anywhere in the cell, and not beside it.
    let (x, y) = middle(normal, (1, 1));
    let corner = |away: i32| marks.stack_at(FULL_HD, (x + away, y + away)).map(|(_, id)| id);
    let Item::Known(first) = items[0] else { panic!() };
    assert_eq!((corner(-24), corner(24), corner(-32)), (Some(first.id), Some(first.id), None));
    marks.set_hidden(true);
    assert!(marks.stack_stamps(&state).1.is_empty());
}

#[test]
fn equal_stacks_side_by_side_keep_a_price_each() {
    let (state, items) = stacks(&["Omen of Chance"]);
    let mut marks = Marks::default();
    let normal = Tab::new(StashTab::Normal, false);
    // The cursor leaves one at its right edge and comes into the other at its left one.
    let ((left, y), (right, _)) = (middle(normal, (4, 4)), middle(normal, (5, 4)));
    for x in [left - 20, left + 20, right - 20, right + 20] {
        assert_eq!(marks.sweep_at(FULL_HD, &tabs(StashTab::Waystones), (x, y), items[0]), Placed::Over);
    }
    assert_eq!(marks.stack_stamps(&state).1.len(), 2);
    // Taking one of them leaves the other.
    marks.on_loose_click(FULL_HD, (left + 24, y), false);
    assert_eq!(marks.stack_stamps(&state).1.len(), 1);
}

#[test]
fn currency_beside_waystones_lies_in_the_cells_of_their_tab() {
    let (state, items) = stacks(&["Divine Orb"]);
    for kind in [StashTab::Normal, StashTab::Quad] {
        let tabs = tabs(kind);
        let mut marks = Marks::default();
        marks.answer_at(FULL_HD, &tabs, middle(tabs.waystones, (1, 4)), Item::Known(waystone(9)));
        marks.answer_at(FULL_HD, &tabs, middle(tabs.waystones, (7, 4)), items[0]);
        let (_, stamps) = marks.stack_stamps(&state);
        let side = Layout::of(FULL_HD, tabs.waystones).grid(Container::Stash).unwrap().place((7, 4)).width;
        assert_eq!(stamps.iter().map(|stamp| stamp.area.width).collect::<Vec<_>>(), [side], "{kind:?}");
    }
}

#[test]
fn the_same_stack_never_has_two_prices() {
    let mut marks = priced();
    let near = (POINTS[0].0 + 12, POINTS[0].1 - 9);
    assert_eq!(copy(&mut marks, near, omen(1)), (true, Placed::Over), "its price was there already");
    assert_eq!(hanging(&marks), [2, 3, 1]);
    // It has become smaller since then.
    assert_eq!(copy(&mut marks, POINTS[0], omen(4)), (false, Placed::Over));
    assert_eq!(hanging(&marks), [2, 3, 4]);
}

#[test]
fn a_stack_that_is_taken_loses_its_price() {
    for is_right in [false, true] {
        let mut marks = priced();
        marks.on_loose_click(FULL_HD, (POINTS[1].0 + 5, POINTS[1].1 + 5), !is_right);
        assert_eq!(hanging(&marks), [1, 3]);
    }
    let mut marks = priced();
    click_at(&mut marks, POINTS[2], true);
    assert_eq!(hanging(&marks), [1, 2]);
    // What is sent away elsewhere changes nothing here, but a plain click may press a button of the tab.
    click_at(&mut marks, (300, 500), true);
    assert_eq!(hanging(&marks), [1, 2]);
    click_at(&mut marks, (300, 500), false);
    assert!(hanging(&marks).is_empty());
}

#[test]
fn whatever_may_show_something_else_takes_the_prices_away() {
    let now = Instant::now();
    type Way = (&'static str, fn(&mut Marks));
    let ways: [Way; 9] = [
        ("Escape", |marks| marks.on_keys(ESCAPE)),
        ("the inventory key", |marks| marks.on_keys(INVENTORY)),
        ("walking", |marks| marks.on_keys(WALK)),
        ("an arrow", |marks| marks.on_keys(ARROW)),
        ("the wheel with Ctrl", |marks| marks.on_wheel(Target::Nothing, true)),
        ("the name of a tab", |marks| click_at(marks, (300, 110), false)),
        ("its name with Ctrl", |marks| click_at(marks, (300, 110), true)),
        ("the list of the tabs", |marks| click_at(marks, (700, 400), false)),
        ("the world", |marks| click_at(marks, (1000, 500), false)),
    ];
    for (name, way) in ways {
        let mut marks = priced();
        way(&mut marks);
        assert!(hanging(&marks).is_empty(), "{name}");
        marks.tidy(&State::default(), now);
    }
    // Neither a search nor the wheel over the stacks opens another tab.
    let mut marks = priced();
    marks.on_keys(SEARCH);
    marks.on_keys(ARROW);
    marks.on_click(Target::Search, false, now);
    marks.on_wheel(Target::Nothing, false);
    assert_eq!(hanging(&marks), [1, 2, 3]);
}

#[test]
fn a_game_in_another_place_has_none_of_the_old_prices() {
    for game in [Area { left: 200, top: 100, ..FULL_HD }, Area { width: 2560, height: 1440, ..FULL_HD }] {
        let mut marks = priced();
        marks.follow_game(FULL_HD);
        assert_eq!(hanging(&marks), [1, 2, 3]);
        marks.follow_game(game);
        assert!(hanging(&marks).is_empty(), "{game:?}");
        // The next stack is copied before anybody has looked where the game is.
        let mut marks = priced();
        marks.answer_at(game, &tabs(StashTab::Waystones), POINTS[2], omen(4));
        marks.follow_game(game);
        assert_eq!(hanging(&marks), [4], "{game:?}");
    }
}

#[test]
fn another_tab_is_noticed_by_what_lies_there() {
    let middle = middle(Tab::new(StashTab::Waystones, false), (3, 3));
    let mut marks = priced();
    assert_eq!(copy(&mut marks, middle, Item::Known(waystone(9))).1, Placed::Over);
    assert_eq!((hanging(&marks), entries(&marks)), (vec![], vec![(3, 9)]));
    // And the other way round: the tab of the waystones holds no currency.
    copy(&mut marks, POINTS[0], omen(1));
    assert_eq!((hanging(&marks), marks.stash), (vec![1], Stash::Goods));
    // The click on this omen says nothing about the waystones, and they get their prices back.
    click_at(&mut marks, middle, true);
    copy(&mut marks, middle, Item::Known(waystone(9)));
    assert_eq!((hanging(&marks), entries(&marks)), (vec![], vec![(3, 9)]));

    let mut marks = priced();
    copy(&mut marks, POINTS[0], Item::Other);
    assert!(hanging(&marks).is_empty(), "it is no currency");
}

#[test]
fn waystones_and_currency_may_lie_in_one_normal_tab() {
    let tabs = tabs(StashTab::Normal);
    let at = |column| middle(tabs.waystones, (column, 4));
    let mut marks = Marks::default();
    marks.answer_at(FULL_HD, &tabs, at(1), Item::Known(waystone(1)));
    assert_eq!(marks.answer_at(FULL_HD, &tabs, at(3), omen(2)), (false, Placed::Over));
    marks.answer_at(FULL_HD, &tabs, at(5), Item::Known(waystone(3)));
    assert_eq!((entries(&marks), hanging(&marks)), (vec![(1, 1), (5, 3)], vec![2]));
    // An omen cannot lie where a waystone does.
    marks.answer_at(FULL_HD, &tabs, at(1), omen(4));
    assert_eq!((entries(&marks), hanging(&marks)), (vec![], vec![4]));
}

#[test]
fn what_is_sent_to_the_stash_may_join_a_stack() {
    let now = Instant::now();
    let mut marks = priced();
    put(&mut marks, (3, 0), 7);
    click(&mut marks, (3, 0), true, now);
    assert_eq!(hanging(&marks), [1, 2, 3], "a waystone joins nothing");
    click(&mut marks, (4, 0), false, now);
    assert_eq!(hanging(&marks), [1, 2, 3]);
    click(&mut marks, (5, 0), true, now);
    assert!(hanging(&marks).is_empty(), "nobody knows what it was");
}

#[test]
fn a_stack_outside_the_stash_has_no_price_over_it() {
    let mut marks = Marks::default();
    for point in [(1000, 500), (700, 400), (300, 100), (300, 900)] {
        assert_eq!(copy(&mut marks, point, omen(1)), (false, Placed::Nowhere), "{point:?}");
    }
    assert!(!marks.needs_keys());
    let cell = Layout::of(FULL_HD, Tab::GOODS).grid(Container::Inventory).unwrap().whole();
    assert_eq!(copy(&mut marks, (cell.left + 5, cell.top + 5), omen(1)), (false, Placed::Over));
    assert_eq!((hanging(&marks).len(), marks.board.marks.len()), (0, 1), "in the inventory it has a cell");
}
