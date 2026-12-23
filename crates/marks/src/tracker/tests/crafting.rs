//! Items that were changed or taken: an old price never stands over what lies there now.

use super::*;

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
