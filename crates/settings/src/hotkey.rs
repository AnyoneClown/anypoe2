//! Hotkeys as the user writes them: `Ctrl+Shift+Q`, `F4`.

use std::fmt;

/// A key with its modifiers, in the numbers Windows uses for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
const F1: u32 = 0x70;
const F24: u32 = 0x87;

/// Combinations that would be taken away from the game.
const RESERVED: [(u32, char, &str); 5] = [
    (CTRL, 'V', "Ctrl+V pastes text in the game"),
    (CTRL, 'X', "Ctrl+X cuts text in the game"),
    (CTRL, 'A', "Ctrl+A selects text in the game"),
    (CTRL, 'F', "Ctrl+F searches the stash"),
    (CTRL, 'Z', "Ctrl+Z undoes typing in the game"),
];

/// The number of a letter, a digit or F1–F24 written in capitals.
fn key_code(name: &str) -> Option<u32> {
    match name.as_bytes() {
        [c] if c.is_ascii_uppercase() || c.is_ascii_digit() => Some(*c as u32),
        _ => name.strip_prefix('F')?.parse::<u32>().ok().filter(|n| (1..=24).contains(n)).map(|n| F1 + n - 1),
    }
}

impl Hotkey {
    /// The error is a sentence for the settings page.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        Self::read(text)?.checked()
    }

    /// The same for the key that clicks for as long as it is held. The game sees which modifiers are down at a click, and
    /// one with Ctrl sends the item to the stash.
    pub fn parse_for_clicks(text: &str) -> Result<Self, &'static str> {
        let fits = |hotkey: &Self| (F1..=F24).contains(&hotkey.key) && hotkey.modifiers & !SHIFT == 0;
        match Self::read(text).ok().filter(fits) {
            None => Err("Use F1–F24, alone or with Shift: Ctrl and Alt change what a click does"),
            Some(hotkey) if hotkey.key == F1 + 11 => Err("Windows keeps F12 for debuggers"),
            Some(hotkey) => Ok(hotkey),
        }
    }

    fn read(text: &str) -> Result<Self, &'static str> {
        let mut modifiers = 0;
        let mut key = None;
        for part in text.split('+').map(|p| p.trim().to_uppercase()) {
            let found = match part.as_str() {
                "CTRL" => {
                    modifiers |= CTRL;
                    continue;
                }
                "SHIFT" => {
                    modifiers |= SHIFT;
                    continue;
                }
                "ALT" => {
                    modifiers |= ALT;
                    continue;
                }
                p => key_code(p).ok_or("Use a letter, a digit or F1–F24")?,
            };
            if key.replace(found).is_some() {
                return Err("Use only one key besides Ctrl, Alt and Shift");
            }
        }
        Ok(Self { modifiers, key: key.ok_or("Add a letter, a digit or F1–F24")? })
    }

    pub fn checked(self) -> Result<Self, &'static str> {
        let Self { modifiers, key } = self;
        let is_function_key = (F1..=F24).contains(&key);
        if !is_function_key && modifiers & !SHIFT == 0 {
            return Err("Add Ctrl or Alt, or the key will stop working in the game");
        }
        if modifiers == ALT && key == F1 + 3 {
            return Err("Alt+F4 closes the game");
        }
        if modifiers == 0 && key == F1 + 11 {
            return Err("Windows keeps F12 for debuggers");
        }
        // With Shift or Alt released first, holding the hotkey would repeat a real Ctrl+C in the game.
        if key == 'C' as u32 {
            return Err("C is the key that items are copied with");
        }
        match RESERVED.iter().find(|(m, k, _)| (*m, *k as u32) == (modifiers, key)) {
            Some((_, _, reason)) => Err(reason),
            None => Ok(self),
        }
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (modifier, name) in [(CTRL, "Ctrl+"), (ALT, "Alt+"), (SHIFT, "Shift+")] {
            if self.modifiers & modifier != 0 {
                f.write_str(name)?;
            }
        }
        match self.key {
            key @ F1..=F24 => write!(f, "F{}", key - F1 + 1),
            key => write!(f, "{}", char::from_u32(key).unwrap_or('?')),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_are_parsed_and_written_back() {
        for (text, modifiers, key) in
            [("Ctrl+Q", CTRL, 'Q' as u32), ("F5", 0, 0x74), ("Ctrl+Alt+Shift+7", CTRL | ALT | SHIFT, '7' as u32), ("Alt+F12", ALT, 0x7b)]
        {
            let hotkey = Hotkey::parse(text).unwrap();
            assert_eq!(hotkey, Hotkey { modifiers, key });
            assert_eq!(hotkey.to_string(), text);
        }
        assert_eq!(Hotkey::parse(" ctrl + shift + q "), Hotkey::parse("Ctrl+Shift+Q"));
    }

    #[test]
    fn keys_the_game_needs_are_not_taken() {
        for bad in ["", "Q", "Shift+Q", "Ctrl", "Ctrl+C", "Ctrl+Shift+C", "ctrl+f", "Ctrl+Q+W", "Ctrl+F25", "Ctrl+É", "Alt+F4", "F12"] {
            assert!(Hotkey::parse(bad).is_err(), "{bad}");
        }
        assert!(Hotkey::parse("Ctrl+Shift+F").is_ok());
    }

    #[test]
    fn the_key_that_clicks_changes_nothing_about_a_click() {
        for good in ["F1", "F6", "F24", "Shift+F6"] {
            assert_eq!(Hotkey::parse_for_clicks(good), Hotkey::parse(good), "{good}");
        }
        for bad in ["", "Q", "Shift+Q", "Ctrl+Q", "Ctrl+F6", "Alt+F6", "Ctrl+Shift+F6", "F12", "Shift+F12", "Space"] {
            assert!(Hotkey::parse_for_clicks(bad).is_err(), "{bad}");
        }
    }
}
