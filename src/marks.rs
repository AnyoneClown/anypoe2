//! Prices over the inventory and the stash of the game: which cell holds which waystone, and when
//! they are shown.
//!
//! GGG allows a program to read the screen only once for every key press, so this one never looks at
//! it. Where a waystone lies is known from the cursor at the moment it was copied, and what is open
//! is concluded from the keys and clicks that open and close it.

use crate::app::{Entry, State};
use crate::pricing::Confidence;
use crate::settings::StashTab;
use std::time::{Duration, Instant};

/// How long the price stays after its waystone has been clicked: it is needed for the price dialog.
const TAKEN_TIME: Duration = Duration::from_secs(20);
/// The game answers within a frame or two, so presses this far apart are certainly answered separately.
const APART: Duration = Duration::from_millis(250);

/// A rectangle in screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Column and row.
pub type Cell = (i32, i32);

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
    cell: f32,
    columns: i32,
    rows: i32,
}

impl Grid {
    fn cell_at(&self, x: i32, y: i32) -> Option<Cell> {
        let at = |value: i32, from: f32| ((value as f32 + 0.5 - from) / self.cell).floor() as i32;
        let (column, row) = (at(x, self.left), at(y, self.top));
        ((0..self.columns).contains(&column) && (0..self.rows).contains(&row)).then_some((column, row))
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

    fn area(&self, column: i32, row: i32, columns: i32, rows: i32) -> Area {
        let x = |column: i32| (self.left + column as f32 * self.cell).round() as i32;
        let y = |row: i32| (self.top + row as f32 * self.cell).round() as i32;
        let (left, top) = (x(column), y(row));
        Area { left, top, width: x(column + columns) - left, height: y(row + rows) - top }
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
    /// The world between the stash and the inventory: the character walks away.
    World,
    Nothing,
}

/// The interface of the game grows with the height of its window. In units of 1/1600 of the height:
const UNITS: f32 = 1600.0;
/// the width of the stash and of the inventory, which keep to the edges of the window,
const PANEL: f32 = 985.0;
/// the right edge of the list of tabs next to the stash,
const TAB_LIST: f32 = 1200.0;
/// the search field: left, top, right and bottom,
const SEARCH: [f32; 4] = [607.0, 1304.0, 963.0, 1349.0];
/// and how much lower everything in a tab is when the tab is in a folder.
const FOLDER: f32 = 52.5;

/// Where the game draws what matters here. The numbers were measured on screenshots with heights
/// from 1080 to 2160 and are right to a pixel. With a controller the interface is different.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    game: Area,
    left: f32,
    top: f32,
    right: f32,
    unit: f32,
    inventory: Grid,
    /// `None` when the player wants no prices there.
    stash: Option<Grid>,
}

impl Layout {
    pub fn of(game: Area, tab: StashTab, in_folder: bool) -> Self {
        let height = game.height as f32;
        // On wider screens the game leaves black bars at both sides.
        let bar = (game.width as f32 - height * 2.4).max(0.0) / 2.0;
        let (left, top, unit) = (game.left as f32 + bar, game.top as f32, height / UNITS);
        let right = (game.left + game.width) as f32 - bar;
        let grid = |x: f32, y: f32, cell: f32, columns, rows| Grid { left: x, top: top + y * unit, cell: cell * unit, columns, rows };
        let folder = if in_folder { FOLDER } else { 0.0 };
        let stash = match tab {
            StashTab::Off => None,
            StashTab::Waystones => Some(grid(left + 62.7 * unit, 507.6 + folder, 72.0, 12, 8)),
            StashTab::Normal => Some(grid(left + 25.0 * unit, 186.7 + folder, 700.0 / 9.0, 12, 12)),
            StashTab::Quad => Some(grid(left + 25.0 * unit, 186.7 + folder, 350.0 / 9.0, 24, 24)),
        };
        Self { game, left, top, right, unit, inventory: grid(right - 960.0 * unit, 875.0, 78.0, 12, 5), stash }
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
        match self.stash {
            Some(_) if from_right < PANEL => Target::Nothing,
            Some(_) if from_left >= TAB_LIST => Target::World,
            Some(_) if from_left >= PANEL => Target::Tabs,
            Some(stash) if y < stash.top => Target::Tabs,
            _ => Target::Nothing,
        }
    }
}

// ---------- what is written ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Sure,
    Unsure,
    Waiting,
    Unknown,
}

/// The price of one waystone, in the currency it should be listed for.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub amount: String,
    /// As trade calls it; empty when there is no price.
    pub currency: String,
    pub tone: Tone,
}

impl Label {
    fn of(entry: &Entry) -> Self {
        let priced = entry.result.as_ref().and_then(|r| Some((&r.estimate, r.estimate.price.as_ref()?)));
        let sign = |text: &str, tone| Self { amount: text.into(), currency: String::new(), tone };
        match priced {
            Some((estimate, price)) => {
                let unsure = estimate.from_weaker || matches!(estimate.confidence, Confidence::None | Confidence::Low);
                Self {
                    amount: format!("{}{}", if unsure { "~" } else { "" }, price.amount),
                    currency: price.currency.clone(),
                    tone: if unsure { Tone::Unsure } else { Tone::Sure },
                }
            }
            None if entry.is_queued() => sign("…", Tone::Waiting),
            None => sign("?", Tone::Unknown),
        }
    }
}

/// One cell to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamp {
    pub area: Area,
    pub label: Label,
    /// The waystone has just been clicked.
    pub taken: bool,
}

// ---------- where and when ----------

/// What the player has just pressed in the game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pressed {
    pub inventory: bool,
    pub escape: bool,
    pub enter: bool,
    /// Ctrl+F, which starts a search in the stash.
    pub search: bool,
    /// An arrow, which opens another tab of the stash.
    pub arrow: bool,
    /// A key that moves the character.
    pub walk: bool,
}

/// The program cannot see which tab of the stash is open, so it calls everything that was priced
/// between two changes of the tab a page.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Inventory,
    Page(u32),
}

/// The stash, as far as is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stash {
    #[default]
    Closed,
    /// It is open, but shows a tab that has not been recognised yet.
    Unknown,
    Page(u32),
}

#[derive(Clone, Copy, Debug)]
struct Mark {
    place: Place,
    cell: Cell,
    /// The number of the entry.
    id: u64,
    /// The entry was removed from the list, but can still be brought back.
    removed: bool,
    /// Where the cursor was.
    point: (i32, i32),
}

#[derive(Default)]
pub struct Marks {
    marks: Vec<Mark>,
    /// The last clicked cell of the inventory. Its waystone has probably left it.
    taken: Option<(Cell, Instant)>,
    /// The inventory is open, as far as is known.
    open: bool,
    stash: Stash,
    last_page: u32,
    /// The cells clicked while the stash seemed to be closed.
    doubtful: Vec<Cell>,
    /// The player has hidden the prices together with the panel.
    hidden: bool,
    /// A message or a search is being typed, so letters mean nothing.
    typing: bool,
    /// When an item was sent to a merchant. The next Enter probably confirms its price.
    dialog: Option<Instant>,
}

impl Marks {
    /// There is something to show or to find out.
    pub fn needs_keys(&self) -> bool {
        !self.marks.is_empty() || self.stash != Stash::Closed
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A known tab of the stash is open, so it matters when it changes.
    pub fn is_stash_shown(&self) -> bool {
        matches!(self.stash, Stash::Page(_))
    }

    /// A waystone was copied in this cell, so what it lies in is certainly open. The stash opens the
    /// inventory too.
    pub fn put(&mut self, container: Container, cell: Cell, point: (i32, i32), id: u64) {
        if !self.needs_keys() {
            // The keys were not followed until now.
            (self.typing, self.dialog) = (false, None);
            self.doubtful.clear();
        }
        let place = match container {
            Container::Inventory => Place::Inventory,
            Container::Stash => {
                let page = self.find_page(cell, id);
                self.stash = Stash::Page(page);
                Place::Page(page)
            }
        };
        self.remove(place, cell);
        self.marks.push(Mark { place, cell, id, removed: false, point });
        if place == Place::Inventory && self.taken.is_some_and(|(c, _)| c == cell) {
            self.taken = None;
        }
        (self.open, self.hidden) = (true, false);
    }

    /// A known waystone in its place tells which page this is. Another one in that place tells that
    /// the tab has changed unnoticed: a waystone does not leave the stash without a click.
    fn find_page(&mut self, cell: Cell, id: u64) -> u32 {
        let shown = if let Stash::Page(page) = self.stash { Some(page) } else { None };
        // What lies in the cell now tells whether that click was a step.
        let doubtful = self.doubtful.contains(&cell);
        self.doubtful.retain(|c| *c != cell);
        let known = shown.into_iter().chain((1..=self.last_page).rev()).find(|page| self.stored(*page, cell) == Some(id));
        let Some(known) = known else {
            if doubtful {
                self.remove_from_stash(cell);
            }
            return shown.filter(|page| self.stored(*page, cell).is_none()).unwrap_or_else(|| {
                self.last_page += 1;
                self.last_page
            });
        };
        if let Some(shown) = shown.filter(|shown| *shown != known) {
            self.join(shown, known);
        }
        known
    }

    /// The waystone in this cell of a page.
    fn stored(&self, page: u32, cell: Cell) -> Option<u64> {
        self.marks.iter().find(|m| (m.place, m.cell) == (Place::Page(page), cell) && !m.removed).map(|m| m.id)
    }

    /// Something new may be priced in a tab before it is recognised. Then it has two pages, and they
    /// become one. When they contradict each other, something has happened unnoticed, and the newer
    /// page is more likely to be right.
    fn join(&mut self, new: u32, known: u32) {
        let differs = |m: &Mark| self.stored(new, m.cell).is_some_and(|id| id != m.id);
        let outdated: Vec<Cell> = self.marks_of(known).filter(|m| differs(m)).map(|m| m.cell).collect();
        self.marks.retain(|m| m.place != Place::Page(known) || !outdated.contains(&m.cell));
        if outdated.is_empty() {
            let cells: Vec<Cell> = self.marks_of(new).map(|m| m.cell).collect();
            self.marks.retain(|m| m.place != Place::Page(known) || !cells.contains(&m.cell));
            self.marks.iter_mut().filter(|m| m.place == Place::Page(new)).for_each(|m| m.place = Place::Page(known));
        }
    }

    fn marks_of(&self, page: u32) -> impl Iterator<Item = &Mark> {
        self.marks.iter().filter(move |m| m.place == Place::Page(page) && !m.removed)
    }

    /// Different waystones lie in the same cell of the two pages, so these are two tabs.
    fn contradict(&self, a: u32, b: u32) -> bool {
        self.marks_of(a).any(|m| self.stored(b, m.cell).is_some_and(|id| id != m.id))
    }

    /// Something else lies in this cell.
    pub fn put_other(&mut self, container: Container, cell: Cell) {
        match (container, self.stash) {
            (Container::Inventory, _) => self.remove(Place::Inventory, cell),
            (Container::Stash, Stash::Page(page)) if self.has(Place::Page(page), cell) => self.change_tab(),
            _ => {}
        }
    }

    fn has(&self, place: Place, cell: Cell) -> bool {
        self.marks.iter().any(|m| (m.place, m.cell) == (place, cell))
    }

    fn remove(&mut self, place: Place, cell: Cell) {
        self.marks.retain(|m| (m.place, m.cell) != (place, cell));
    }

    /// Drops the marks in this cell of every page.
    fn remove_from_stash(&mut self, cell: Cell) {
        self.marks.retain(|m| m.place == Place::Inventory || m.cell != cell);
    }

    /// The player has corrected what kind of tab the stash shows, so its prices find new cells.
    pub fn move_to(&mut self, layout: &Layout) {
        self.doubtful.clear();
        if layout.grid(Container::Stash).is_none() {
            self.stash = Stash::Closed;
        }
        self.marks.retain_mut(|mark| match (mark.place, layout.target(mark.point.0, mark.point.1)) {
            (Place::Inventory, _) => true,
            (Place::Page(_), Target::Cell(Container::Stash, cell)) => {
                mark.cell = cell;
                true
            }
            _ => false,
        });
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    pub fn on_keys(&mut self, pressed: Pressed) {
        if pressed.escape {
            // It closes the inventory, the stash and the price dialog.
            (self.open, self.typing) = (false, false);
            self.close_stash();
            self.forget_taken();
        } else if pressed.enter {
            // It confirms a price, or opens the chat and sends the message.
            let dialog = self.dialog.take();
            self.typing = !self.typing && dialog.is_none();
        } else if pressed.search {
            self.typing = true;
        } else if self.typing {
            // Everything else belongs to the text.
        } else if pressed.inventory {
            self.open = !self.open;
            self.close_stash();
        } else if pressed.walk {
            self.leave_stash();
        } else if pressed.arrow {
            self.change_tab();
        }
    }

    pub fn on_click(&mut self, target: Target, ctrl: bool, now: Instant) {
        self.typing = false;
        match target {
            Target::Cell(Container::Inventory, cell) => self.on_inventory_click(cell, ctrl, now),
            Target::Cell(Container::Stash, cell) => self.on_stash_click(cell, ctrl),
            Target::Search => self.typing = true,
            Target::Tabs => self.change_tab(),
            Target::World => self.leave_stash(),
            Target::Nothing => {}
        }
    }

    /// The wheel over the names of the tabs, or with Ctrl anywhere, opens another tab.
    pub fn on_wheel(&mut self, target: Target, ctrl: bool) {
        if ctrl || target == Target::Tabs {
            self.change_tab();
        }
    }

    fn change_tab(&mut self) {
        if self.stash != Stash::Closed {
            self.stash = Stash::Unknown;
        }
    }

    fn close_stash(&mut self) {
        self.doubtful.clear();
        (self.stash, self.dialog) = (Stash::Closed, None);
    }

    /// The game closes the stash when the character walks away, and the inventory with it.
    fn leave_stash(&mut self) {
        self.doubtful.clear();
        if self.stash != Stash::Closed {
            self.open = false;
            self.close_stash();
        }
    }

    /// The item is taken, goes to the inventory, or is changed by the orb in the hand.
    fn on_stash_click(&mut self, cell: Cell, ctrl: bool) {
        match self.stash {
            // This tab may have more pages, but not one that contradicts what is shown.
            Stash::Page(page) => {
                let same: Vec<u32> = (1..=self.last_page).filter(|other| !self.contradict(page, *other)).collect();
                self.marks.retain(|m| m.cell != cell || !same.iter().any(|page| m.place == Place::Page(*page)));
            }
            // This may be a step in the world.
            Stash::Closed if !ctrl => self.doubtful.push(cell),
            // Nobody knows in which tab this was, and no price is better than a wrong one.
            _ => self.remove_from_stash(cell),
        }
    }

    /// A left click takes the item, and one with Ctrl sends it to the stash.
    fn on_inventory_click(&mut self, cell: Cell, ctrl: bool, now: Instant) {
        // A plain click does not end the dialog: this is how the currency is chosen in it. A tab of
        // the stash asks for no price.
        if ctrl && !self.is_stash_shown() {
            self.dialog = Some(now);
        }
        if !self.has(Place::Inventory, cell) {
            return;
        }
        // The stash and the merchants open the inventory without a key.
        self.open |= ctrl;
        if self.open && !self.hidden {
            if self.taken.is_none_or(|(c, _)| c != cell) {
                self.forget_taken();
                self.taken = Some((cell, now));
            }
        } else if self.open {
            self.remove(Place::Inventory, cell);
        }
    }

    fn forget_taken(&mut self) {
        if let Some((cell, _)) = self.taken.take() {
            self.remove(Place::Inventory, cell);
        }
    }

    /// Drops the marks nobody needs any more.
    pub fn tidy(&mut self, state: &State, now: Instant) {
        if self.taken.is_some_and(|(_, at)| now.duration_since(at) >= TAKEN_TIME) {
            self.forget_taken();
        }
        self.dialog = self.dialog.filter(|at| now.duration_since(*at) < TAKEN_TIME);
        self.marks.retain(|m| state.remembers(m.id));
        self.marks.iter_mut().for_each(|m| m.removed = !state.entries.iter().any(|e| e.id == m.id));
    }

    /// Everything to draw now in one of the grids.
    pub fn stamps(&self, state: &State, container: Container, grid: &Grid) -> Vec<Stamp> {
        let place = match (container, self.stash) {
            _ if self.hidden => None,
            (Container::Inventory, _) => self.open.then_some(Place::Inventory),
            (Container::Stash, Stash::Page(page)) => Some(Place::Page(page)),
            (Container::Stash, _) => None,
        };
        let stamp = |mark: &Mark| {
            let entry = state.entries.iter().find(|e| e.id == mark.id)?;
            let taken = container == Container::Inventory && self.taken.is_some_and(|(cell, _)| cell == mark.cell);
            Some(Stamp { area: grid.place(mark.cell), label: Label::of(entry), taken })
        };
        self.marks.iter().filter(|m| Some(m.place) == place).filter_map(stamp).collect()
    }
}

/// What a copied item turned out to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    /// The number of its entry.
    Waystone(u64),
    Other,
    /// The clipboard could not be read.
    Unread,
}

/// A change of the clipboard after a press.
#[derive(Clone, Copy, Debug)]
pub struct Answer {
    /// The number Windows gives to every change.
    pub number: u32,
    pub item: Item,
    pub at: Instant,
}

/// Finds out what was copied at which place.
///
/// The game may skip a press, and two quick answers may be read as one. Then it is not known which
/// press got which answer, and a price in a wrong cell would be worse than none. This concerns only
/// the presses that followed each other quickly.
pub fn matched<P: Copy>(presses: &[(P, Instant)], answers: &[Answer]) -> Vec<(P, Item)> {
    let mut found = Vec::new();
    let mut left = answers;
    let mut series = presses.chunk_by(|a, b| b.1.duration_since(a.1) < APART).peekable();
    while let Some(presses) = series.next() {
        let end = series.peek().map(|next| next[0].1);
        let count = left.iter().take_while(|a| end.is_none_or(|end| a.at < end)).count();
        let (answers, later) = left.split_at(count);
        left = later;
        let repeated = answers.windows(2).any(|pair| pair[0].number == pair[1].number);
        if !repeated && presses.len() == answers.len() {
            found.extend(presses.iter().zip(answers).map(|((place, _), answer)| (*place, answer.item)));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: Area = Area { left: 0, top: 0, width: 1920, height: 1080 };

    fn layout(game: Area, tab: StashTab, in_folder: bool) -> (Layout, Grid) {
        let layout = Layout::of(game, tab, in_folder);
        (layout, *layout.grid(Container::Stash).unwrap())
    }

    #[test]
    fn the_inventory_is_where_others_have_measured_it() {
        // Left, top and the size of a cell, as measured on screenshots.
        let whole = |game| Layout::of(game, StashTab::Off, false).inventory.whole();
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
        assert!(Layout::of(FULL_HD, StashTab::Off, false).grid(Container::Stash).is_none());
    }

    #[test]
    fn the_cell_under_the_cursor_is_found() {
        for (container, tab) in [
            (Container::Inventory, StashTab::Off),
            (Container::Stash, StashTab::Waystones),
            (Container::Stash, StashTab::Normal),
            (Container::Stash, StashTab::Quad),
        ] {
            let layout = Layout::of(FULL_HD, tab, false);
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
        let off = Layout::of(game, StashTab::Off, false);
        assert_eq!(
            [(190, 115), (1000, 500), (520, 933)].map(|(x, y)| off.target(x, y)),
            [Target::Nothing, Target::Nothing, Target::Search]
        );
        let moved = Layout::of(Area { left: -100, top: 50, ..game }, StashTab::Waystones, false);
        assert!(moved.contains(-100, 50) && moved.contains(1899, 1174));
        for (x, y) in [(-101, 300), (1900, 300), (300, 49), (300, 1175)] {
            assert!(!moved.contains(x, y));
        }
    }

    #[test]
    fn answers_find_their_presses() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let answer = |number, item, ms| Answer { number, item, at: at(ms) };
        let (seven, eight) = (Item::Waystone(7), Item::Waystone(8));
        let quick = [("a", at(0)), ("b", at(100)), ("c", at(200))];
        let answers = [answer(1, seven, 20), answer(2, Item::Other, 120), answer(3, eight, 220)];
        assert_eq!(matched(&quick, &answers), [("a", seven), ("b", Item::Other), ("c", eight)]);
        // One press was skipped, or two answers were read as one.
        assert_eq!(matched(&quick, &[answers[0], answers[2]]), []);
        assert_eq!(matched(&quick[..2], &[answer(5, seven, 120), answer(5, seven, 121)]), []);
        assert_eq!(matched::<&str>(&[], &[]), []);

        // A skipped press spoils only its own series.
        let slow = [("a", at(0)), ("b", at(300)), ("c", at(700)), ("d", at(750))];
        assert_eq!(matched(&slow, &[answer(1, seven, 320), answer(2, eight, 720)]), [("b", seven)]);
        // Late answers do not go to the wrong press.
        assert_eq!(matched(&slow[..2], &[answer(1, seven, 310), answer(2, eight, 320)]), []);
    }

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

    fn put(marks: &mut Marks, cell: Cell, id: u64) {
        marks.put(Container::Inventory, cell, (0, 0), id);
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
        assert!(marks.marks.is_empty());
    }

    /// The left edges of the marks, and which of them is taken.
    fn shown(marks: &mut Marks, state: &State, now: Instant) -> Vec<(i32, bool)> {
        shown_in(marks, state, now, Container::Inventory)
    }

    fn shown_in(marks: &mut Marks, state: &State, now: Instant, container: Container) -> Vec<(i32, bool)> {
        let layout = Layout::of(FULL_HD, StashTab::Waystones, false);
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
        assert!(marks.marks.is_empty());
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
        state.dismiss_notice();
        assert_eq!(shown(&mut marks, &state, now), [(1, false)]);
        assert_eq!(marks.marks.len(), 1);
    }

    #[test]
    fn prices_in_the_stash_are_shown_with_their_tab() {
        let (state, now) = (state(&["A", "B", "C"]), Instant::now());
        let mut marks = Marks::default();
        let store = |marks: &mut Marks, cell, id| marks.put(Container::Stash, cell, (0, 0), id);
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
        marks.put(Container::Stash, (column, 0), (0, 0), id);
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
        let mut entries: Vec<_> = marks.marks.iter().filter(|m| m.place == Place::Page(page)).map(|m| (m.cell.0, m.id)).collect();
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
        assert!(marks.marks.is_empty() && marks.needs_keys());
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
            marks.put(container, cell, (x, y), id);
        }
        put(&mut marks, (5, 0), 3);
        marks.move_to(&normal.0);
        let cells: Vec<_> = marks.marks.iter().map(|m| m.cell).collect();
        assert_eq!(cells, [(2, 6), (7, 9), (5, 0)]);
        marks.move_to(&Layout::of(FULL_HD, StashTab::Off, false));
        assert_eq!(shown(&mut marks, &state, now), [(5, false)]);
        assert_eq!(marks.marks.len(), 1);
    }
}
