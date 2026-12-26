//! Transparent windows over the game. They take no focus and let every click through to it.

use super::wide;
use marks::Area;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) struct Layered {
    name: &'static str,
    /// Created with the first picture.
    window: HWND,
    visible: bool,
    bitmap: Option<Bitmap>,
    /// Where the window shows this bitmap already, so that only what changes in it has to be handed over.
    shown: Option<Area>,
}

impl Layered {
    pub fn new(name: &'static str) -> Self {
        Self { name, window: null_mut(), visible: false, bitmap: None, shown: None }
    }

    /// Gives the window its picture, place and size in one step. `draw` gets the pixels row by row.
    /// Returns whether Windows has done everything it was asked for.
    pub fn paint(&mut self, area: Area, draw: impl FnOnce(&mut [u32])) -> bool {
        self.repaint(area, |pixels| {
            draw(pixels);
            None
        })
    }

    /// The same when `draw` may change only a part of the picture, and tells which. While the size is the same and
    /// nothing has failed, it finds what it has drawn the last time.
    pub fn repaint(&mut self, area: Area, draw: impl FnOnce(&mut [u32]) -> Option<Area>) -> bool {
        if self.window.is_null() {
            self.window = unsafe { create_window(self.name) };
        }
        let size = (area.width, area.height);
        if self.bitmap.as_ref().is_none_or(|bitmap| bitmap.size != size) {
            (self.bitmap, self.shown) = (Bitmap::new(size), None);
        }
        let Some(bitmap) = &mut self.bitmap else { return false };
        let changed = draw(bitmap.pixels()).filter(|_| self.shown == Some(area));
        let is_done = bitmap.show_in(self.window, area, changed);
        self.shown = is_done.then_some(area);
        is_done
    }

    /// Shows the window right below another one, or above everything with `HWND_TOPMOST`. Returns
    /// whether it can be seen.
    pub fn show(&mut self, below: HWND) -> bool {
        if !self.visible {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            self.visible = unsafe { SetWindowPos(self.window, below, 0, 0, 0, 0, flags) } != 0;
        }
        self.visible
    }

    pub fn hide(&mut self) {
        if std::mem::take(&mut self.visible) {
            unsafe { ShowWindow(self.window, SW_HIDE) };
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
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

    /// `changed` is the only part that is not in the window yet, if it has the rest of this picture in the same place.
    fn show_in(&self, window: HWND, area: Area, changed: Option<Area>) -> bool {
        let place = POINT { x: area.left, y: area.top };
        let size = SIZE { cx: self.size.0, cy: self.size.1 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let changed = changed.map(|Area { left, top, width, height }| RECT { left, top, right: left + width, bottom: top + height });
        let news = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &place,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &POINT { x: 0, y: 0 },
            pblend: &blend,
            // A part is of no use in a window that has got another size. Then this fails, and the next time it gets everything.
            dwFlags: if changed.is_some() { ULW_ALPHA | ULW_EX_NORESIZE } else { ULW_ALPHA },
            prcDirty: changed.as_ref().map_or(null(), |changed| changed),
            ..Default::default()
        };
        unsafe { UpdateLayeredWindowIndirect(window, &news) != 0 }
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
        let part = Area { left: 5, top: 6, width: 7, height: 8 };
        for (color, changed) in [(0xff102030, None), (0, Some(part)), (0xff102030, Some(Area { left: 0, top: 0, ..area }))] {
            assert_eq!(bitmap.pixels().len(), 30 * 40);
            bitmap.pixels().fill(color);
            assert!(bitmap.pixels().iter().all(|pixel| *pixel == color));
            assert!(bitmap.show_in(window, area, changed));
        }
        let mut place = unsafe { zeroed() };
        unsafe { GetWindowRect(window, &mut place) };
        assert_eq!((place.left, place.top, place.right, place.bottom), (10, 20, 40, 60));
        unsafe { DestroyWindow(window) };
        assert!(Bitmap::new((0, 40)).is_none());
    }

    #[test]
    fn a_window_that_is_not_as_expected_gets_everything_again() {
        let area = Area { left: 10, top: 20, width: 30, height: 40 };
        let part = Area { left: 5, top: 6, width: 7, height: 8 };
        let mut layered = Layered::new("Waystone Pricer test");
        assert!(layered.repaint(area, |_| Some(part)), "a new window gets everything, whatever is told");
        assert!(layered.repaint(area, |_| Some(part)));
        // Windows takes a part only for a window that still has its size, so this tells whether it was a part.
        let resize = |layered: &Layered| unsafe {
            SetWindowPos(layered.window, null_mut(), 0, 0, 50, 50, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        };
        resize(&layered);
        assert!(!layered.repaint(area, |_| Some(part)));
        assert!(layered.repaint(area, |_| Some(part)), "after a failure");
        resize(&layered);
        assert!(layered.repaint(Area { left: 50, ..area }, |_| Some(part)), "in another place");
        resize(&layered);
        assert!(layered.repaint(Area { height: 60, ..area }, |_| Some(part)), "in another size");
        unsafe { DestroyWindow(layered.window) };
    }
}
