//! The windows with the prices over the inventory and the stash. They are transparent, take no focus
//! and let every click through to the game. They belong to the input thread.

use super::{client_rect, cursor, find_game, panel, wide};
use crate::app::{Shared, Watched};
use crate::marks::{Area, Container, Item, Layout, Marks, Pressed, Stamp, Tab, Tabs, Target};
use crate::pictures::pictures_version;
use crate::settings::ThemeName;
use crate::ui::StampPainter;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) struct Prices {
    pub marks: Watched<Marks>,
    /// What the windows were last made to show; `None` when they have to be looked over again.
    shown: Option<Shown>,
    inventory: Sheet,
    stash: Sheet,
    keys: Keys,
    tabs: Tabs,
    /// Windows reports the mouse wheel to this program.
    hears_wheel: bool,
}

/// Everything the prices depend on: where the game is, the numbers of the list, of the marks and of the
/// pictures.
type Shown = (Area, u64, u64, usize);

/// The keys that tell what is open in the game. They are only looked at, never taken away from the
/// game, and only while [`Marks::needs_keys`] says so.
#[derive(Default)]
struct Keys {
    inventory: u32,
    /// Which of them were down the last time.
    down: [bool; WATCHED],
}

/// The inventory key, Escape, Enter, F and the two buttons of the mouse come before the others.
const SINGLE: usize = 6;
const WATCHED: usize = SINGLE + ARROWS.len() + WALK.len();
const ARROWS: [u16; 4] = [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN];
/// The usual keys that move the character, and the one for the dodge roll.
const WALK: [u16; 5] = [b'W' as u16, b'A' as u16, b'S' as u16, b'D' as u16, VK_SPACE];

impl Keys {
    /// Which of the keys have been pressed since the last call: the inventory key, Escape, Enter, F,
    /// the left and the right mouse button, `ARROWS` and `WALK`.
    fn pressed(&mut self) -> [bool; WATCHED] {
        let mut keys = [0; WATCHED];
        let [left, right] = buttons();
        let single = [self.inventory as u16, VK_ESCAPE, VK_RETURN, b'F' as u16, left, right];
        for (slot, key) in keys.iter_mut().zip(single.into_iter().chain(ARROWS).chain(WALK)) {
            *slot = key;
        }
        let state = keys.map(|key| unsafe { GetAsyncKeyState(key as i32) });
        let down = state.map(|s| s < 0);
        let before = std::mem::replace(&mut self.down, down);
        // The lowest bit tells about a press shorter than the time between two calls.
        std::array::from_fn(|i| !before[i] && (down[i] || state[i] & 1 != 0))
    }
}

fn is_held(key: u16) -> bool {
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

impl Prices {
    pub fn new() -> Self {
        Self {
            marks: Watched::default(),
            shown: None,
            inventory: Sheet::new("Waystone Pricer prices"),
            stash: Sheet::new("Waystone Pricer stash prices"),
            keys: Keys::default(),
            tabs: Tabs::default(),
            hears_wheel: false,
        }
    }

    pub fn set_options(&mut self, inventory_key: u32, tabs: Tabs) {
        self.keys.inventory = inventory_key;
        let old = std::mem::replace(&mut self.tabs, tabs);
        if old != tabs {
            let game = game_area();
            self.marks.change_tabs(old, tabs, |tab| Some(Layout::of(game?, tab)));
        }
    }

    /// What was copied at which place of the screen. Returns `false` when the settings of the tabs
    /// must be wrong.
    pub fn put(&mut self, places: &[(POINT, Item)]) -> bool {
        let Some(game) = game_area() else { return true };
        let mut fits = true;
        for (point, item) in places {
            fits &= self.marks.put_at(game, &self.tabs, (point.x, point.y), *item);
        }
        fits
    }

    /// What was pressed before now is of no interest.
    pub fn forget_keys(&mut self) {
        self.keys.pressed();
    }

    /// Follows the keys and the mouse. The game must be the active window.
    pub fn follow(&mut self) {
        let pressed = self.keys.pressed();
        if !pressed.contains(&true) {
            return;
        }
        let [inventory, escape, enter, f, click, right_click, ..] = pressed;
        let (arrows, walk) = pressed[SINGLE..].split_at(ARROWS.len());
        let (ctrl, alt) = (is_held(VK_CONTROL), is_held(VK_MENU));
        let windows = is_held(VK_LWIN) || is_held(VK_RWIN);
        let alone = !ctrl && !alt && !windows;
        self.marks.on_keys(Pressed {
            inventory: inventory && alone,
            escape,
            // With Alt, Enter changes the mode of the window.
            enter: enter && !alt,
            search: f && ctrl,
            arrow: arrows.contains(&true) && !windows,
            walk: walk.contains(&true) && alone,
        });
        if click {
            self.on_click(ctrl);
        }
        if let Some(target) = right_click.then(|| self.under_cursor(self.marks.tab())).flatten() {
            self.marks.on_shop_click(target, Instant::now());
        }
    }

    fn on_click(&mut self, ctrl: bool) {
        let open = self.marks.tab();
        let Some(target) = self.under_cursor(open) else { return };
        for tab in self.tabs.all().filter(|tab| *tab != open) {
            if let Some(Target::Cell(Container::Stash, cell)) = self.under_cursor(tab) {
                self.marks.on_unknown_click(tab, cell, ctrl);
            }
        }
        self.marks.on_click(target, ctrl, Instant::now());
    }

    /// The game has become the active window. If this was done with a click, the game gets it too.
    pub fn on_return(&mut self) {
        if is_held(buttons()[0]) {
            self.on_click(is_held(VK_CONTROL));
        }
    }

    pub fn on_wheel(&mut self) {
        if let Some(target) = self.under_cursor(self.marks.tab()) {
            self.marks.on_wheel(target, is_held(VK_CONTROL));
        }
    }

    /// What the cursor points at if this tab is open. `None` over the panel and outside the game.
    fn under_cursor(&self, tab: Tab) -> Option<Target> {
        let point = cursor();
        let layout = Some(Layout::of(game_area()?, tab)).filter(|layout| layout.contains(point.x, point.y))?;
        let over_panel = panel::is_visible() && panel::is_under_cursor();
        (!over_panel).then(|| layout.target(point.x, point.y))
    }

    /// The wheel has no state to look at, so Windows has to report it. It reports every movement of
    /// the mouse too, so this lasts only while a known tab of the stash is open.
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
        let (inventory, stash, theme) = {
            let state = shared.lock();
            self.marks.tidy(&state, Instant::now());
            self.shown = Some((game, state.revision(), self.marks.revision(), pictures_version()));
            let stamps = |container| layout.grid(container).map(|grid| (grid.whole(), self.marks.stamps(&state, container, grid)));
            (stamps(Container::Inventory), stamps(Container::Stash), state.settings.theme)
        };
        let done = [self.inventory.show(inventory, theme), self.stash.show(stash, theme)];
        if done != [true; 2] {
            self.shown = None; // the next time it may work
        }
    }

    pub fn hide(&mut self) {
        self.shown = None;
        self.inventory.hide();
        self.stash.hide();
    }
}

/// Where the running game is on the screen.
fn game_area() -> Option<Area> {
    let r = find_game().and_then(client_rect)?;
    Some(Area { left: r.left, top: r.top, width: r.right - r.left, height: r.bottom - r.top })
}

/// Whether this news about the mouse is a turn of its wheel.
pub(super) fn is_wheel(data: LPARAM) -> bool {
    unsafe {
        let mut input: RAWINPUT = zeroed();
        let mut size = size_of::<RAWINPUT>() as u32;
        let header = size_of::<RAWINPUTHEADER>() as u32;
        let read = GetRawInputData(data as HRAWINPUT, RID_INPUT, (&raw mut input).cast(), &mut size, header);
        read != u32::MAX
            && input.header.dwType == RIM_TYPEMOUSE
            && input.data.mouse.Anonymous.Anonymous.usButtonFlags as u32 & RI_MOUSE_WHEEL != 0
    }
}

/// A window with prices.
struct Sheet {
    name: &'static str,
    /// Created with the first price.
    window: HWND,
    visible: bool,
    painter: StampPainter,
    bitmap: Option<Bitmap>,
    /// What the window shows, so that it is drawn only when something changes.
    drawn: (Area, Vec<Stamp>, Option<ThemeName>, usize),
}

impl Sheet {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            window: null_mut(),
            visible: false,
            painter: StampPainter::default(),
            bitmap: None,
            drawn: (Area::default(), Vec::new(), None, 0),
        }
    }

    /// Returns whether Windows has done everything it was asked for.
    fn show(&mut self, content: Option<(Area, Vec<Stamp>)>, theme: ThemeName) -> bool {
        let Some((area, stamps)) = content.filter(|(_, stamps)| !stamps.is_empty()) else {
            self.hide();
            return true;
        };
        let wanted = (area, stamps, Some(theme), pictures_version());
        if self.drawn != wanted {
            if self.window.is_null() {
                self.window = unsafe { create_window(self.name) };
            }
            if !self.paint(area, &wanted.1, theme) {
                self.hide();
                return false;
            }
            self.drawn = wanted;
        }
        if !self.visible {
            // Under the panel, which may stand over the inventory or the stash.
            let after = if panel::is_visible() { panel::panel() } else { HWND_TOPMOST };
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            self.visible = unsafe { SetWindowPos(self.window, after, 0, 0, 0, 0, flags) } != 0;
        }
        self.visible
    }

    /// Gives the window its picture, place and size in one step.
    fn paint(&mut self, area: Area, stamps: &[Stamp], theme: ThemeName) -> bool {
        let size = (area.width, area.height);
        if self.bitmap.as_ref().is_none_or(|bitmap| bitmap.size != size) {
            self.bitmap = Bitmap::new(size);
        }
        let Some(bitmap) = &mut self.bitmap else { return false };
        self.painter.draw(bitmap.pixels(), area.width, stamps, theme);
        bitmap.show_in(self.window, area)
    }

    fn hide(&mut self) {
        if std::mem::take(&mut self.visible) {
            unsafe { ShowWindow(self.window, SW_HIDE) };
        }
    }
}

unsafe fn create_window(name: &str) -> HWND {
    let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let (class, name) = (wide("STATIC"), wide(name));
    CreateWindowExW(style, class.as_ptr(), name.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), null_mut(), null())
}

/// Memory that Windows can show in a window. It is kept for as long as the size stays the same.
struct Bitmap {
    dc: HDC,
    handle: HBITMAP,
    /// What was selected in `dc` before it.
    previous: HGDIOBJ,
    pixels: *mut u32,
    size: (i32, i32),
}

impl Bitmap {
    fn new(size: (i32, i32)) -> Option<Self> {
        let (width, height) = size;
        if width <= 0 || height <= 0 {
            return None;
        }
        unsafe {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // the first line is the top one
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bits = null_mut();
            let dc = CreateCompatibleDC(null_mut());
            let handle = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if handle.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            Some(Self { dc, handle, previous: SelectObject(dc, handle), pixels: bits.cast(), size })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        let (width, height) = self.size;
        // Windows gave this much memory in `new`, and it belongs to the bitmap until `drop`.
        unsafe {
            GdiFlush(); // it may still be copying the previous picture
            std::slice::from_raw_parts_mut(self.pixels, width as usize * height as usize)
        }
    }

    fn show_in(&self, window: HWND, area: Area) -> bool {
        let place = POINT { x: area.left, y: area.top };
        let size = SIZE { cx: self.size.0, cy: self.size.1 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe { UpdateLayeredWindow(window, null_mut(), &place, &size, self.dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA) != 0 }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.handle);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_gets_its_picture() {
        // It is never shown: this only checks that Windows accepts the picture.
        let window = unsafe { create_window("Waystone Pricer test") };
        let area = Area { left: 10, top: 20, width: 30, height: 40 };
        let mut bitmap = Bitmap::new((30, 40)).unwrap();
        for color in [0xff102030, 0] {
            assert_eq!(bitmap.pixels().len(), 30 * 40);
            bitmap.pixels().fill(color);
            assert!(bitmap.pixels().iter().all(|pixel| *pixel == color));
            assert!(bitmap.show_in(window, area));
        }
        let mut place = unsafe { zeroed() };
        unsafe { GetWindowRect(window, &mut place) };
        assert_eq!((place.left, place.top, place.right, place.bottom), (10, 20, 40, 60));
        unsafe { DestroyWindow(window) };
        assert!(Bitmap::new((0, 40)).is_none());
    }
}
