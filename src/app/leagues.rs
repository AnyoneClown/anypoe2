//! The leagues of the game.

use super::State;
use crate::settings::Settings;

/// Private leagues are not in the public list. Their names end like this: `Friends (PL12345)`.
pub fn is_private_league(name: &str) -> bool {
    let number = name.trim_end().strip_suffix(')').and_then(|n| n.rsplit_once("(PL"));
    number.is_some_and(|(_, digits)| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Keeps the saved league while it exists. Returns whether another one was chosen.
pub(super) fn choose_league(state: &mut State, leagues: Vec<String>) -> bool {
    let saved = state.settings.league.clone();
    let keep = leagues.contains(&saved) || is_private_league(&saved);
    let permanent = ["Standard", "Hardcore", "HC ", "SSF", "Ruthless"];
    let current = leagues.iter().find(|l| !permanent.iter().any(|word| l.contains(word))).unwrap_or(&leagues[0]).clone();
    state.leagues = leagues;
    if state.settings.league.is_empty() {
        state.trade_problem = None;
    }
    if keep {
        return false;
    }
    if !saved.is_empty() {
        state.notify(format!("{saved} is over, now comparing in {current}"));
    }
    state.apply_settings(Settings { league: current, ..state.settings.clone() });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn league_is_detected_but_a_valid_choice_is_kept() {
        let list = || ["HC Runes", "Standard", "Hardcore", "Runes"].map(String::from).to_vec();
        for (saved, chosen, notice) in
            [("", "Runes", false), ("Old League", "Runes", true), ("Standard", "Standard", false), ("Us (PL123)", "Us (PL123)", false)]
        {
            let mut s = State::default();
            s.settings.league = saved.into();
            assert_eq!(choose_league(&mut s, list()), saved != chosen);
            assert_eq!((s.settings.league.as_str(), s.notice.is_some()), (chosen, notice));
        }
    }
}
