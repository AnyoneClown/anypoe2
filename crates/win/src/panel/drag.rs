//! Moving the panel with the mouse.
//!
//! The usual way, asking the system to move the window, only works for a window with the focus.

use super::place::{panel_width, settle};
use super::{look, panel, place, window_rect};
use crate::game::{client_rect, cursor, find_game};
use std::sync::{Mutex, MutexGuard};
use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};

/// A shorter mouse movement is a click, not a move.
const DRAG_THRESHOLD: i32 = 8;

pub(super) struct Drag {
    /// Where the window and the cursor were at the beginning.
    window: [i32; 2],
    cursor: (i32, i32),
    /// The cursor has gone far enough at least once.
    moved: bool,
}

static DRAG: Mutex<Option<Drag>> = Mutex::new(None);

pub(super) fn dragging() -> MutexGuard<'static, Option<Drag>> {
    DRAG.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn begin_drag() {
    let rect = window_rect();
    *dragging() = Some(Drag { window: [rect.left, rect.top], cursor: cursor(), moved: false });
}

/// Moves the panel with the cursor. Returns `false` when it is not being moved any more, because it has
/// been hidden.
pub(crate) fn drag() -> bool {
    if let Some([x, y]) = dragged_to() {
        unsafe { SetWindowPos(panel(), std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }
    dragging().is_some()
}

/// Puts the panel in its new place, if it was really moved, and returns what to remember in the settings.
/// Without the game it just stays there, and later the game finds it at that place.
pub(crate) fn end_drag() -> Option<Option<[i32; 2]>> {
    let game = find_game().and_then(client_rect);
    let look = dragged_to().map(|dropped| {
        let mut look = look();
        look.free_position = match &game {
            Some(game) => settle(game, panel_width(*look), dropped),
            None => Some(dropped),
        };
        *look
    });
    *dragging() = None; // from now on it is held in the place that has just been written down
    let look = look?;
    if let Some(game) = game {
        place(&game, look, SWP_NOACTIVATE | SWP_NOZORDER);
    }
    Some(look.free_position)
}

fn dragged_to() -> Option<[i32; 2]> {
    let mut guard = dragging();
    let start = guard.as_mut()?;
    let (now, before) = (cursor(), start.cursor);
    let (dx, dy) = (now.0 - before.0, now.1 - before.1);
    start.moved |= dx.abs().max(dy.abs()) >= DRAG_THRESHOLD;
    start.moved.then_some([start.window[0] + dx, start.window[1] + dy])
}
