//! What the player can do with a key while the game is active.

use super::Settings;
use crate::hotkey::Hotkey;

/// A new one needs a field in [`Settings`] and a line in every `match` here, and the compiler asks for
/// them. Nobody asks for its place in `ALL`, but without it there is no such hotkey. What it does is written
/// in `on_hotkey` of `win`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Add,
    Total,
    Toggle,
    Clock,
    Click,
    Trade,
    Clear,
}

impl Command {
    /// In the order of the settings page.
    pub const ALL: [Self; 7] = [Self::Add, Self::Total, Self::Toggle, Self::Clock, Self::Click, Self::Trade, Self::Clear];

    /// The title and the hint on the settings page.
    pub fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Add => ("Add an item", "Prices the waystone, tablet, boss key or stack of currency under the cursor, or all you move it over while you hold the key. On a rare or unique item it asks what a similar one must have. On the experience bar it tells how much you have gained"),
            Self::Total => ("Total of the inventory", "What the waystones and tablets you have priced in it are worth together"),
            Self::Toggle => ("Show or hide the panel", "Together with the prices over the items"),
            Self::Clock => ("Clock of the map", "Puts it where the cursor is, or takes it away"),
            Self::Click => ("Click while it is held", "To use a currency on many items: right-click it, hold Shift and this key, and move over the items. It clicks only over the inventory, the stash and the shop"),
            Self::Trade => ("Open the search on trade", "For the item selected in the list"),
            Self::Clear => ("Clear the list", "It can be undone for a few seconds"),
        }
    }

    /// The program is of no use without these, so they always have a hotkey. The others may have none.
    pub fn is_needed(self) -> bool {
        matches!(self, Self::Add | Self::Toggle)
    }

    /// What the player has chosen for this command, if it can have that. The error is a sentence for the settings page.
    pub fn read(self, text: &str) -> Result<Hotkey, &'static str> {
        match self {
            Self::Click => Hotkey::parse_for_clicks(text),
            _ => Hotkey::parse(text),
        }
    }

    pub fn hotkey(self, settings: &Settings) -> &String {
        match self {
            Self::Add => &settings.hotkey_add,
            Self::Total => &settings.hotkey_total,
            Self::Toggle => &settings.hotkey_toggle,
            Self::Clock => &settings.hotkey_clock,
            Self::Click => &settings.hotkey_click,
            Self::Trade => &settings.hotkey_trade,
            Self::Clear => &settings.hotkey_clear,
        }
    }

    pub fn hotkey_mut(self, settings: &mut Settings) -> &mut String {
        match self {
            Self::Add => &mut settings.hotkey_add,
            Self::Total => &mut settings.hotkey_total,
            Self::Toggle => &mut settings.hotkey_toggle,
            Self::Clock => &mut settings.hotkey_clock,
            Self::Click => &mut settings.hotkey_click,
            Self::Trade => &mut settings.hotkey_trade,
            Self::Clear => &mut settings.hotkey_clear,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_a_hotkey_of_its_own() {
        let mut settings = Settings::default();
        for (number, command) in Command::ALL.into_iter().enumerate() {
            assert_eq!(command as usize, number, "Windows knows it by this number");
            let key = command.hotkey(&settings);
            assert!(command.read(key).is_ok() || key.is_empty() && !command.is_needed(), "{command:?}");
            *command.hotkey_mut(&mut settings) = format!("F{}", number + 5);
        }
        for (number, command) in Command::ALL.into_iter().enumerate() {
            assert_eq!(*command.hotkey(&settings), format!("F{}", number + 5));
        }
    }
}
