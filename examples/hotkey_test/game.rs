//! The window that takes the place of the game, and the keys and clicks that are sent to it.

use app::Desktop;
use settings::hotkey::{Hotkey, ALT, CTRL, SHIFT};
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use win::Windows;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Keys that are down now. Released even if a check panics, or the whole system would think that
/// Ctrl is still held.
#[derive(Default)]
struct Held(Vec<u16>);

impl Held {
    unsafe fn press(&mut self, vk: u16) {
        send_key(vk, 0);
        self.0.push(vk);
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        for vk in self.0.drain(..).rev() {
            unsafe { send_key(vk, KEYEVENTF_KEYUP) };
        }
    }
}

unsafe fn send_key(vk: u16, flags: u32) {
    let mut input: INPUT = zeroed();
    input.r#type = INPUT_KEYBOARD;
    input.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    SendInput(1, &input, size_of::<INPUT>() as i32);
}

pub(super) struct Game {
    pub(super) hwnd: HWND,
    pub(super) item: String,
    pub(super) copies: u32,
    /// Ctrl+C that arrived together with other modifiers.
    pub(super) dirty_copies: u32,
}

impl Game {
    /// Answers the messages of the window for this long.
    pub(super) unsafe fn run(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && msg.wParam == b'C' as usize && GetKeyState(VK_CONTROL as i32) < 0 {
                    let clean = GetKeyState(VK_SHIFT as i32) >= 0 && GetKeyState(VK_MENU as i32) >= 0;
                    self.dirty_copies += !clean as u32;
                    self.copies += 1;
                    Windows.copy(&self.item);
                }
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub(super) unsafe fn is_active(&self) -> bool {
        GetForegroundWindow() == self.hwnd
    }

    pub(super) unsafe fn tap(&mut self, vk: u16) {
        self.press(Hotkey { modifiers: 0, key: vk as u32 });
    }

    /// Clicks only if the click is going to reach the test window.
    pub(super) unsafe fn click(&mut self, at: POINT) -> bool {
        self.click_and_go(at, at)
    }

    /// The mouse goes on as soon as the button is down, like that of somebody who is in a hurry.
    pub(super) unsafe fn click_and_go(&mut self, at: POINT, next: POINT) -> bool {
        self.mouse(at, &[(MOUSEEVENTF_LEFTDOWN, 0), (MOUSEEVENTF_LEFTUP, 0)], next)
    }

    pub(super) unsafe fn wheel(&mut self, at: POINT) -> bool {
        self.mouse(at, &[(MOUSEEVENTF_WHEEL, WHEEL_DELTA)], at)
    }

    unsafe fn mouse(&mut self, at: POINT, events: &[(MOUSE_EVENT_FLAGS, u32)], next: POINT) -> bool {
        SetCursorPos(at.x, at.y);
        self.run(60);
        let mut cursor = at;
        GetCursorPos(&mut cursor);
        if !self.is_active() || WindowFromPoint(cursor) != self.hwnd {
            return false;
        }
        // From here to the end, or a button would stay pressed.
        for (flags, data) in events {
            let mut input: INPUT = zeroed();
            input.r#type = INPUT_MOUSE;
            (input.Anonymous.mi.dwFlags, input.Anonymous.mi.mouseData) = (*flags, *data);
            SendInput(1, &input, size_of::<INPUT>() as i32);
            SetCursorPos(next.x, next.y);
            self.run(60);
        }
        true
    }

    /// Holds the keys while the cursor goes from one point to the next, and stays at each for this long.
    pub(super) unsafe fn hold(&mut self, hotkey: Hotkey, points: &[POINT], ms: u64) {
        assert!(self.is_active(), "the test window lost the focus, so no more keys are sent");
        let mut held = Held::default();
        SetCursorPos(points[0].x, points[0].y);
        held.press(VK_CONTROL);
        self.run(30);
        held.press(hotkey.key as u16);
        self.run(200);
        for point in &points[1..] {
            SetCursorPos(point.x, point.y);
            self.run(ms);
        }
        drop(held);
        self.run(200);
    }

    /// Presses the keys one after another and releases them in the opposite order, like a person.
    pub(super) unsafe fn press(&mut self, hotkey: Hotkey) {
        let modifiers = [(CTRL, VK_CONTROL), (ALT, VK_LMENU), (SHIFT, VK_LSHIFT)];
        let mut keys: Vec<u16> = modifiers.iter().filter(|(flag, _)| hotkey.modifiers & flag != 0).map(|(_, vk)| *vk).collect();
        keys.push(hotkey.key as u16);
        let mut held = Held::default();
        for vk in keys {
            assert!(self.is_active(), "the test window lost the focus, so no more keys are sent");
            held.press(vk);
            self.run(30);
        }
        self.run(90);
        while let Some(vk) = held.0.pop() {
            send_key(vk, KEYEVENTF_KEYUP);
            self.run(30);
        }
        self.run(90);
    }
}
