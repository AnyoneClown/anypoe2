//! In which cells of the stash stacks of currency lie.
//!
//! In the special tabs, such as those of the currency and of the essences, everything has a cell of its own, and the table
//! `slots.txt` knows them all. It is written by `examples/slots_data.rs`. Nothing tells which tab is open, so it is
//! concluded from where the stacks were copied: it is the tab in which they lie where they belong, or else a normal one.

use crate::layout::{Area, Container, Layout, Tab};
use item::good;
use settings::StashTab;
use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("slots.txt");

/// How little each of these fits, compared with a stack in the middle of a cell of its own. A stack that lies in a cell of
/// its own only by accident must not outweigh the others, which lie in none.
const IN_FREE: f32 = 1.0;
const IN_NORMAL: f32 = 0.9;
const NOWHERE: f32 = 4.0;
/// The player sorts the tabs in another way: into folders, or not.
const UNUSUAL: f32 = 0.05;

struct Slot {
    tab: usize,
    /// Left, top, width and height, in units of the layout.
    place: [f32; 4],
}

#[derive(Default)]
struct Table {
    tabs: Vec<&'static str>,
    /// By the place in the table of everything that is exchanged.
    own: HashMap<usize, Vec<Slot>>,
    /// Those for anything.
    free: Vec<Slot>,
}

fn table() -> &'static Table {
    static SLOTS: OnceLock<Table> = OnceLock::new();
    SLOTS.get_or_init(|| {
        let places: HashMap<&str, usize> = good::all().iter().enumerate().map(|(place, good)| (good.trade, place)).collect();
        let mut table = Table::default();
        for line in TABLE.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&'static str> = line.split('\t').collect();
            let &[name, left, top, width, height, what] = &fields[..] else { continue };
            let tab = table.tabs.iter().position(|tab| *tab == name).unwrap_or_else(|| {
                table.tabs.push(name);
                table.tabs.len() - 1
            });
            let slot = Slot { tab, place: [left, top, width, height].map(|number| number.parse().unwrap_or_default()) };
            match places.get(what) {
                Some(place) => table.own.entry(*place).or_default().push(slot),
                None => table.free.push(slot),
            }
        }
        table
    })
}

/// Uncut gems have a special tab too, but nobody knows its cells.
fn may_lie_elsewhere(good: usize) -> bool {
    good::all()[good].trade.starts_with("uncut-")
}

/// A stack that was copied.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stack {
    pub point: (i32, i32),
    /// Its place in the table of everything that is exchanged.
    pub good: Option<usize>,
    /// The player has pointed at it, probably near its middle. A cursor that only went over it was anywhere in the cell.
    pub is_aimed: bool,
}

/// The tab that may be open.
#[derive(Clone, Copy, Debug)]
pub(super) enum Kind {
    Special(usize),
    /// Or a quad one, which nobody can tell from it.
    Normal,
}

/// What the stacks tell together.
pub(super) struct Found {
    /// The kind of the tab they lie in. `None`: nothing tells it.
    pub kind: Option<Kind>,
    /// That tab is certainly in no folder: one of them would lie above the cells then, or between them.
    pub is_outside: bool,
    /// The cell of each on the screen. `None` for those whose cell is not known.
    pub cells: Vec<Option<Area>>,
}

struct Guess {
    kind: Kind,
    in_folder: bool,
    layout: Layout,
}

impl Guess {
    /// The cell of this stack, and how little that fits.
    fn cell(&self, stack: &Stack) -> Option<(Area, f32)> {
        let miss = |area: Area| if stack.is_aimed { area.miss(stack.point) } else { 0.0 };
        let Kind::Special(tab) = self.kind else {
            let area = self.layout.grid(Container::Stash)?.cell_around(stack.point)?;
            return Some((area, IN_NORMAL + miss(area)));
        };
        let find = |slots: &[Slot]| {
            let mut areas = slots.iter().filter(|slot| slot.tab == tab).map(|slot| self.layout.in_tab(slot.place, self.in_folder));
            areas.find(|area| area.has(stack.point))
        };
        let own = stack.good.and_then(|good| table().own.get(&good)).and_then(|slots| find(slots));
        own.map(|area| (area, miss(area))).or_else(|| find(&table().free).map(|area| (area, IN_FREE + miss(area))))
    }
}

/// Where these stacks lie. All of them are in the same tab.
pub(super) fn find(game: Area, stacks: &[Stack], uses_folders: bool) -> Found {
    let unknown = || Found { kind: None, is_outside: false, cells: vec![None; stacks.len()] };
    let tells = |stack: &&Stack| stack.good.is_some_and(|good| !may_lie_elsewhere(good));
    if !stacks.iter().any(|stack| tells(&stack)) {
        return unknown();
    }
    let kinds = (0..table().tabs.len()).map(Kind::Special).chain([Kind::Normal]);
    let guess = |kind, in_folder| Guess { kind, in_folder, layout: Layout::of(game, Tab::new(StashTab::Normal, in_folder)) };
    let guesses = kinds.flat_map(|kind| [false, true].map(|in_folder| guess(kind, in_folder)));
    let misfit = |guess: &Guess| {
        let unusual = if guess.in_folder == uses_folders { 0.0 } else { UNUSUAL };
        unusual + stacks.iter().filter(tells).map(|stack| guess.cell(stack).map_or(NOWHERE, |(_, misfit)| misfit)).sum::<f32>()
    };
    let Some(best) = guesses.min_by(|a, b| misfit(a).total_cmp(&misfit(b))) else { return unknown() };
    let other = guess(best.kind, true);
    let is_only_here = |stack: &Stack| best.cell(stack).is_some() && other.cell(stack).is_none();
    Found {
        kind: Some(best.kind),
        is_outside: stacks.iter().filter(tells).any(is_only_here),
        cells: stacks.iter().map(|stack| Some(best.cell(stack)?.0)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FULL_HD;

    fn cells(game: Area, stacks: &[Stack], uses_folders: bool) -> Vec<Option<Area>> {
        find(game, stacks, uses_folders).cells
    }

    fn place(trade: &str) -> usize {
        good::all().iter().position(|good| good.trade == trade).unwrap_or_else(|| panic!("{trade}"))
    }

    /// The cell of this in a tab.
    fn slot(tab: &str, trade: &str, in_folder: bool) -> Area {
        let slots = &table().own[&place(trade)];
        let slot = slots.iter().find(|slot| table().tabs[slot.tab] == tab).unwrap();
        Layout::of(FULL_HD, Tab::GOODS).in_tab(slot.place, in_folder)
    }

    fn stack(trade: &str, point: (i32, i32)) -> Stack {
        Stack { point, good: Some(place(trade)), is_aimed: true }
    }

    fn normal(cell: (i32, i32), in_folder: bool) -> Area {
        let layout = Layout::of(FULL_HD, Tab::new(StashTab::Normal, in_folder));
        let grid = layout.grid(Container::Stash).unwrap();
        let (whole, area) = (grid.whole(), grid.place(cell));
        Area { left: whole.left + area.left, top: whole.top + area.top, ..area }
    }

    #[test]
    fn every_cell_of_the_table_is_read() {
        let table = table();
        assert_eq!(table.tabs.len(), 9);
        assert_eq!(table.own.values().map(Vec::len).sum::<usize>() + table.free.len(), TABLE.lines().count() - 3);
        assert!(table.own.len() > 450 && table.free.len() == 18, "{} {}", table.own.len(), table.free.len());
        let (whole, _) = Layout::of(FULL_HD, Tab::GOODS).tab_area();
        for slot in table.own.values().flatten().chain(&table.free) {
            let area = Layout::of(FULL_HD, Tab::GOODS).in_tab(slot.place, true);
            assert_eq!(Area::around([whole, area].into_iter()), whole, "it is in the tab: {:?}", slot.place);
        }
    }

    #[test]
    fn a_stack_has_the_cell_where_it_belongs() {
        for (tab, trade) in [("Currency", "exalted"), ("Ritual", "omen-of-whittling"), ("Essence", "essence-of-the-body")] {
            for in_folder in [false, true] {
                let area = slot(tab, trade, in_folder);
                // Wherever the cursor was in it, as long as it was in no cell of a tab outside the folder.
                assert_eq!(cells(FULL_HD, &[stack(trade, area.middle())], in_folder), [Some(area)], "{trade}");
            }
        }
        let area = slot("Currency", "divine", false);
        let (x, y) = area.middle();
        for away in [-15, 15] {
            assert_eq!(cells(FULL_HD, &[stack("divine", (x + away, y + away))], false), [Some(area)]);
        }
        for point in [(area.left, area.top), (area.left + area.width - 1, area.top + area.height - 1)] {
            assert_eq!(cells(FULL_HD, &[Stack { is_aimed: false, ..stack("divine", point) }], false), [Some(area)]);
        }
    }

    #[test]
    fn the_others_tell_which_tab_it_is() {
        // An omen in one of the cells for anything, and two orbs where they belong.
        let free = Layout::of(FULL_HD, Tab::GOODS).in_tab(table().free[2].place, false);
        let orbs = ["exalted", "divine"].map(|trade| slot("Currency", trade, false));
        let omen = stack("omen-of-whittling", (free.left + 4, free.top + 4));
        let stacks = [omen, stack("exalted", orbs[0].middle()), stack("divine", orbs[1].middle())];
        assert_eq!(cells(FULL_HD, &stacks, false), [Some(free), Some(orbs[0]), Some(orbs[1])]);
        // The same tab in a folder is recognised although the player uses none elsewhere.
        let orbs = ["exalted", "divine"].map(|trade| slot("Currency", trade, true));
        let stacks = [stack("exalted", orbs[0].middle()), stack("divine", orbs[1].middle())];
        assert_eq!(cells(FULL_HD, &stacks, false), [Some(orbs[0]), Some(orbs[1])]);
    }

    #[test]
    fn a_normal_tab_has_cells_of_one_size() {
        for in_folder in [false, true] {
            let areas = [(1, 1), (2, 1), (1, 2), (7, 9)].map(|cell| normal(cell, in_folder));
            let goods = ["omen-of-whittling", "exalted", "essence-of-the-body", "divine"];
            let stacks: Vec<Stack> = goods.iter().zip(areas).map(|(trade, area)| stack(trade, area.middle())).collect();
            assert_eq!(cells(FULL_HD, &stacks, false), areas.map(Some), "{in_folder}");
        }
        // One of them lies where it would in the tab of the currency, and that is an accident.
        let area = slot("Currency", "exalted", false);
        let stacks = [stack("exalted", area.middle()), stack("divine", normal((7, 9), false).middle())];
        let found = cells(FULL_HD, &stacks, false);
        assert_eq!(found[1], Some(normal((7, 9), false)));
        // A cursor that only went over the stacks says nothing about the folder, so it is the usual thing.
        for in_folder in [false, true] {
            let edge = |cell| {
                let area = normal(cell, in_folder);
                Stack { is_aimed: false, ..stack("divine", (area.left + 20, area.top + 1)) }
            };
            let found = cells(FULL_HD, &[(3, 3), (4, 3), (5, 3)].map(edge), in_folder);
            assert_eq!(found, [(3, 3), (4, 3), (5, 3)].map(|cell| Some(normal(cell, in_folder))));
        }
    }

    #[test]
    fn what_kind_of_tab_it_is_follows_from_the_cells() {
        let at = |cell, in_folder| stack("omen-of-whittling", normal(cell, in_folder).middle());
        let found = |stacks: &[Stack]| {
            let found = find(FULL_HD, stacks, false);
            (matches!(found.kind, Some(Kind::Normal)), found.kind.is_none(), found.is_outside)
        };
        // Where the names of the tabs in a folder would be, no stack lies.
        assert_eq!(found(&[at((3, 0), false)]), (true, false, true));
        assert_eq!(found(&[at((3, 0), true)]), (true, false, false));
        assert_eq!(found(&[at((3, 5), false)]), (true, false, false), "it may lie there in both");
        for in_folder in [false, true] {
            let orb = stack("divine", slot("Currency", "divine", in_folder).middle());
            assert_eq!(found(&[orb]), (false, false, !in_folder));
        }
        assert_eq!(found(&[stack("uncut-skill-gem-19", (200, 400))]), (false, true, false));
    }

    #[test]
    fn nothing_is_guessed_about_the_tab_of_the_gems() {
        let gem = stack("uncut-skill-gem-19", (200, 400));
        assert_eq!(cells(FULL_HD, &[gem], false), [None]);
        assert_eq!(cells(FULL_HD, &[Stack { good: None, ..gem }], false), [None]);
        let area = normal((2, 4), false);
        let stacks = [stack("divine", area.middle()), Stack { point: normal((3, 4), false).middle(), ..gem }];
        assert_eq!(cells(FULL_HD, &stacks, false)[1], Some(normal((3, 4), false)), "it lies beside something else");
        assert!(cells(FULL_HD, &[], false).is_empty());
    }
}
