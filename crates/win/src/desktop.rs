//! Carries out what the panel asks the system for.

use super::{clipboard, input, open_url, panel};
use app::Desktop;
use settings::Settings;
use std::path::Path;
use std::time::Duration;

/// Does what the panel asks for.
pub struct Windows;

impl Desktop for Windows {
    fn show(&self) {
        panel::show();
    }

    fn hide(&self) {
        panel::hide();
    }

    fn is_hidden(&self) -> bool {
        !panel::is_visible()
    }

    fn begin_drag(&self) {
        panel::drag::begin_drag();
    }

    fn drag(&self) -> bool {
        panel::drag::drag()
    }

    fn end_drag(&self) -> Option<Option<[i32; 2]>> {
        panel::drag::end_drag()
    }

    fn open_url(&self, url: &str) -> bool {
        open_url(url)
    }

    fn copy(&self, text: &str) -> bool {
        clipboard::write(text)
    }

    fn start_setup(&self, setup: &Path) -> bool {
        update::start(setup).is_ok()
    }

    fn copied(&self, patience: Duration) -> Option<String> {
        clipboard::read(panel::panel(), patience)
    }

    fn apply_settings(&self, settings: &Settings) {
        panel::apply_settings(settings);
    }

    fn set_editing(&self, editing: bool) {
        panel::set_editing(editing);
    }

    fn settings_changed(&self) {
        input::settings_changed();
    }
}
