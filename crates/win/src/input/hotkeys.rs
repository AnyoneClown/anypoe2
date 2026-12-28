//! The hotkeys: reading them from the settings, registering them while the game is active, and what each of
//! them does.

use super::{Input, HOTKEY_SHIFT_CLICK};
use crate::experience::is_on_bar;
use crate::game::{cursor, game_area, game_is_active};
use crate::{open_url, panel};
use app::Shared;
use marks::Tip;
use settings::hotkey::{Hotkey, SHIFT};
use settings::{Command, Settings};
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};

/// The hotkey of every command. `None` for one that cannot be used.
pub(super) fn read_hotkeys(settings: &Settings) -> [Option<Hotkey>; Command::ALL.len()] {
    Command::ALL.map(|command| command.read(command.hotkey(settings)).ok())
}

/// What Windows is asked for, with the number it reports each of them by. It reports a hotkey only with exactly its own
/// modifiers, and the player holds Shift to use one currency on many items. So the key that clicks is there with Shift too,
/// unless another command has that one.
fn wanted(hotkeys: &[Option<Hotkey>; Command::ALL.len()]) -> Vec<(usize, Hotkey)> {
    let with_shift = hotkeys[Command::Click as usize].map(|hotkey| Hotkey { modifiers: hotkey.modifiers | SHIFT, ..hotkey });
    let with_shift = with_shift.filter(|hotkey| !hotkeys.contains(&Some(*hotkey)));
    let own = hotkeys.iter().copied().enumerate();
    own.chain([(HOTKEY_SHIFT_CLICK, with_shift)]).filter_map(|(id, hotkey)| Some((id, hotkey?))).collect()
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
        for (id, hotkey) in wanted(&self.options.hotkeys) {
            if self.registered.contains(&id) {
                continue;
            }
            if unsafe { RegisterHotKey(null_mut(), id as i32, hotkey.modifiers | MOD_NOREPEAT, hotkey.key) != 0 } {
                self.registered.push(id);
            } else {
                taken.push(hotkey.to_string());
            }
        }
        // A key that another program holds is tried again on every tick.
        let problem = (!taken.is_empty())
            .then(|| format!("Another program is using {}. Close it or choose another hotkey in the settings.", taken.join(" and ")));
        tell_hotkey_problem(&self.shared, problem);
        // Without this key nothing works, and in the game nothing would tell why.
        let main = Command::Add as usize;
        let is_useless = self.options.hotkeys[main].is_some() && !self.registered.contains(&main);
        if is_useless && !std::mem::replace(&mut self.warned_about_hotkey, true) {
            self.show_panel();
        }
    }

    pub(super) fn release_hotkeys(&mut self) {
        for id in self.registered.drain(..) {
            unsafe { UnregisterHotKey(null_mut(), id as i32) };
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
        // Copying releases Shift in the game, and the next click would pick the item up.
        if command != Command::Click {
            self.end_clicks();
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
            Command::Click => self.begin_clicks(),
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
    fn the_key_that_clicks_is_heard_with_shift_too() {
        let ids = |click: &str, clear: &str| {
            let settings = Settings { hotkey_click: click.into(), hotkey_clear: clear.into(), ..Default::default() };
            let all = wanted(&read_hotkeys(&settings));
            let named = |name: &str| all.iter().filter(|(_, hotkey)| hotkey.to_string() == name).map(|(id, _)| *id).collect::<Vec<_>>();
            (named("F6"), named("Shift+F6"))
        };
        let (click, clear) = (Command::Click as usize, Command::Clear as usize);
        assert_eq!(ids("", ""), (vec![], vec![]));
        assert_eq!(ids("F6", ""), (vec![click], vec![HOTKEY_SHIFT_CLICK]));
        assert_eq!(ids("F6", "Shift+F6"), (vec![click], vec![clear]), "the player has chosen it for something else");
        assert_eq!(ids("Shift+F6", ""), (vec![], vec![click]), "it is not asked for twice");
    }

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
