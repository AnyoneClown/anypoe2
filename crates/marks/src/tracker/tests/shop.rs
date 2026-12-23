//! The prices in the shop, and how it is told from the stash, which opens in the same place.

use super::*;
use crate::Tabs;
use settings::Settings;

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
