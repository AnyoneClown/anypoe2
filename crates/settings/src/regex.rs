//! The texts for the search field of the stash that the player keeps. What is in them concerns only the game.

use serde::{Deserialize, Serialize};

/// The game takes no more letters than this in the search field.
pub const LONGEST_REGEX: usize = 250;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRegex {
    /// Empty if the player has not given it one.
    pub name: String,
    pub text: String,
}

impl SavedRegex {
    /// As it is kept, or `None` without a text. The field of the game has a single line, and what is copied from a page often
    /// ends with another one.
    pub fn new(name: &str, text: &str) -> Option<Self> {
        let on_one_line = |text: &str| text.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
        let (name, text) = (on_one_line(name), on_one_line(text));
        (!text.is_empty()).then_some(Self { name, text })
    }

    /// What it is called in the list.
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            &self.text
        } else {
            &self.name
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    #[test]
    fn a_text_is_kept_on_one_line() {
        let regex = SavedRegex::new(" Safe \n", "\r\n\"!mage p|imum p\"\r\n \"tier 15\"\r\n").unwrap();
        assert_eq!((regex.name.as_str(), regex.text.as_str()), ("Safe", r#""!mage p|imum p" "tier 15""#));
        assert_eq!(SavedRegex::new("Safe", " \r\n "), None, "there is nothing to copy");
        // Spaces inside belong to it.
        assert_eq!(SavedRegex::new("", r#""a  b" c"#).unwrap().title(), r#""a  b" c"#);
    }

    #[test]
    fn a_saved_regex_changes_no_price() {
        let mut settings = Settings::default();
        settings.regexes.extend(SavedRegex::new("Safe", r#""!mage p""#));
        assert!(settings.searches_like(&Settings::default()));
    }
}
