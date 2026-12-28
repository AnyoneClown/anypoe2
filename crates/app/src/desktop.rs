//! What the panel asks the system for.

use settings::Settings;
use std::path::Path;
use std::time::Duration;

/// `win` does all of this. Without it, as in the tests and in the pictures of the panel, nothing happens.
///
/// None of these may be called while the state is locked; see `win`.
pub trait Desktop {
    /// Shows the panel, and the game keeps the focus.
    fn show(&self) {}
    fn hide(&self) {}
    /// Nobody can see the panel. It is still drawn after every change, so its picture is there as soon as it is shown.
    fn is_hidden(&self) -> bool {
        false
    }
    fn begin_drag(&self) {}
    /// Moves the panel with the cursor. `false` when it is not being moved any more, because it has been
    /// hidden.
    fn drag(&self) -> bool {
        false
    }
    /// Leaves the panel where it is and returns its place for the settings, if it was really moved.
    fn end_drag(&self) -> Option<Option<[i32; 2]>> {
        None
    }
    /// Returns whether the browser could be started.
    fn open_url(&self, _: &str) -> bool {
        false
    }
    /// Returns whether the text is on the clipboard now.
    fn copy(&self, _: &str) -> bool {
        false
    }
    /// Starts the setup of a newer version, which waits until this program is closed. Returns whether it has started.
    fn start_setup(&self, _: &Path) -> bool {
        false
    }
    /// The text on the clipboard. `None` when another program has been holding it for all this time.
    fn copied(&self, _patience: Duration) -> Option<String> {
        None
    }
    /// Gives the window the look and the place these settings ask for.
    fn apply_settings(&self, _: &Settings) {}
    /// The settings or a form are open: the panel takes the keyboard and stays where it is.
    fn set_editing(&self, _: bool) {}
    /// The settings in the state are new, and the hotkeys may be too.
    fn settings_changed(&self) {}
}

impl Desktop for () {}
