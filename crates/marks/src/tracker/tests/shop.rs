//! The prices in the shop, and how it is told from the stash, which opens in the same place.

use super::*;
use crate::Tabs;
use pricing::testing::{priced, rates};
use pricing::Confidence;
use settings::Settings;
use std::time::{SystemTime, UNIX_EPOCH};
use trade::{Offer, Spot};

/// Every item is copied near an edge of its cell, wherever the cursor has come from.
#[test]
fn going_over_the_items_does_not_move_them_to_another_window() {
    let tabs = Tabs { waystones: Tab::new(StashTab::Normal, false), tablets: Tab::new(StashTab::Normal, false), shop: true };
    for (tab, item) in [(Tab::SHOP, listed as fn(u64) -> Item), (tabs.waystones, |id| Item::Known(waystone(id)))] {
        let mut marks = Marks::default();
        marks.put_at(FULL_HD, &tabs, middle(tab, (0, 3)), item(1));
        for column in 1..12 {
            let (x, y) = middle(tab, (column, 3));
            let placed = marks.sweep_at(FULL_HD, &tabs, (x - 20, y + 20), item(column as u64 + 1));
            assert_eq!(placed, Placed::Over);
        }
        assert_eq!(seen(&marks), (tab, (0..12).map(|column| (column as u64 + 1, (column, 3))).collect()));
    }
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
fn an_item_mistaken_for_one_of_the_shop_finds_its_cell_after_the_game_has_moved() {
    let normal = Tab::new(StashTab::Normal, false);
    let tabs = Tabs { waystones: normal, tablets: normal, shop: true };
    for game in [FULL_HD, Area { left: 200, top: 100, width: 1600, height: 900 }] {
        let mut marks = Marks::default();
        // It has a price, and the cursor is nearer to the middle of a cell of the shop.
        let (x, y) = middle(normal, (3, 4));
        marks.put_at(FULL_HD, &tabs, (x, y - 10), listed(1));
        assert_eq!(marks.tab(), Tab::SHOP);
        // Nothing like the next one is in a shop.
        marks.put_at(game, &tabs, middle_in(game, normal, (7, 2)), Item::Known(waystone(2)));
        assert_eq!(seen(&marks), (normal, vec![(1, (3, 4)), (2, (7, 2))]), "{game:?}");
    }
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

/// A waystone that is for sale: its name, the asked price, the tab of the shop and the cell.
type Sold = (&'static str, f64, &'static str, Cell);

/// These are for sale since a check so many seconds ago, and each is worth 100 Exalted Orbs. `copied` are in the list.
fn selling(wares: &[Sold], copied: &[&str], ago: u64) -> State {
    let mut state = state(copied);
    state.rates = Some(rates());
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let offer = |(name, amount, tab, cell): &Sold| Offer {
        id: format!("{tab} {cell:?}"),
        text: text(name),
        amount: *amount,
        currency: "exalted".into(),
        listed_at: None,
        spot: Some(Spot { tab: tab.to_string(), cell: *cell }),
    };
    state.show_shop(wares.iter().map(offer).collect(), (now - ago) as i64);
    let settings = state.settings.clone();
    for ware in &mut state.shop.wares {
        let (mut result, conditions) = priced(&ware.entry.item, Some(100.0), &settings);
        result.estimate.confidence = Confidence::High;
        ware.entry.set_result(result, conditions, &settings);
    }
    state
}

/// Copies an item of the list in this cell of the shop, like the hotkey does.
fn copy(marks: &mut Marks, state: &State, cell: Cell, id: u64) {
    marks.put_at(FULL_HD, &Tabs::of(&Settings::default()), middle(Tab::SHOP, cell), listed(id));
    marks.read_shelf(state, id, Layout::of(FULL_HD, Tab::SHOP).grid(Container::Stash).unwrap());
}

/// The cells of the shop with a price over them.
fn priced_cells(marks: &Marks, state: &State) -> Vec<Cell> {
    let layout = Layout::of(FULL_HD, Tab::SHOP);
    let grid = layout.grid(Container::Stash).unwrap();
    let cells = (0..12).flat_map(|column| (0..12).map(move |row| (column, row)));
    let stamps = marks.stamps(state, Container::Stash, grid);
    cells.filter(|cell| stamps.iter().any(|stamp| stamp.area == grid.place(*cell))).collect()
}

const WARES: [Sold; 5] = [
    ("A", 100.0, "Maps", (0, 0)),
    ("Cheap", 20.0, "Maps", (3, 1)),
    ("Dear", 900.0, "Maps", (4, 7)),
    ("Fine", 110.0, "Maps", (5, 5)),
    ("Elsewhere", 20.0, "Tablets", (6, 6)),
];

#[test]
fn one_item_of_the_shop_shows_every_price_that_should_be_another() {
    let (state, now) = (selling(&WARES, &["A", "B"], 60), Instant::now());
    let mut marks = Marks::default();
    copy(&mut marks, &state, (0, 0), 1);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (3, 1), (4, 7)]);
    let layout = Layout::of(FULL_HD, Tab::SHOP);
    let stamps = marks.stamps(&state, Container::Stash, layout.grid(Container::Stash).unwrap());
    assert!(stamps[1..].iter().all(|stamp| stamp.label.tone == crate::Tone::Sure && !stamp.label.currency.is_empty()));

    // What has got its price needs no other one, and what was taken is not there.
    marks.on_shop_click(Target::Cell(Container::Stash, (3, 1)), now);
    marks.on_keys(ENTER);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (4, 7)]);
    marks.on_click(Target::Cell(Container::Stash, (4, 7)), true, now);
    assert_eq!(priced_cells(&marks, &state), [(0, 0)]);
    // Neither comes back with the tab, whatever was priced in the stash in the meantime.
    marks.on_keys(ESCAPE);
    assert_eq!(priced_cells(&marks, &state), []);
    let tabs = Tabs::of(&Settings::default());
    marks.put_at(FULL_HD, &tabs, middle(tabs.waystones, (3, 3)), Item::Known(waystone(2)));
    marks.read_shelf(&state, 2, Layout::of(FULL_HD, marks.tab()).grid(Container::Stash).unwrap());
    marks.on_keys(ESCAPE);
    copy(&mut marks, &state, (0, 0), 1);
    assert_eq!(priced_cells(&marks, &state), [(0, 0)]);
}

#[test]
fn a_tab_of_the_shop_is_known_only_by_an_item_in_its_cell() {
    let copied = |wares: &[Sold], cell: Cell, ago: u64| {
        let state = selling(wares, &["A"], ago);
        let mut marks = Marks::default();
        copy(&mut marks, &state, cell, 1);
        priced_cells(&marks, &state)
    };
    assert_eq!(copied(&WARES, (0, 0), 60).len(), 3);
    assert_eq!(copied(&WARES, (0, 1), 60), [(0, 1)], "it lies somewhere else now");
    assert_eq!(copied(&WARES, (0, 0), 4000), [(0, 0)], "the check is too old");
    let twin = [&WARES[..], &[("B", 20.0, "Maps", (3, 1))]].concat();
    assert_eq!(copied(&twin, (0, 0), 60), [(0, 0)], "two tabs have the same name");
    let quad = [&WARES[..], &[("B", 20.0, "Maps", (20, 1))]].concat();
    assert_eq!(copied(&quad, (0, 0), 60), [(0, 0)], "it is no tab of the shop");
}

#[test]
fn another_tab_of_the_shop_has_other_prices() {
    let state = selling(&WARES, &["A", "Elsewhere"], 60);
    let mut marks = Marks::default();
    copy(&mut marks, &state, (0, 0), 1);
    marks.on_click(Target::Tabs, false, Instant::now());
    assert_eq!(priced_cells(&marks, &state), []);
    copy(&mut marks, &state, (6, 6), 2);
    assert_eq!(priced_cells(&marks, &state), [(6, 6)]);
    marks.on_click(Target::Tabs, false, Instant::now());
    copy(&mut marks, &state, (0, 0), 1);
    assert_eq!(priced_cells(&marks, &state).len(), 3);
    // Something lies where trade has seen something else, so this is not that tab.
    let point = middle(Tab::SHOP, (5, 5));
    marks.put_at(FULL_HD, &Tabs::of(&Settings::default()), point, Item::Other);
    assert_eq!(priced_cells(&marks, &state), []);
}

#[test]
fn a_click_in_the_dialog_does_not_change_whose_price_is_written() {
    let (state, now) = (selling(&WARES, &["A"], 60), Instant::now());
    let mut marks = Marks::default();
    copy(&mut marks, &state, (0, 0), 1);
    marks.on_right_click(Target::Cell(Container::Stash, (3, 1)), now);
    marks.on_click(Target::Cell(Container::Stash, (8, 8)), false, now);
    marks.on_keys(ENTER);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (4, 7)]);
    // After a cancelled one, Enter confirms the price of something else.
    marks.on_right_click(Target::Cell(Container::Stash, (4, 7)), now);
    marks.on_keys(ESCAPE);
    copy(&mut marks, &state, (0, 0), 1);
    marks.on_click(Target::Cell(Container::Stash, (8, 8)), false, now);
    marks.on_keys(ENTER);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (4, 7)]);
}

#[test]
fn what_was_taken_before_its_tab_was_recognised_gets_no_price() {
    let wares = [("A", 100.0, "Maps", (0, 0)), ("Elsewhere", 20.0, "Tablets", (6, 6)), ("B", 100.0, "Tablets", (1, 1))];
    let (state, now) = (selling(&wares, &["A", "B", "New"], 60), Instant::now());
    // Trade has not told about the new one, so the tab is still not recognised after it.
    for is_new_copied in [false, true] {
        let mut marks = Marks::default();
        copy(&mut marks, &state, (0, 0), 1);
        marks.on_click(Target::Tabs, false, now);
        if is_new_copied {
            copy(&mut marks, &state, (9, 9), 3);
        }
        marks.on_click(Target::Cell(Container::Stash, (6, 6)), true, now);
        copy(&mut marks, &state, (1, 1), 2);
        assert!(!priced_cells(&marks, &state).contains(&(6, 6)), "{is_new_copied}");
    }
}

#[test]
fn what_was_taken_after_a_new_check_gets_no_price() {
    let (mut state, now) = (selling(&WARES, &["A"], 60), Instant::now());
    let mut marks = Marks::default();
    copy(&mut marks, &state, (0, 0), 1);
    marks.on_click(Target::Cell(Container::Stash, (4, 7)), true, now);
    marks.tidy(&state, now);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (3, 1)]);
    // It was put back before the next check, and that has seen it.
    state.shop.checked_at = state.shop.checked_at.map(|at| at + 30);
    marks.tidy(&state, now);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (3, 1), (4, 7)]);
    marks.on_click(Target::Cell(Container::Stash, (3, 1)), true, now);
    copy(&mut marks, &state, (0, 0), 1);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (4, 7)]);
}

#[test]
fn what_lies_in_an_emptied_cell_says_nothing_about_the_tab() {
    let mut state = selling(&WARES, &["A"], 60);
    assert!(state.add(&text("New").replace("Tier 15", "Tier 14")), "it is like nothing in the shop");
    let id = state.entries.iter().map(|entry| entry.id).max().unwrap();
    let mut marks = Marks::default();
    copy(&mut marks, &state, (0, 0), 1);
    marks.on_click(Target::Cell(Container::Stash, (4, 7)), true, Instant::now());
    marks.put_at(FULL_HD, &Tabs::of(&Settings::default()), middle(Tab::SHOP, (4, 7)), Item::Other);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (3, 1)]);
    copy(&mut marks, &state, (4, 7), id);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (3, 1), (4, 7)]);
}

#[test]
fn an_item_of_another_tab_of_the_shop_tells_that_it_is_open() {
    let wares = [&WARES[..], &[("B", 100.0, "Tablets", (1, 1))]].concat();
    let state = selling(&wares, &["A", "B"], 60);
    let mut marks = Marks::default();
    copy(&mut marks, &state, (0, 0), 1);
    copy(&mut marks, &state, (2, 2), 2);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (2, 2), (3, 1), (4, 7)], "something new in a free cell");
    copy(&mut marks, &state, (1, 1), 2);
    assert_eq!(priced_cells(&marks, &state), [(0, 0), (1, 1), (2, 2), (6, 6)]);
}

#[test]
fn the_prices_of_an_open_tab_end_an_hour_after_the_check() {
    let (mut state, now) = (selling(&WARES, &["A"], 60), Instant::now());
    let mut marks = Marks::default();
    copy(&mut marks, &state, (0, 0), 1);
    marks.tidy(&state, now);
    assert!(priced_cells(&marks, &state).len() == 3 && marks.is_waiting());
    state.shop.checked_at = state.shop.checked_at.map(|at| at - 3600);
    marks.tidy(&state, now);
    assert!(priced_cells(&marks, &state) == [(0, 0)] && !marks.is_waiting());
}
