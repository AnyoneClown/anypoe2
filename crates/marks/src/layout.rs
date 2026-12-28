//! Where the game draws the inventory and the stash, and what is under the cursor.

use item::Class;
use settings::{Settings, StashTab};

/// A rectangle in screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    /// The game does not fill a wider screen than this: it leaves a black bar of this width at both sides.
    pub fn black_bar(&self) -> f32 {
        (self.width as f32 - self.height as f32 * 2.4).max(0.0) / 2.0
    }

    pub(super) fn has(&self, (x, y): (i32, i32)) -> bool {
        (self.left..self.left + self.width).contains(&x) && (self.top..self.top + self.height).contains(&y)
    }

    pub(super) fn middle(&self) -> (i32, i32) {
        (self.left + self.width / 2, self.top + self.height / 2)
    }

    /// How far a point in it is from its middle, squared; its sides are 1.
    pub(super) fn miss(&self, (x, y): (i32, i32)) -> f32 {
        let from_middle = |value: i32, from: i32, size: i32| (value as f32 + 0.5 - from as f32) / size.max(1) as f32 - 0.5;
        from_middle(x, self.left, self.width).powi(2) + from_middle(y, self.top, self.height).powi(2)
    }

    /// The smallest one that holds all of these.
    pub fn around(areas: impl Iterator<Item = Self>) -> Self {
        let join = |a: Self, b: Self| {
            let (left, top) = (a.left.min(b.left), a.top.min(b.top));
            let (right, bottom) = ((a.left + a.width).max(b.left + b.width), (a.top + a.height).max(b.top + b.height));
            Self { left, top, width: right - left, height: bottom - top }
        };
        areas.reduce(join).unwrap_or_default()
    }
}

/// Column and row.
pub type Cell = (i32, i32);

/// Where the cursor was, and where the game was then. Once the game has moved or has got another size, the same place in it
/// is at another point of the screen, see [`Layout::target_of`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub point: (i32, i32),
    pub game: Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// The inventory of the character.
    Inventory,
    Stash,
}

/// Cells of the same size on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    left: f32,
    top: f32,
    pub(super) cell: f32,
    columns: i32,
    rows: i32,
}

impl Grid {
    fn cell_at(&self, x: i32, y: i32) -> Option<Cell> {
        let at = |value: i32, from: f32| ((value as f32 + 0.5 - from) / self.cell).floor() as i32;
        let cell = (at(x, self.left), at(y, self.top));
        self.has(cell).then_some(cell)
    }

    /// How far this point is from the middle of its cell, squared; the side of a cell is 1. `None`
    /// outside the cells.
    pub(super) fn miss(&self, x: i32, y: i32) -> Option<f32> {
        self.cell_at(x, y)?;
        let from_middle = |value: i32, from: f32| ((value as f32 + 0.5 - from) / self.cell).fract() - 0.5;
        Some(from_middle(x, self.left).powi(2) + from_middle(y, self.top).powi(2))
    }

    pub(super) fn has(&self, (column, row): Cell) -> bool {
        (0..self.columns).contains(&column) && (0..self.rows).contains(&row)
    }

    /// How many columns and rows there are.
    pub fn size(&self) -> (i32, i32) {
        (self.columns, self.rows)
    }

    pub fn whole(&self) -> Area {
        self.area(0, 0, self.columns, self.rows)
    }

    /// Relative to the whole grid.
    pub fn place(&self, (column, row): Cell) -> Area {
        let (whole, cell) = (self.whole(), self.area(column, row, 1, 1));
        Area { left: cell.left - whole.left, top: cell.top - whole.top, ..cell }
    }

    /// The cell at this point of the screen, and not relative to anything.
    pub(super) fn cell_around(&self, (x, y): (i32, i32)) -> Option<Area> {
        self.cell_at(x, y).map(|(column, row)| self.area(column, row, 1, 1))
    }

    fn area(&self, column: i32, row: i32, columns: i32, rows: i32) -> Area {
        let x = |column: i32| (self.left + column as f32 * self.cell).round() as i32;
        let y = |row: i32| (self.top + row as f32 * self.cell).round() as i32;
        let (left, top) = (x(column), y(row));
        Area { left, top, width: x(column + columns) - left, height: y(row + rows) - top }
    }
}

/// A tab of the stash, or of the shop where the merchant sells the items of the player. The shop
/// opens in the place of the stash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tab {
    pub kind: StashTab,
    pub in_folder: bool,
    pub in_shop: bool,
    /// Things lie anywhere in it, and not in cells of the same size.
    pub is_loose: bool,
}

impl Tab {
    /// Every tab of the shop is a normal one, and all of them are in a folder called Shop.
    pub const SHOP: Self = Self { kind: StashTab::Normal, in_folder: true, in_shop: true, is_loose: false };
    /// The tab of the currency, and those of everything else that is exchanged. It counts as one in a folder, which has
    /// one more row of names, until the stacks tell that it is in none.
    pub const GOODS: Self = Self { kind: StashTab::Off, in_folder: true, in_shop: false, is_loose: true };

    pub fn new(kind: StashTab, in_folder: bool) -> Self {
        Self { kind, in_folder, in_shop: false, is_loose: false }
    }
}

/// The tabs where the player keeps the waystones and the tablets. It may be the same one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tabs {
    pub waystones: Tab,
    pub tablets: Tab,
    /// Items that have a price already lie in the shop, not in the stash.
    pub shop: bool,
}

impl Tabs {
    pub fn of(settings: &Settings) -> Self {
        Self {
            waystones: Tab::new(settings.stash_tab, settings.stash_folder),
            tablets: Tab::new(settings.tablet_tab, settings.tablet_folder),
            shop: settings.listed_in_shop,
        }
    }

    /// The tab where such items lie, if they lie in the stash.
    pub fn holding(&self, class: Class) -> Tab {
        match class {
            Class::Waystone => self.waystones,
            Class::Tablet => self.tablets,
            Class::Good => Tab::GOODS,
            // It lies anywhere, and most of it takes more than one cell, so no price is put over it.
            Class::Gear => Tab::new(StashTab::Off, false),
            // And nobody has told which tab has these.
            Class::Piece => Tab::new(StashTab::Off, false),
        }
    }

    /// The tabs of the stash, one for every kind of items.
    pub(super) fn own(&self) -> [Tab; Class::WITH_TAB.len()] {
        Class::WITH_TAB.map(|class| self.holding(class))
    }

    /// Everything that may be open.
    pub fn all(&self) -> impl Iterator<Item = Tab> {
        self.own().into_iter().chain(self.shop.then_some(Tab::SHOP))
    }
}

/// What a click means for the prices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Cell(Container, Cell),
    /// The search field under the stash.
    Search,
    /// The names of the tabs, their list, or the buttons of the waystone tab.
    Tabs,
    /// The red cross that closes the inventory.
    Cross,
    /// The world between the stash and the inventory: the character walks away.
    World,
    Nothing,
}

/// The interface of the game grows with the height of its window. In units of 1/1600 of the height:
const UNITS: f32 = 1600.0;
/// the width of the stash and of the inventory, which keep to the edges of the window,
const PANEL: f32 = 985.0;
/// where the content of a tab begins, below the names of the tabs,
const CONTENT: f32 = 186.7;
/// and how far from the left edge the cells of a normal tab begin,
const CELLS: f32 = 25.0;
/// the right edge of the list of tabs next to the stash,
const TAB_LIST: f32 = 1200.0;
/// the search field: left, top, right and bottom,
const SEARCH: [f32; 4] = [607.0, 1304.0, 963.0, 1349.0];
/// the cross of the inventory: how far its edges are from the right edge of the window and from the top,
const CROSS: [f32; 4] = [28.0, 78.0, 70.0, 122.0];
/// and how much lower everything in a tab is when the tab is in a folder.
const FOLDER: f32 = 52.5;

/// How far two points are from each other, in the same units.
pub(super) fn apart(game: Area, a: (i32, i32), b: (i32, i32)) -> f32 {
    ((a.0 - b.0) as f32).hypot((a.1 - b.1) as f32) * UNITS / game.height.max(1) as f32
}

/// Where the game draws what matters here. The numbers were measured on screenshots with heights
/// from 1080 to 2160 and are right to a pixel. With a controller the interface is different.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    game: Area,
    left: f32,
    top: f32,
    right: f32,
    unit: f32,
    /// The right edge of what belongs to the stash, in units.
    end: f32,
    inventory: Grid,
    /// `None` when the player wants no prices there.
    stash: Option<Grid>,
    /// The lower edge of the names of the tabs. `None` when it does not matter which tab is open.
    names: Option<f32>,
}

impl Layout {
    pub fn of(game: Area, tab: Tab) -> Self {
        let bar = game.black_bar();
        let (left, top, unit) = (game.left as f32 + bar, game.top as f32, game.height as f32 / UNITS);
        let right = (game.left + game.width) as f32 - bar;
        let grid = |x: f32, y: f32, cell: f32, columns, rows| Grid { left: x, top: top + y * unit, cell: cell * unit, columns, rows };
        let folder = if tab.in_folder { FOLDER } else { 0.0 };
        let stash = match tab.kind {
            StashTab::Off => None,
            StashTab::Waystones => Some(grid(left + 62.7 * unit, 507.6 + folder, 72.0, 12, 8)),
            StashTab::Normal => Some(grid(left + CELLS * unit, CONTENT + folder, 700.0 / 9.0, 12, 12)),
            StashTab::Quad => Some(grid(left + CELLS * unit, CONTENT + folder, 350.0 / 9.0, 24, 24)),
        };
        let names = if tab.is_loose { Some(top + (CONTENT + folder) * unit) } else { stash.map(|stash| stash.top) };
        // The shop has no list of its tabs.
        let end = if tab.in_shop { PANEL } else { TAB_LIST };
        Self { game, left, top, right, unit, end, inventory: grid(right - 960.0 * unit, 875.0, 78.0, 12, 5), stash, names }
    }

    pub fn grid(&self, container: Container) -> Option<&Grid> {
        match container {
            Container::Inventory => Some(&self.inventory),
            Container::Stash => self.stash.as_ref(),
        }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        let Area { left, top, width, height } = self.game;
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    }

    pub fn target(&self, x: i32, y: i32) -> Target {
        for container in [Container::Inventory, Container::Stash] {
            if let Some(cell) = self.grid(container).and_then(|grid| grid.cell_at(x, y)) {
                return Target::Cell(container, cell);
            }
        }
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let (from_left, from_right, from_top) = ((x - self.left) / self.unit, (self.right - x) / self.unit, (y - self.top) / self.unit);
        let [left, top, right, bottom] = SEARCH;
        if (left..right).contains(&from_left) && (top..bottom).contains(&from_top) {
            return Target::Search;
        }
        let [right, top, left, bottom] = CROSS;
        if (right..left).contains(&from_right) && (top..bottom).contains(&from_top) {
            return Target::Cross;
        }
        match self.names {
            Some(_) if from_right < PANEL => Target::Nothing,
            Some(_) if from_left >= self.end => Target::World,
            Some(_) if from_left >= PANEL => Target::Tabs,
            Some(names) if y < names => Target::Tabs,
            _ => Target::Nothing,
        }
    }

    /// What is at this place of the stash, wherever the game was when the cursor pointed at it.
    pub(super) fn target_of(&self, spot: Spot) -> Target {
        let (x, y) = spot.point;
        if spot.game == self.game {
            return self.target(x, y);
        }
        // The stash keeps to the left edge and grows with the height.
        let was = Self::of(spot.game, Tab::GOODS);
        let now = |value: i32, from: f32, to: f32| (to + (value as f32 + 0.5 - from) / was.unit * self.unit).floor() as i32;
        self.target(now(x, was.left, self.left), now(y, was.top, self.top))
    }

    /// Where a tab of the stash shows what is in it, and how many pixels a unit has.
    pub(super) fn tab_area(&self) -> (Area, f32) {
        let at = |value: f32| (value * self.unit).round() as i32;
        let (left, top) = (self.left.round() as i32, self.top.round() as i32 + at(CONTENT));
        (Area { left, top, width: at(PANEL), height: at(SEARCH[1] - CONTENT) }, self.unit)
    }

    /// A cell of a special tab on the screen. Its left edge, upper edge, width and height are in units, and are counted from
    /// where the cells of a normal tab begin.
    pub(super) fn in_tab(&self, [left, top, width, height]: [f32; 4], in_folder: bool) -> Area {
        let from = self.top + (CONTENT + if in_folder { FOLDER } else { 0.0 }) * self.unit;
        let x = |value: f32| (self.left + (CELLS + value) * self.unit).round() as i32;
        let y = |value: f32| (from + value * self.unit).round() as i32;
        Area { left: x(left), top: y(top), width: x(left + width) - x(left), height: y(top + height) - y(top) }
    }

    pub(super) fn is_in_tab(&self, x: i32, y: i32) -> bool {
        let Area { left, top, width, height } = self.tab_area().0;
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{layout, of, FULL_HD};

    #[test]
    fn the_inventory_is_where_others_have_measured_it() {
        // Left, top and the size of a cell, as measured on screenshots.
        let whole = |game| of(game, StashTab::Off).inventory.whole();
        for (width, height, left, top, cell) in
            [(1920, 1080, 1272, 591, 52.65), (3440, 1440, 2576, 788, 70.2), (3840, 2160, 2544, 1181, 105.3), (1920, 1200, 1200, 656, 58.5)]
        {
            let whole = whole(Area { width, height, ..FULL_HD });
            assert!((whole.left - left).abs() <= 1 && (whole.top - top).abs() <= 1, "{whole:?} at {width}x{height}");
            assert!((whole.width as f32 - cell * 12.0).abs() <= 1.0 && (whole.height as f32 - cell * 5.0).abs() <= 1.0);
        }
        // A window in another place, and one that is wider than the game can fill.
        assert_eq!(whole(Area { left: -100, top: 50, ..FULL_HD }).left, whole(FULL_HD).left - 100);
        let wide = whole(Area { width: 5120, height: 1440, ..FULL_HD });
        assert_eq!(wide.left + 864, 5120 - 832);
    }

    #[test]
    fn the_stash_is_where_it_was_measured() {
        // The first and the last line in both directions, as seen on screenshots.
        for (width, height, tab, in_folder, [left, top, right, bottom]) in [
            (2560, 1440, StashTab::Normal, false, [22, 168, 862, 1008]),
            (3840, 2160, StashTab::Normal, false, [34, 253, 1294, 1513]),
            (1920, 1080, StashTab::Normal, true, [17, 162, 647, 792]),
            (1920, 1080, StashTab::Quad, false, [17, 126, 647, 756]),
            (2560, 1440, StashTab::Waystones, false, [56, 457, 834, 975]),
            (1920, 1080, StashTab::Waystones, false, [42, 342, 625, 732]),
        ] {
            let whole = layout(Area { width, height, ..FULL_HD }, tab, in_folder).1.whole();
            let found = [whole.left, whole.top, whole.left + whole.width, whole.top + whole.height];
            let near = found.iter().zip([left, top, right, bottom]).all(|(found, seen)| (found - seen).abs() <= 1);
            assert!(near, "{found:?} for {tab:?} at {width}x{height}");
        }
        assert!(of(FULL_HD, StashTab::Off).grid(Container::Stash).is_none());
    }

    #[test]
    fn the_shop_is_where_it_was_measured() {
        // On a part of a screenshot that was made smaller, so the game begins outside of it.
        let game = Area { left: -6, top: -7, width: 1444, height: 812 };
        let layout = Layout::of(game, Tab::SHOP);
        let whole = layout.grid(Container::Stash).unwrap().whole();
        let found = [whole.left, whole.top, whole.left + whole.width, whole.top + whole.height];
        assert!(found.iter().zip([7, 115, 481, 589]).all(|(found, seen)| (found - seen).abs() <= 1), "{found:?}");
        for (x, y, target) in [
            (156, 75, Target::Tabs),    // the shop
            (267, 103, Target::Tabs),   // one of its tabs
            (466, 44, Target::Tabs),    // the cross that closes it
            (390, 666, Target::Search), // the search field
            (520, 300, Target::World),  // nothing stands beside it
        ] {
            assert_eq!(layout.target(x, y), target, "{x}, {y}");
        }
        assert_eq!(of(game, StashTab::Normal).target(520, 300), Target::Tabs);
    }

    #[test]
    fn the_cross_of_the_inventory_is_where_it_was_measured() {
        // On a screenshot that was made smaller.
        let game = Area { width: 2000, height: 1125, ..FULL_HD };
        for tab in [StashTab::Off, StashTab::Waystones] {
            let target = |x, y| of(game, tab).target(x, y);
            for (x, y) in [(1966, 70), (1955, 62), (1977, 79)] {
                assert_eq!(target(x, y), Target::Cross, "{x}, {y}");
            }
            // The tab with the cosmetics, and a weapon.
            assert!([(1856, 84), (1958, 180)].iter().all(|(x, y)| target(*x, *y) == Target::Nothing));
        }
    }

    #[test]
    fn the_cell_under_the_cursor_is_found() {
        for (container, tab) in [
            (Container::Inventory, StashTab::Off),
            (Container::Stash, StashTab::Waystones),
            (Container::Stash, StashTab::Normal),
            (Container::Stash, StashTab::Quad),
        ] {
            let layout = of(FULL_HD, tab);
            let grid = layout.grid(container).unwrap();
            let whole = grid.whole();
            for (column, row) in (0..grid.columns).flat_map(|column| (0..grid.rows).map(move |row| (column, row))) {
                let place = grid.place((column, row));
                let (left, top) = (whole.left + place.left, whole.top + place.top);
                for (x, y) in [
                    (left + 1, top + 1),
                    (left + place.width / 2, top + place.height / 2),
                    (left + place.width - 2, top + place.height - 2),
                ] {
                    assert_eq!(layout.target(x, y), Target::Cell(container, (column, row)));
                }
            }
            let (right, bottom) = (whole.left + whole.width, whole.top + whole.height);
            for (x, y) in [(whole.left - 2, 700), (right + 2, 700), (whole.left + 200, whole.top - 2), (whole.left + 200, bottom + 2)] {
                assert!(!matches!(layout.target(x, y), Target::Cell(..)));
            }
        }
    }

    #[test]
    fn the_tab_of_the_currency_has_edges_but_no_cells() {
        let layout = Layout::of(FULL_HD, Tab::GOODS);
        assert!(layout.grid(Container::Stash).is_none());
        for (x, y, target, is_in_tab) in [
            (300, 110, Target::Tabs, false),
            (300, 140, Target::Tabs, true), // the names of the tabs in a folder may be here, or a stack
            (300, 400, Target::Nothing, true),
            (500, 895, Target::Search, false),
            (700, 400, Target::Tabs, false), // the list of the tabs
            (1000, 500, Target::World, false),
            (1500, 300, Target::Nothing, false), // the equipment
        ] {
            assert_eq!((layout.target(x, y), layout.is_in_tab(x, y)), (target, is_in_tab), "{x}, {y}");
        }
    }

    #[test]
    fn a_click_beside_the_cells_is_understood() {
        // Seen on a screenshot of the waystone tab, 2000 pixels wide.
        let game = Area { width: 2000, height: 1125, ..FULL_HD };
        let layout = layout(game, StashTab::Waystones, false).0;
        for (x, y, target) in [
            (190, 115, Target::Tabs),     // the name of a tab
            (456, 255, Target::Tabs),     // a button with a tier
            (316, 335, Target::Tabs),     // one of the tabs below them
            (655, 72, Target::Tabs),      // the cross that closes the stash
            (770, 330, Target::Tabs),     // the list of the tabs
            (520, 933, Target::Search),   // the search field
            (30, 500, Target::Nothing),   // the edge
            (180, 850, Target::Nothing),  // the empty place under the cells
            (120, 1000, Target::Nothing), // life
            (1000, 500, Target::World),
            (1650, 300, Target::Nothing), // the equipment
        ] {
            assert_eq!(layout.target(x, y), target, "{x}, {y}");
        }
        let off = of(game, StashTab::Off);
        assert_eq!(
            [(190, 115), (1000, 500), (520, 933)].map(|(x, y)| off.target(x, y)),
            [Target::Nothing, Target::Nothing, Target::Search]
        );
        let moved = of(Area { left: -100, top: 50, ..game }, StashTab::Waystones);
        assert!(moved.contains(-100, 50) && moved.contains(1899, 1174));
        for (x, y) in [(-101, 300), (1900, 300), (300, 49), (300, 1175)] {
            assert!(!moved.contains(x, y));
        }
    }
}
