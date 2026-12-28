//! What the tests of the tracker share: the items, the keys and clicks, and what is seen after them.
//! Every subject has a file of its own, so a change of one behaviour touches the tests in one place.

mod closing;
mod crafting;
mod inventory;
mod keys;
mod loose;
mod shop;
mod stash;
mod tabs;

use super::*;
use crate::testing::{of, waystone, FULL_HD};
use crate::{Item, Known};
use item::testing::text;
use settings::StashTab;

fn state(names: &[&str]) -> State {
    let mut state = State::default();
    for name in names {
        assert!(state.add(&text(name)));
    }
    state
}

const NOTHING: Pressed = Pressed { inventory: false, close: false, escape: false, enter: false, search: false, arrow: false, walk: false };
const INVENTORY: Pressed = Pressed { inventory: true, ..NOTHING };
/// Space closes everything, and the character rolls.
const SPACE: Pressed = Pressed { close: true, walk: true, ..NOTHING };
const ESCAPE: Pressed = Pressed { escape: true, ..NOTHING };
const ENTER: Pressed = Pressed { enter: true, ..NOTHING };
const SEARCH: Pressed = Pressed { search: true, ..NOTHING };
const ARROW: Pressed = Pressed { arrow: true, ..NOTHING };
const WALK: Pressed = Pressed { walk: true, ..NOTHING };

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

/// A left click at this point of the screen, told to the marks in the same order as by `Prices` of `win`.
fn left_click(marks: &mut Marks, tabs: &Tabs, (x, y): (i32, i32), ctrl: bool) {
    let open = marks.tab();
    for tab in tabs.all().filter(|tab| *tab != open) {
        if let Target::Cell(Container::Stash, cell) = Layout::of(FULL_HD, tab).target(x, y) {
            marks.on_unknown_click(tab, cell, ctrl);
        }
    }
    marks.on_loose_click(FULL_HD, (x, y), !ctrl);
    marks.on_click(Layout::of(FULL_HD, open).target(x, y), ctrl, Instant::now());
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

/// Prices a waystone in the first row of the stash.
fn store(marks: &mut Marks, column: i32, id: u64) {
    marks.put(Container::Stash, (column, 0), (0, 0), waystone(id));
}

fn stored(marks: &mut Marks, state: &State) -> Vec<i32> {
    let mut columns: Vec<i32> = shown_in(marks, state, Instant::now(), Container::Stash).iter().map(|(column, _)| *column).collect();
    columns.sort();
    columns
}

/// The prices of the stash by columns: the number of the entry in each.
fn entries(marks: &Marks) -> Vec<(i32, u64)> {
    let Stash::Page(page) = marks.stash else { return Vec::new() };
    let mut entries: Vec<_> = marks.board.marks.iter().filter(|m| m.place == Place::Page(page)).map(|m| (m.cell.0, m.item.id)).collect();
    entries.sort();
    entries
}

/// The middle of a cell in this tab.
fn middle(tab: Tab, cell: Cell) -> (i32, i32) {
    middle_in(FULL_HD, tab, cell)
}

fn middle_in(game: Area, tab: Tab, cell: Cell) -> (i32, i32) {
    let layout = Layout::of(game, tab);
    let grid = layout.grid(Container::Stash).unwrap();
    let (whole, place) = (grid.whole(), grid.place(cell));
    (whole.left + place.left + place.width / 2, whole.top + place.top + place.height / 2)
}

fn listed(id: u64) -> Item {
    Item::Known(Known { is_listed: true, ..waystone(id) })
}

/// The items whose prices are shown over the stash now, by their cells, and the tab they are in.
fn seen(marks: &Marks) -> (Tab, Vec<(u64, Cell)>) {
    let Stash::Page(page) = marks.stash else { return (marks.tab(), Vec::new()) };
    let mut seen: Vec<_> = marks.board.marks_of(page).map(|m| (m.item.id, m.cell)).collect();
    seen.sort_unstable();
    (marks.board.tab_of(page), seen)
}
