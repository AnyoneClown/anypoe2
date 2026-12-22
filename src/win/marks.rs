//! The windows with the prices over the inventory and the stash. They are transparent, take no focus
//! and let every click through to the game. They belong to the input thread.

use super::{client_rect, cursor, find_game, panel, wide};
use crate::app::Shared;
use crate::marks::{Area, Container, Item, Layout, Marks, Pressed, Stamp, Target};
use crate::settings::{StashTab, ThemeName};
use crate::ui::{draw_stamps, pictures_version, Picture};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) struct Prices {
    pub marks: Marks,
    inventory: Sheet,
    stash: Sheet,
    keys: Keys,
    stash_tab: StashTab,
    in_folder: bool,
    /// Windows reports the mouse wheel to this program.
    hears_wheel: bool,
}

/// The keys that tell what is open in the game. They are only looked at, never taken away from the
/// game, and only while [`Marks::needs_keys`] says so.
#[derive(Default)]
struct Keys {
    inventory: u32,
    /// Which of them were down the last time.
    down: [bool; WATCHED],
}

const WATCHED: usize = 5 + ARROWS.len() + WALK.len();
const ARROWS: [u16; 4] = [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN];
/// The usual keys that move the character, and the one for the dodge roll.
const WALK: [u16; 5] = [b'W' as u16, b'A' as u16, b'S' as u16, b'D' as u16, VK_SPACE];

impl Keys {
    /// Which of the keys have been pressed since the last call: the inventory key, Escape, Enter, F,
    /// the left mouse button, `ARROWS` and `WALK`.
    fn pressed(&mut self) -> [bool; WATCHED] {
        let mut keys = [0; WATCHED];
        keys[..5].copy_from_slice(&[self.inventory as u16, VK_ESCAPE, VK_RETURN, b'F' as u16, click_button()]);
        keys[5..5 + ARROWS.len()].copy_from_slice(&ARROWS);
        keys[5 + ARROWS.len()..].copy_from_slice(&WALK);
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

/// `GetAsyncKeyState` reports the buttons as they are on the mouse, whatever they mean to Windows.
fn click_button() -> u16 {
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    }
}

impl Prices {
    pub fn new() -> Self {
        Self {
            marks: Marks::default(),
            inventory: Sheet::new("Waystone Pricer prices"),
            stash: Sheet::new("Waystone Pricer stash prices"),
            keys: Keys::default(),
            stash_tab: StashTab::Off,
            in_folder: false,
            hears_wheel: false,
        }
    }

    pub fn set_options(&mut self, inventory_key: u32, stash_tab: StashTab, in_folder: bool) {
        self.keys.inventory = inventory_key;
        if (self.stash_tab, self.in_folder) != (stash_tab, in_folder) {
            (self.stash_tab, self.in_folder) = (stash_tab, in_folder);
            if let Some(layout) = self.layout() {
                self.marks.move_to(&layout);
            }
        }
    }

    /// The interface of the running game.
    fn layout(&self) -> Option<Layout> {
        let r = find_game().and_then(client_rect)?;
        let game = Area { left: r.left, top: r.top, width: r.right - r.left, height: r.bottom - r.top };
        Some(Layout::of(game, self.stash_tab, self.in_folder))
    }

    /// What was copied at which place of the screen. Returns `false` when a waystone lies above the
    /// cells of the stash: then the player has chosen the wrong kind of tab.
    pub fn put(&mut self, places: &[(POINT, Item)]) -> bool {
        let Some(layout) = self.layout() else { return true };
        let mut fits = true;
        for (point, item) in places {
            match (layout.target(point.x, point.y), item) {
                (Target::Cell(container, cell), Item::Waystone(id)) => self.marks.put(container, cell, (point.x, point.y), *id),
                (Target::Cell(container, cell), Item::Other) => self.marks.put_other(container, cell),
                (Target::Tabs, Item::Waystone(_)) => fits = false,
                _ => {}
            }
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
        let [inventory, escape, enter, f, click, ..] = pressed;
        let (arrows, walk) = pressed[5..].split_at(ARROWS.len());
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
        if let Some(target) = self.under_cursor().filter(|_| click) {
            self.marks.on_click(target, ctrl, Instant::now());
        }
    }

    /// The game has become the active window. If this was done with a click, the game gets it too.
    pub fn on_return(&mut self) {
        if let Some(target) = self.under_cursor().filter(|_| is_held(click_button())) {
            self.marks.on_click(target, is_held(VK_CONTROL), Instant::now());
        }
    }

    pub fn on_wheel(&mut self) {
        if let Some(target) = self.under_cursor() {
            self.marks.on_wheel(target, is_held(VK_CONTROL));
        }
    }

    /// `None` over the panel and outside the game.
    fn under_cursor(&self) -> Option<Target> {
        let point = cursor();
        let layout = self.layout().filter(|layout| layout.contains(point.x, point.y))?;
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

    /// Draws the prices as they are now, or hides the windows when there are none.
    pub fn update(&mut self, shared: &Shared) {
        let Some(layout) = self.layout() else { return self.hide() };
        let (inventory, stash, theme) = {
            let state = shared.lock();
            self.marks.tidy(&state, Instant::now());
            let stamps = |container| layout.grid(container).map(|grid| (grid.whole(), self.marks.stamps(&state, container, grid)));
            (stamps(Container::Inventory), stamps(Container::Stash), state.settings.theme)
        };
        self.inventory.show(inventory, theme);
        self.stash.show(stash, theme);
    }

    pub fn hide(&mut self) {
        self.inventory.hide();
        self.stash.hide();
    }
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
    /// What the window shows, so that it is drawn only when something changes.
    drawn: (Area, Vec<Stamp>, Option<ThemeName>, usize),
}

impl Sheet {
    fn new(name: &'static str) -> Self {
        Self { name, window: null_mut(), visible: false, drawn: (Area::default(), Vec::new(), None, 0) }
    }

    fn show(&mut self, content: Option<(Area, Vec<Stamp>)>, theme: ThemeName) {
        let Some((area, stamps)) = content.filter(|(_, stamps)| !stamps.is_empty()) else { return self.hide() };
        let wanted = (area, stamps, Some(theme), pictures_version());
        if self.drawn != wanted {
            if self.window.is_null() {
                self.window = unsafe { create_window(self.name) };
            }
            let picture = draw_stamps(area.width, area.height, &wanted.1, theme);
            if !unsafe { paint(self.window, area, &picture) } {
                return self.hide();
            }
            self.drawn = wanted;
        }
        if !self.visible {
            // Under the panel, which may stand over the inventory or the stash.
            let after = if panel::is_visible() { panel::panel() } else { HWND_TOPMOST };
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            self.visible = unsafe { SetWindowPos(self.window, after, 0, 0, 0, 0, flags) } != 0;
        }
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

/// Gives the window its picture, place and size in one step.
unsafe fn paint(window: HWND, area: Area, picture: &Picture) -> bool {
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: picture.width,
        biHeight: -picture.height, // the first line is the top one
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..zeroed()
    };
    let mut bits = null_mut();
    let dc = CreateCompatibleDC(null_mut());
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let mut done = false;
    if !bitmap.is_null() {
        std::ptr::copy_nonoverlapping(picture.pixels.as_ptr(), bits.cast(), picture.pixels.len());
        let old = SelectObject(dc, bitmap);
        let place = POINT { x: area.left, y: area.top };
        let size = SIZE { cx: picture.width, cy: picture.height };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        done = UpdateLayeredWindow(window, null_mut(), &place, &size, dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA) != 0;
        SelectObject(dc, old);
        DeleteObject(bitmap);
    }
    DeleteDC(dc);
    done
}
