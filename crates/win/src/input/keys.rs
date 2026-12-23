//! Pressing Ctrl+C in the game.

use std::thread::sleep;
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// One Ctrl+C. The other modifiers of the hotkey are released, so that the game sees exactly this.
pub(super) unsafe fn press_copy() {
    let held = |vk: VIRTUAL_KEY| GetAsyncKeyState(vk as i32) < 0;
    let ctrl_held = held(VK_CONTROL);
    let mut down: Vec<INPUT> =
        [VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU].into_iter().filter(|vk| held(*vk)).map(|vk| key(vk, true)).collect();
    if !ctrl_held {
        down.push(key(VK_CONTROL, false));
    }
    down.push(key(b'C' as u16, false));
    send(&down);

    // Without a pause the game sometimes misses the release.
    sleep(Duration::from_millis(15));
    let mut up = vec![key(b'C' as u16, true)];
    if !ctrl_held {
        up.push(key(VK_CONTROL, true));
    }
    send(&up);
}

unsafe fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    // The right Alt has the scan code of the left one with an extra flag.
    let extended = if vk == VK_RMENU { KEYEVENTF_EXTENDEDKEY } else { 0 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16,
                dwFlags: extended | if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

unsafe fn send(inputs: &[INPUT]) {
    SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
}
