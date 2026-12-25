//! The texts for the search field of the stash that the player keeps. What is in them concerns only the game.

use serde::{Deserialize, Serialize};

/// The game takes no more letters than this in the search field.
pub const LONGEST_REGEX: usize = 250;
/// Whatever is much longer than that was copied for something else.
const LONGEST_PASTED: usize = 4 * LONGEST_REGEX;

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

    /// The text on the clipboard, if it can be one. Mostly there is something else from this program or from the game: a note
    /// with a price, which begins with a tilde, or an item, whose parts are divided by lines of dashes.
    pub fn pasted(text: &str) -> Option<Self> {
        let is_item = text.lines().any(|line| line.starts_with("--------"));
        let is_other = is_item || text.trim_start().starts_with('~') || text.chars().nth(LONGEST_PASTED).is_some();
        Self::new("", text).filter(|_| !is_other)
    }
}

/// One of the conditions of a search. Whatever is found meets all of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Term<'a> {
    /// It has none of these, and otherwise at least one.
    pub is_without: bool,
    pub any_of: Vec<&'a str>,
}

/// The conditions in the text of a search. `None` when it is not certain how the game reads it.
pub fn terms(text: &str) -> Option<Vec<Term<'_>>> {
    let mut terms = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        // Words without quotes are conditions of their own.
        let (term, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len())),
        };
        let what = term.strip_prefix('!').unwrap_or(term);
        if what.starts_with('!') || what.contains('"') || !(after.is_empty() || after.starts_with(char::is_whitespace)) {
            return None;
        }
        terms.push(Term { is_without: what.len() < term.len(), any_of: alternatives(what)? });
        rest = after.trim_start();
    }
    Some(terms)
}

/// Splits it at every `|` that is not in brackets. `None` when a bracket is missing, or one of the alternatives is empty.
fn alternatives(text: &str) -> Option<Vec<&str>> {
    let mut all = Vec::new();
    let (mut start, mut depth, mut is_in_set, mut is_escaped) = (0, 0_usize, false, false);
    for (at, letter) in text.char_indices() {
        match letter {
            _ if std::mem::take(&mut is_escaped) => {}
            '\\' => is_escaped = true,
            ']' if is_in_set => is_in_set = false,
            _ if is_in_set => {}
            '[' => is_in_set = true,
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            '|' if depth == 0 => {
                all.push(text[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    all.push(text[start..].trim());
    (depth == 0 && !is_in_set && !is_escaped && all.iter().all(|one| !one.is_empty())).then_some(all)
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
        assert_eq!(SavedRegex::new("", r#""a  b" c"#).unwrap().text, r#""a  b" c"#);
    }

    #[test]
    fn only_what_can_be_a_regex_is_pasted() {
        let pasted = |text: &str| SavedRegex::pasted(text).map(|regex| regex.text);
        assert_eq!(pasted("\"tier 1[56]\"\r\n").unwrap(), r#""tier 1[56]""#);
        assert_eq!(pasted(&"a".repeat(300)).unwrap().len(), 300, "the form tells that it is too long");
        for other in ["", " \r\n", "~price 3 divine", "Item Class: Rings\r\nRarity: Rare\r\n--------\r\nItem Level: 80", &"a ".repeat(900)]
        {
            assert_eq!(pasted(other), None, "{other}");
        }
    }

    #[test]
    fn a_search_is_taken_apart_into_its_conditions() {
        let with = |any_of: &[&'static str]| Term { is_without: false, any_of: any_of.to_vec() };
        let without = |any_of: &[&'static str]| Term { is_without: true, any_of: any_of.to_vec() };
        for (text, wanted) in [
            (r#""!mage p|imum p" "tier 1[56]""#, vec![without(&["mage p", "imum p"]), with(&["tier 1[56]"])]),
            (r#""item r.*([4-9]\d|\d\d\d)%" !corrupted"#, vec![with(&[r"item r.*([4-9]\d|\d\d\d)%"]), without(&["corrupted"])]),
            ("tier  15", vec![with(&["tier"]), with(&["15"])]),
            (r"a\|b|[|(]c", vec![with(&[r"a\|b", "[|(]c"])]),
            ("", vec![]),
        ] {
            assert_eq!(terms(text), Some(wanted), "{text}");
        }
    }

    #[test]
    fn nothing_is_claimed_about_a_text_with_a_mistake() {
        for text in [r#""tier 15"#, r#""a"b"#, r#"a"b c""#, r#"!"a b""#, "!!a", "a||b", "a|", "!", "(a", "a)", "[a", r"a\", r#""""#] {
            assert_eq!(terms(text), None, "{text}");
        }
    }

    #[test]
    fn a_saved_regex_changes_no_price() {
        let mut settings = Settings::default();
        settings.regexes.extend(SavedRegex::new("Safe", r#""!mage p""#));
        assert!(settings.searches_like(&Settings::default()));
    }
}
