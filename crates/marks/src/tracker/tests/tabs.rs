//! Waystones and tablets in different tabs, and where the prices go when the settings are corrected.

use super::*;
use crate::layout::Spot;
use crate::testing::layout;
use crate::Tabs;
use settings::Settings;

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
    marks.follow_game(FULL_HD);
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
fn prices_find_their_cells_after_the_game_has_moved_too() {
    let tabs = |kind| Tabs { waystones: Tab::new(kind, false), tablets: Tab::new(kind, false), shop: false };
    let (wrong, right) = (tabs(StashTab::Waystones), tabs(StashTab::Normal));
    let cells = [(2, 6), (5, 7), (9, 8)];
    for (left, top, width, height) in
        [(0, 0, 1920, 1080), (-1920, 40, 1920, 1080), (200, 100, 1600, 900), (0, 0, 3440, 1440), (0, 0, 5120, 1440)]
    {
        let game = Area { left, top, width, height };
        let mut marks = Marks::default();
        for (id, cell) in (1..).zip(cells) {
            let point = middle(right.waystones, cell);
            assert_eq!(marks.put_at(FULL_HD, &wrong, point, Item::Known(waystone(id))), Placed::Over);
        }
        marks.follow_game(game);
        marks.change_tabs(wrong, right, |tab| Some(Layout::of(game, tab)));
        for (id, cell) in (1..).zip(cells) {
            assert!(marks.shows(game, middle_in(game, right.waystones, cell), id), "{cell:?} {game:?}");
        }
        assert_eq!(seen(&marks).1, (1..).zip(cells).collect::<Vec<_>>());
    }
}

#[test]
fn the_last_of_two_prices_stays_when_their_cells_become_one() {
    let tabs = |kind| Tabs { waystones: Tab::new(kind, false), tablets: Tab::new(StashTab::Off, false), shop: false };
    let quad = layout(FULL_HD, StashTab::Quad, false).0;
    let mut marks = Marks::default();
    marks.follow_game(FULL_HD);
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
    marks.board.marks.iter_mut().for_each(|m| m.spot = Spot { point: (100, 400), game: FULL_HD });
    marks.change_tabs(tabs, one, find);
    assert_eq!((marks.board.marks.len(), marks.board.pages.clone()), (2, vec![tabs.waystones; 2]));
    marks.change_tabs(one, tabs, find);
    let kept = |marks: &Marks| marks.board.marks.iter().map(|m| (m.item.id, marks.board.tab_of(m.place.page()))).collect::<Vec<_>>();
    assert_eq!(kept(&marks), [(5, tabs.tablets), (2, tabs.waystones)]);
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
        marks.follow_game(FULL_HD);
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
