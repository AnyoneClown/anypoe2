//! Reading and writing text on the clipboard.

use super::wide;
use std::ptr::null_mut;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;
/// Password managers mark what they copy with these, so that it is not stored anywhere.
const PRIVATE_FORMATS: [&str; 2] = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];

struct Opened;

impl Opened {
    /// Another program may be holding the clipboard, so this keeps trying for a while.
    fn new(patience: Duration) -> Option<Self> {
        let deadline = Instant::now() + patience;
        while unsafe { OpenClipboard(null_mut()) } == 0 {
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
pub fn read(patience: Duration) -> Option<String> {
    let _opened = Opened::new(patience)?;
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

/// Returns whether the text is on the clipboard now.
pub fn write(text: &str) -> bool {
    let data = wide(text);
    let Some(_opened) = Opened::new(Duration::from_millis(100)) else { return false };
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
pub fn read_unless_private() -> Option<String> {
    let is_private =
        PRIVATE_FORMATS.iter().any(|name| unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(wide(name).as_ptr())) != 0 });
    if is_private {
        return None;
    }
    read(Duration::from_millis(50)).filter(|text| !text.is_empty())
}

/// Grows with every change of the clipboard.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
