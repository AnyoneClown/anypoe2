//! Reading and writing text on the clipboard.

use super::wide;
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};

const CF_UNICODETEXT: u32 = 13;
/// Password managers mark what they copy with these, so that it is not stored anywhere.
const PRIVATE_FORMATS: [&str; 2] = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];

struct Opened;

impl Opened {
    /// Another program may be holding the clipboard, so this keeps trying for a while.
    ///
    /// `window` is any window of this program. Two programs that open the clipboard without one are not kept
    /// apart by Windows: the second one takes it away, and the first one reads nothing.
    fn new(window: HWND, patience: Duration) -> Option<Self> {
        app::must_be_unlocked();
        let deadline = Instant::now() + patience;
        while unsafe { OpenClipboard(window) } == 0 {
            if Instant::now() >= deadline {
                return None;
            }
            sleep(Duration::from_millis(10));
        }
        Some(Self)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// `None` when the clipboard is busy; an empty string when there is no text on it.
pub fn read(window: HWND, patience: Duration) -> Option<String> {
    let _opened = Opened::new(window, patience)?;
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT);
        let data = if handle.is_null() { null_mut() } else { GlobalLock(handle) as *const u16 as *mut u16 };
        if data.is_null() {
            return Some(String::new());
        }
        let units = std::slice::from_raw_parts(data, GlobalSize(handle) / 2);
        let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..end]);
        GlobalUnlock(handle);
        Some(text)
    }
}

/// The window a text is written with. The clipboard belongs to it, and whoever empties the clipboard next, which
/// is usually the game, waits for the thread of its owner. So this one is gone before anybody can ask.
struct Writer(HWND);

impl Writer {
    fn new() -> Self {
        let class = wide("STATIC");
        Self(unsafe { CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null()) })
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

/// Returns whether the text is on the clipboard now.
pub fn write(text: &str) -> bool {
    let data = wide(text);
    let writer = Writer::new();
    let Some(_opened) = Opened::new(writer.0, Duration::from_millis(100)) else { return false };
    unsafe {
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if memory.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(memory) as *mut u16, data.len());
        GlobalUnlock(memory);
        // From here on the memory belongs to Windows.
        !SetClipboardData(CF_UNICODETEXT, memory).is_null()
    }
}

/// The text to put back later. Nothing when it is private: written back without its mark, a
/// password would end up in the clipboard history.
fn read_unless_private(window: HWND) -> Option<String> {
    let is_private =
        PRIVATE_FORMATS.iter().any(|name| unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(wide(name).as_ptr())) != 0 });
    if is_private {
        return None;
    }
    read(window, Duration::from_millis(50)).filter(|text| !text.is_empty())
}

/// Grows with every change of the clipboard.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// What was on the clipboard before an item was copied, if the player wants it back.
#[derive(Default)]
pub struct KeptText {
    text: Option<String>,
    is_lost: bool,
    /// The change of the clipboard made by [`Self::give_back`].
    own_change: u32,
}

impl KeptText {
    pub fn keep(&mut self, window: HWND, wanted: bool) {
        (self.text, self.is_lost) = (wanted.then(|| read_unless_private(window)).flatten(), false);
    }

    /// Something else is on the clipboard now.
    pub fn lose(&mut self) {
        self.is_lost = true;
    }

    /// Whether this program itself has made the last change of the clipboard.
    pub fn is_back(&self) -> bool {
        sequence() == self.own_change
    }

    pub fn give_back(&mut self, is_worth_it: impl FnOnce(&str) -> bool) {
        let Some(text) = self.text.take().filter(|text| self.is_lost && is_worth_it(text)) else { return };
        if write(&text) {
            self.own_change = sequence();
        }
    }
}
