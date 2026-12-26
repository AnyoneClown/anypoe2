//! The hotkeys: reading them from the settings, registering them while the game is active, and what each of
//! them does.

use super::Input;
use crate::experience::is_on_bar;
use crate::game::{cursor, game_area, game_is_active};
use crate::{open_url, panel};
use app::Shared;
use marks::Tip;
use settings::hotkey::Hotkey;
use settings::{Command, Settings};
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};

/// The hotkey of every command. `None` for one that cannot be used.
pub(super) fn read_hotkeys(settings: &Settings) -> [Option<Hotkey>; Command::ALL.len()] {
    Command::ALL.map(|command| Hotkey::parse(command.hotkey(settings)).ok())
}

/// `None`: nothing is wrong as far as is known. It is found out again only when the game is active.
pub(super) fn tell_hotkey_problem(shared: &Shared, problem: Option<String>) {
    let is_new = shared.lock().hotkey_problem != problem;
    if is_new {
        shared.lock().hotkey_problem = problem;
        shared.changed();
    }
}

impl Input {
    /// Outside the game the hotkeys are released, so that other programs can use them.
    pub(super) fn update_hotkeys(&mut self, active: bool) {
        if !active {
            return self.release_hotkeys();
        }
        let mut taken = Vec::new();
        for (id, hotkey) in self.options.hotkeys.iter().enumerate() {
            let Some(hotkey) = hotkey.filter(|_| !self.registered[id]) else { continue };
            let ok = unsafe { RegisterHotKey(null_mut(), id as i32, hotkey.modifiers | MOD_NOREPEAT, hotkey.key) != 0 };
            self.registered[id] = ok;
            if !ok {
                taken.push(hotkey.to_string());
            }
        }
        // A key that another program holds is tried again on every tick.
        let problem = (!taken.is_empty())
            .then(|| format!("Another program is using {}. Close it or choose another hotkey in the settings.", taken.join(" and ")));
        tell_hotkey_problem(&self.shared, problem);
        // Without this key nothing works, and in the game nothing would tell why.
        let main = Command::Add as usize;
        let is_useless = self.options.hotkeys[main].is_some() && !self.registered[main];
        if is_useless && !std::mem::replace(&mut self.warned_about_hotkey, true) {
            self.show_panel();
        }
    }

    pub(super) fn release_hotkeys(&mut self) {
        for (id, registered) in self.registered.iter_mut().enumerate() {
            if std::mem::take(registered) {
                unsafe { UnregisterHotKey(null_mut(), id as i32) };
            }
        }
    }

    pub(super) fn on_hotkey(&mut self, command: Command) {
        // The press may have been waiting in the queue while the player switched to another program.
        if !game_is_active() {
            return;
        }
        if command != Command::Add {
            self.end_sweep();
        }
        match command {
            Command::Add => match game_area().filter(|game| is_on_bar(*game, cursor())) {
                Some(game) => self.look_at_experience(game),
                None => self.copy_item(),
            },
            Command::Total => self.add_up_inventory(),
            Command::Toggle => {
                if panel::is_visible() {
                    if self.shared.lock().popup.is_some() {
                        self.shared.lock().close_popup();
                    }
                    panel::minimize();
                    self.tip.hide();
                    self.stop_looking();
                    self.dismissed = true;
                    self.prices.marks.set_hidden(true);
                    self.update_prices(true);
                } else {
                    self.show_panel();
                }
                self.shared.changed();
            }
            Command::Trade => {
                let url = {
                    let state = self.shared.lock();
                    let entry = state.in_popup().or(state.selected());
                    entry.and_then(|e| Some(e.result.as_ref()?.url.clone()))
                };
                match url {
                    Some(url) if open_url(&url) => {}
                    Some(_) => self.say("Could not open the browser", cursor()),
                    None => self.say("The selected item has no price yet", cursor()),
                }
            }
            Command::Clear => {
                self.close_popup();
                self.shared.lock().clear();
                self.shared.changed();
            }
            Command::Clock => self.switch_clock(),
        }
        self.prices.forget_keys(); // neither the hotkey nor Ctrl+C was meant for the inventory
    }

    /// Tells beside the cursor what the waystones and tablets in the inventory are worth together. It presses nothing in the
    /// game, so it knows only those that have been copied there.
    pub(super) fn add_up_inventory(&mut self) {
        self.stop_looking();
        self.adds_up = self.copying.is_waiting(); // the item copied last belongs to it too
        if self.adds_up {
            return;
        }
        let items = self.prices.marks.inventory();
        if !items.is_empty() {
            return self.show_tip(Tip::total(cursor(), items, Instant::now()));
        }
        let words = match self.options.hotkeys[Command::Add as usize] {
            _ if !self.options.price_marks => "Turn on the prices over the items first".into(),
            Some(key) => format!("Press {key} on the items in the inventory first"),
            None => "Nothing in the inventory has been priced".into(),
        };
        self.say(&words, cursor());
    }

    /// The popup of a rare item goes away, and the panel with it if it was hidden before.
    pub(super) fn close_popup(&mut self) {
        if self.shared.lock().popup.is_none() {
            return;
        }
        let is_alone = self.shared.lock().close_popup();
        if is_alone {
            panel::minimize();
        }
        self.shared.changed();
    }

    pub(super) fn show_panel(&mut self) {
        panel::show();
        self.follow_panel();
        self.update_prices(game_is_active());
    }

    /// The prices hidden together with the panel come back with it, whoever has shown it: the player may
    /// have used its button on the taskbar.
    pub(super) fn follow_panel(&mut self) {
        if panel::is_visible() {
            self.dismissed = false;
            if self.prices.marks.is_hidden() {
                self.prices.marks.set_hidden(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warning_about_a_hotkey_goes_away_again() {
        let shared = Shared::new(Settings::default());
        let revision = shared.revision();
        tell_hotkey_problem(&shared, None);
        assert_eq!(shared.revision(), revision, "nothing is different, so nothing is written");
        tell_hotkey_problem(&shared, Some("Another program is using Ctrl+Q.".into()));
        assert!(shared.lock().hotkey_problem.is_some() && shared.revision() != revision);
        tell_hotkey_problem(&shared, None);
        assert_eq!(shared.lock().hotkey_problem, None);
    }
}
