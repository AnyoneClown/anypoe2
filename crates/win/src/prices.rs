//! The windows with the prices over the inventory and the stash. They are transparent, take no focus
//! and let every click through to the game. They belong to the input thread.

#[cfg(test)]
mod tests;

use super::bindings::{Binding, Bindings, Config};
use super::game::{cursor, game_area};
use super::layered::Layered;
use super::panel;
use app::{Shared, Watched};
use marks::{Area, Cells, Container, Item, Layout, Marks, Placed, Point, Pressed, Stamp, Tab, Tabs, Target};
use paint::{draw_loose, StampPainter};
use pictures::pictures_version;
use settings::ThemeName;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) struct Prices {
    pub marks: Watched<Marks>,
    /// What the windows were last made to show; `None` when they have to be looked over again.
    shown: Option<Shown>,
    inventory: Sheet,
    stash: Sheet,
    /// Those of currency in the stash that hang where it was copied.
    loose: Sheet,
    /// Those of the stacks whose cells are known.
    stacks: Sheet,
    keys: Keys,
    tabs: Tabs,
    /// Windows reports the mouse wheel to this program, and the clicks too.
    hears_wheel: bool,
}

/// Everything the prices depend on: where the game is, the numbers of the list, of the marks and of the
/// pictures.
type Shown = (Area, u64, u64, usize);

/// The keys that tell what is open in the game. They are only looked at, never taken away from the
/// game, and only while [`Marks::needs_keys`] says so.
#[derive(Default)]
struct Keys {
    /// Which of them the player has chosen in the game.
    bindings: Bindings,
    config: Config,
    /// Which of them were down the last time.
    down: [bool; WATCHED],
}

/// The inventory key, the one that closes everything, Escape, Enter, F and the two buttons of the mouse come before the others.
const SINGLE: usize = 7;
const WATCHED: usize = SINGLE + ARROWS.len() + Bindings::WALK;
const ARROWS: [u16; 4] = [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN];

impl Keys {
    /// Which of the keys have been pressed since the last call: the inventory key, the one that closes everything, Escape,
    /// Enter, F, the left and the right mouse button, `ARROWS` and those that move the character. `reported` is a button
    /// that Windows has just told about.
    fn pressed(&mut self, reported: Option<u16>) -> [bool; WATCHED] {
        let mut keys = [0; WATCHED];
        let [left, right] = buttons();
        let Bindings { inventory, close, walk } = self.bindings;
        let single = [inventory.key, close.key, VK_ESCAPE, VK_RETURN, b'F' as u16, left, right];
        for (slot, key) in keys.iter_mut().zip(single.into_iter().chain(ARROWS).chain(walk.map(|own| own.key))) {
            *slot = key;
        }
        self.compare(keys, reported, |key| unsafe { GetAsyncKeyState(key as i32) })
    }

    fn compare(&mut self, keys: [u16; WATCHED], reported: Option<u16>, state: impl Fn(u16) -> i16) -> [bool; WATCHED] {
        let state = keys.map(state);
        // The report may come before the state of the button has changed.
        let down = std::array::from_fn(|i| state[i] < 0 || Some(keys[i]) == reported);
        let before = std::mem::replace(&mut self.down, down);
        // The lowest bit tells about a press shorter than the time between two calls.
        std::array::from_fn(|i| !before[i] && (down[i] || state[i] & 1 != 0))
    }
}

/// What is held together with a key.
#[derive(Clone, Copy, Default)]
struct Held {
    ctrl: bool,
    alt: bool,
    windows: bool,
}

/// What these keys do in the game while this is held with them.
fn meaning(pressed: [bool; WATCHED], bindings: &Bindings, Held { ctrl, alt, windows }: Held) -> Pressed {
    let [inventory, close, escape, enter, f, ..] = pressed;
    let (arrows, walk) = pressed[SINGLE..].split_at(ARROWS.len());
    // With Ctrl held most keys do something else, unless the player has chosen them together with it.
    let is_own = |own: Binding| ctrl == own.with_ctrl && !alt && !windows;
    Pressed {
        inventory: inventory && is_own(bindings.inventory),
        // With Ctrl held the other skills are used, and the character still rolls. The other two are for Windows.
        close: close && (ctrl || !bindings.close.with_ctrl) && !alt && !windows,
        escape,
        // With Alt, Enter changes the mode of the window.
        enter: enter && !alt,
        search: f && ctrl,
        arrow: arrows.contains(&true) && !windows,
        walk: walk.iter().zip(bindings.walk).any(|(walk, own)| *walk && is_own(own)),
    }
}

pub(super) fn is_held(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

/// The buttons for a left and a right click. `GetAsyncKeyState` reports them as they are on the mouse,
/// whatever they mean to Windows.
fn buttons() -> [u16; 2] {
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        [VK_RBUTTON, VK_LBUTTON]
    } else {
        [VK_LBUTTON, VK_RBUTTON]
    }
}

/// That for a left click, in the same numbers.
pub(super) fn left_button() -> u16 {
    buttons()[0]
}

impl Prices {
    pub fn new() -> Self {
        Self {
            marks: Watched::default(),
            shown: None,
            inventory: Sheet::new("Waystone Pricer prices", false),
            stash: Sheet::new("Waystone Pricer stash prices", false),
            loose: Sheet::new("Waystone Pricer currency prices", true),
            stacks: Sheet::new("Waystone Pricer stack prices", false),
            keys: Keys::default(),
            tabs: Tabs::default(),
            hears_wheel: false,
        }
    }

    /// The player may choose other keys in the game at any time.
    pub fn follow_bindings(&mut self) {
        if let Some(bindings) = self.keys.config.news() {
            self.keys.bindings = bindings;
        }
    }

    pub fn set_options(&mut self, tabs: Tabs) {
        let old = std::mem::replace(&mut self.tabs, tabs);
        if old != tabs {
            let game = game_area();
            self.marks.change_tabs(old, tabs, |tab| Some(Layout::of(game?, tab)));
        }
    }

    /// What was copied at this place of the screen. Returns whether its price was over it already, and
    /// where it is now.
    pub fn put(&mut self, shared: &Shared, point: (i32, i32), item: Item) -> (bool, Placed) {
        let Some(game) = game_area() else { return (false, Placed::Nowhere) };
        let answer = self.marks.answer_at(game, &self.tabs, point, item);
        self.read_shelf(shared, game, item);
        answer
    }

    /// The same for an item the cursor has only gone over.
    pub fn sweep(&mut self, shared: &Shared, point: Point, item: Item) -> Placed {
        let Some(game) = game_area() else { return Placed::Nowhere };
        let placed = self.marks.sweep_at(game, &self.tabs, point, item);
        self.read_shelf(shared, game, item);
        placed
    }

    fn read_shelf(&mut self, shared: &Shared, game: Area, item: Item) {
        if let (Item::Known(known), Some(grid)) = (item, Layout::of(game, self.marks.tab()).grid(Container::Stash)) {
            self.marks.read_shelf(&shared.lock(), known.id, grid);
        }
    }

    /// The cells the cursor may be over now.
    pub fn cells(&self) -> Option<Cells> {
        Some(self.marks.cells(game_area()?, &self.tabs))
    }

    /// The price of this item is over it, as far as is known.
    pub fn shows(&self, point: (i32, i32), id: u64) -> bool {
        game_area().is_some_and(|game| self.marks.shows(game, point, id))
    }

    /// The player is pressing a key that closes the inventory or the stash, or walks away from it. `hotkey` is a key the
    /// game does not get now.
    pub fn is_closing(&self, hotkey: u16) -> bool {
        let mut keys = self.keys.bindings.closing(is_held(VK_CONTROL)).chain([VK_ESCAPE]);
        keys.any(|key| key != hotkey && is_held(key))
    }

    /// What was pressed before now is of no interest.
    pub fn forget_keys(&mut self) {
        self.keys.pressed(None);
    }

    /// Follows the keys and the mouse, which is at this point. The game must be the active window.
    pub fn follow(&mut self, point: Point, reported: Option<u16>) {
        let pressed = self.keys.pressed(reported);
        if !pressed.contains(&true) {
            return;
        }
        let [_, _, _, _, _, click, right_click, ..] = pressed;
        let ctrl = is_held(VK_CONTROL);
        let held = Held { ctrl, alt: is_held(VK_MENU), windows: is_held(VK_LWIN) || is_held(VK_RWIN) };
        self.marks.on_keys(meaning(pressed, &self.keys.bindings, held));
        if click {
            self.on_click(point, ctrl);
        }
        if let Some(target) = right_click.then(|| self.under_cursor(point, self.marks.tab())).flatten() {
            self.marks.on_right_click(target, Instant::now());
            self.on_loose_click(point, false);
        }
    }

    fn on_click(&mut self, point: Point, ctrl: bool) {
        let open = self.marks.tab();
        let Some(target) = self.under_cursor(point, open) else { return };
        for tab in self.tabs.all().filter(|tab| *tab != open) {
            if let Some(Target::Cell(Container::Stash, cell)) = self.under_cursor(point, tab) {
                self.marks.on_unknown_click(tab, cell, ctrl);
            }
        }
        if let Some(game) = game_area().filter(|_| ctrl) {
            self.marks.on_sent_to_inventory(game, point);
        }
        self.on_loose_click(point, !ctrl);
        self.marks.on_click(target, ctrl, Instant::now());
        if ctrl && self.tabs.shop {
            self.marks.on_stored(target);
        }
    }

    /// The key that clicks while it is held has clicked here, and [`Self::follow`] has been told about it.
    pub fn on_held_click(&mut self, point: Point) {
        if let Some(game) = game_area() {
            self.marks.on_held_click(game, &self.tabs, point);
        }
    }

    fn on_loose_click(&mut self, point: Point, is_plain: bool) {
        if let Some(game) = game_area() {
            self.marks.on_loose_click(game, point, is_plain);
        }
    }

    /// The game has become the active window. If this was done with a click, the game gets it too.
    pub fn on_return(&mut self) {
        if is_held(left_button()) {
            self.on_click(cursor(), is_held(VK_CONTROL));
        }
    }

    pub fn on_wheel(&mut self, point: Point) {
        if let Some(target) = self.under_cursor(point, self.marks.tab()) {
            self.marks.on_wheel(target, is_held(VK_CONTROL));
        }
    }

    /// What the cursor points at if this tab is open. `None` over the panel and outside the game.
    fn under_cursor(&self, (x, y): Point, tab: Tab) -> Option<Target> {
        let layout = Some(Layout::of(game_area()?, tab)).filter(|layout| layout.contains(x, y))?;
        let over_panel = panel::is_visible() && panel::is_at((x, y));
        (!over_panel).then(|| layout.target(x, y))
    }

    /// The wheel has no state to look at, so Windows has to report it, and with it every click at the moment it is
    /// made. It reports every movement of the mouse too, so this lasts only while a known tab of the stash is open.
    pub fn listen_to_wheel(&mut self, window: HWND, follow: bool) {
        let wanted = follow && self.marks.is_stash_shown();
        if wanted != self.hears_wheel {
            let (flags, window) = if wanted { (RIDEV_INPUTSINK, window) } else { (RIDEV_REMOVE, null_mut()) };
            // A mouse is number 2 on the first page of the USB standard.
            let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: flags, hwndTarget: window };
            if unsafe { RegisterRawInputDevices(&mouse, 1, size_of::<RAWINPUTDEVICE>() as u32) } != 0 {
                self.hears_wheel = wanted;
            }
        }
    }

    /// Draws the prices as they are now, or hides the windows when there are none. Called many times a
    /// second, and nearly always there is nothing new.
    pub fn update(&mut self, shared: &Shared) {
        let Some(game) = game_area() else { return self.hide() };
        let now = (game, shared.revision(), self.marks.revision(), pictures_version());
        if self.shown == Some(now) && !self.marks.is_waiting() {
            return;
        }
        let layout = Layout::of(game, self.marks.tab());
        let (inventory, stash, loose, stacks, theme) = {
            let state = shared.lock();
            self.marks.follow_game(game);
            self.marks.tidy(&state, Instant::now());
            self.shown = Some((game, state.revision(), self.marks.revision(), pictures_version()));
            let stamps = |container| layout.grid(container).map(|grid| (grid.whole(), self.marks.stamps(&state, container, grid)));
            let (loose, stacks) = (self.marks.loose_stamps(&state, game), self.marks.stack_stamps(&state));
            (stamps(Container::Inventory), stamps(Container::Stash), Some(loose), Some(stacks), state.settings.theme)
        };
        let sheets = [(&mut self.inventory, inventory), (&mut self.stash, stash), (&mut self.loose, loose), (&mut self.stacks, stacks)];
        if sheets.map(|(sheet, content)| sheet.show(content, theme)) != [true; 4] {
            self.shown = None; // the next time it may work
        }
    }

    pub fn hide(&mut self) {
        self.shown = None;
        self.inventory.window.hide();
        self.stash.window.hide();
        self.loose.window.hide();
        self.stacks.window.hide();
    }
}

/// What the mouse has done.
#[derive(Clone, Copy)]
pub(super) enum MouseNews {
    Wheel,
    /// This button was pressed. It is the one on the mouse, whatever it means to Windows.
    Press(u16),
}

/// `None` for a movement, which is nearly everything.
pub(super) fn mouse_news(data: LPARAM) -> Option<MouseNews> {
    let flags = unsafe {
        let mut input: RAWINPUT = zeroed();
        let mut size = size_of::<RAWINPUT>() as u32;
        let header = size_of::<RAWINPUTHEADER>() as u32;
        let read = GetRawInputData(data as HRAWINPUT, RID_INPUT, (&raw mut input).cast(), &mut size, header);
        if read == u32::MAX || input.header.dwType != RIM_TYPEMOUSE {
            return None;
        }
        input.data.mouse.Anonymous.Anonymous.usButtonFlags as u32
    };
    let all = [
        (RI_MOUSE_WHEEL, MouseNews::Wheel),
        (RI_MOUSE_LEFT_BUTTON_DOWN, MouseNews::Press(VK_LBUTTON)),
        (RI_MOUSE_RIGHT_BUTTON_DOWN, MouseNews::Press(VK_RBUTTON)),
    ];
    all.into_iter().find(|(flag, _)| flags & flag != 0).map(|(_, news)| news)
}

/// A window with prices.
struct Sheet {
    window: Layered,
    /// The prices have no cells, so they may cover each other.
    is_loose: bool,
    painter: StampPainter,
    /// What the window shows, so that it is drawn only when something changes.
    drawn: (Area, Vec<Stamp>, Option<ThemeName>, usize),
}

impl Sheet {
    fn new(name: &'static str, is_loose: bool) -> Self {
        Self { window: Layered::new(name), is_loose, painter: StampPainter::default(), drawn: (Area::default(), Vec::new(), None, 0) }
    }

    /// Returns whether Windows has done everything it was asked for.
    fn show(&mut self, content: Option<(Area, Vec<Stamp>)>, theme: ThemeName) -> bool {
        let Some((area, stamps)) = content.filter(|(_, stamps)| !stamps.is_empty()) else {
            self.window.hide();
            return true;
        };
        let wanted = (area, stamps, Some(theme), pictures_version());
        if self.drawn != wanted {
            let (painter, is_loose) = (&mut self.painter, self.is_loose);
            let draw = |pixels: &mut [u32]| {
                if is_loose {
                    draw_loose(pixels, area.width, &wanted.1, theme);
                    return None;
                }
                Some(painter.draw(pixels, area.width, &wanted.1, theme))
            };
            if !self.window.repaint(area, draw) {
                self.painter = StampPainter::default(); // the next time it may have to draw on another bitmap
                self.window.hide();
                return false;
            }
            self.drawn = wanted;
        }
        // Under the panel, which may stand over the inventory or the stash.
        self.window.show(if panel::is_visible() { panel::panel() } else { HWND_TOPMOST })
    }
}
