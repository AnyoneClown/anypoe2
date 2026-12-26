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
/// These hold a number that tells whether Windows may keep the text or send it to other devices, and 0 means no.
const PERMISSIONS: [&str; 2] = ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];

struct Opened;

impl Opened {
    /// Another program may be holding the clipboard, so this keeps trying for a while.
    ///
    /// `window` is any window of this program. Two programs that open the clipboard without one are not kept
    /// apart by Windows: the second one takes it away, and the first one reads nothing.
    fn new(window: HWND, patience: Duration) -> Option<Self> {
        app::must_be_unlocked();
        let deadline = Instant::now() + patience;
        let mut pauses = [1, 2, 4].into_iter(); // most programs are done with it at once
        while unsafe { OpenClipboard(window) } == 0 {
            if Instant::now() >= deadline {
                return None;
            }
            sleep(Duration::from_millis(pauses.next().unwrap_or(10)));
        }
        Some(Self)
    }

    /// Everything that is there in this format, or nothing.
    fn data<T: Copy>(&self, format: u32) -> Vec<T> {
        unsafe {
            let handle = GetClipboardData(format);
            let data: *const T = if handle.is_null() { null() } else { GlobalLock(handle).cast() };
            if data.is_null() {
                return Vec::new();
            }
            let all = std::slice::from_raw_parts(data, GlobalSize(handle) / size_of::<T>()).to_vec();
            GlobalUnlock(handle);
            all
        }
    }

    fn text(&self) -> String {
        let units: Vec<u16> = self.data(CF_UNICODETEXT);
        let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// `None` when the clipboard is busy; an empty string when there is no text on it.
pub fn read(window: HWND, patience: Duration) -> Option<String> {
    Some(Opened::new(window, patience)?.text())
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
    let opened = Opened::new(window, Duration::from_millis(50))?;
    let format = |name: &str| unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) };
    let is_private = PRIVATE_FORMATS.iter().any(|name| unsafe { IsClipboardFormatAvailable(format(name)) != 0 })
        || PERMISSIONS.iter().any(|name| opened.data::<u32>(format(name)).first() == Some(&0));
    (!is_private).then(|| opened.text()).filter(|text| !text.is_empty())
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

    /// The text stays known until [`Self::forget`], because a late answer of the game may take its place once more.
    pub fn give_back(&mut self, is_worth_it: impl FnOnce(&str) -> bool) {
        let Some(text) = self.missing(is_worth_it) else { return };
        if write(text) {
            self.own_change = sequence();
        }
        self.is_lost = false; // if the clipboard is busy now, another try would only hold up the hotkeys
    }

    fn missing(&self, is_worth_it: impl FnOnce(&str) -> bool) -> Option<&str> {
        self.text.as_deref().filter(|text| self.is_lost && is_worth_it(text))
    }

    pub fn forget(&mut self) {
        self.text = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_is_missing_after_every_item() {
        let mut kept = KeptText { text: Some("a text".into()), ..KeptText::default() };
        assert_eq!(kept.missing(|_| true), None, "it is still there");
        for _ in 0..2 {
            kept.lose();
            assert_eq!((kept.missing(|_| true), kept.missing(|_| false)), (Some("a text"), None));
            kept.is_lost = false; // it was given back
            assert_eq!(kept.missing(|_| true), None);
        }
        kept.lose();
        kept.forget();
        assert_eq!(kept.missing(|_| true), None);
    }

    /// It empties the clipboard: `cargo test -p win -- --ignored stored`.
    #[test]
    #[ignore = "changes the clipboard"]
    fn text_that_may_not_be_stored_is_not_kept() {
        let writer = Writer::new();
        let kept = |name: &str, number: u32| {
            assert!(write("a text"));
            unsafe {
                let _opened = Opened::new(writer.0, Duration::from_secs(1)).unwrap();
                let memory = GlobalAlloc(GMEM_MOVEABLE, 4);
                *(GlobalLock(memory) as *mut u32) = number;
                GlobalUnlock(memory);
                assert!(!SetClipboardData(RegisterClipboardFormatW(wide(name).as_ptr()), memory).is_null());
            }
            read_unless_private(writer.0)
        };
        for name in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
            assert_eq!(kept(name, 0), None, "{name}");
            assert_eq!(kept(name, 1).as_deref(), Some("a text"), "{name}");
        }
        assert_eq!(kept(PRIVATE_FORMATS[0], 1), None);
        assert_eq!(kept("HTML Format", 0).as_deref(), Some("a text"), "it says nothing about this");
        assert!(write(""));
    }
}
