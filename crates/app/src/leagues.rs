//! The leagues of the game.

use super::{State, Trouble};
use settings::Settings;

/// Private leagues are not in the public list. Their names end like this: `Friends (PL12345)`.
pub fn is_private_league(name: &str) -> bool {
    let number = name.trim_end().strip_suffix(')').and_then(|n| n.rsplit_once("(PL"));
    number.is_some_and(|(_, digits)| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// The saved league is not among these any more.
pub(super) fn is_over(state: &State, leagues: &[String]) -> bool {
    let saved = &state.settings.league;
    !saved.is_empty() && !leagues.contains(saved) && !is_private_league(saved)
}

/// `HC Runes`, or `Hardcore`, which never ends.
fn is_hardcore(name: &str) -> bool {
    name.contains("HC ") || name.contains("Hardcore")
}

/// The league that has begun last, if there is one now: hardcore or not.
fn current(leagues: &[String], hardcore: bool) -> Option<&String> {
    let is_other = |name: &str| name == "Hardcore" || ["Standard", "SSF", "Ruthless"].iter().any(|word| name.contains(word));
    leagues.iter().find(|name| is_hardcore(name) == hardcore && !is_other(name))
}

/// Keeps the saved league while it exists. Whoever played hardcore goes on with that. Between two leagues there are only those
/// that never end, and such a one is left as soon as the next league begins, unless the player has chosen it.
///
/// Returns whether another one was chosen.
pub(super) fn choose_league(state: &mut State, leagues: Vec<String>) -> bool {
    let saved = state.settings.league.clone();
    let (is_over, hardcore) = (is_over(state, &leagues), is_hardcore(&saved));
    let current = current(&leagues, hardcore).cloned();
    let is_stand_in = current.is_none();
    let has_begun = state.settings.league_is_stand_in && !is_stand_in;
    let permanent = if hardcore { "Hardcore" } else { "Standard" };
    let next = current.unwrap_or_else(|| leagues.iter().find(|name| *name == permanent).unwrap_or(&leagues[0]).clone());
    state.leagues = leagues;
    if saved.is_empty() {
        state.trade_problem = None;
    } else if !is_over && !has_begun {
        return false;
    }
    state.apply_settings(Settings { league: next.clone(), ..state.settings.clone() });
    state.settings.league_is_stand_in = is_stand_in;
    // Every price changes with it, and the panel is usually hidden, so this has to stay until somebody reads it, also after
    // the next start.
    if is_over || has_begun {
        let why = if is_over { format!("{saved} is over") } else { "it has just begun".into() };
        // The line below the list has room only for what is before the colon.
        let message = format!("Now comparing in {next}: {why}");
        state.settings.league_message.clone_from(&message);
        state.troubles.insert(Trouble::LeagueOver, message);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn league_is_detected_but_a_valid_choice_is_kept() {
        let list = || ["HC Runes", "Standard", "Hardcore", "Runes"].map(String::from).to_vec();
        for (saved, chosen, is_told) in
            [("", "Runes", false), ("Old League", "Runes", true), ("Standard", "Standard", false), ("Us (PL123)", "Us (PL123)", false)]
        {
            let mut s = State::default();
            s.settings.league = saved.into();
            assert_eq!(choose_league(&mut s, list()), saved != chosen);
            assert_eq!((s.settings.league.as_str(), !s.troubles.is_empty()), (chosen, is_told));
        }
    }

    /// Trade has these leagues now.
    fn show(state: &mut State, leagues: &[&str]) -> bool {
        choose_league(state, leagues.iter().map(|name| name.to_string()).collect())
    }

    /// The league the program is in after each of these lists.
    fn follow(saved: &str, lists: &[&[&str]]) -> Vec<String> {
        let mut s = State::default();
        s.settings.league = saved.into();
        let next = |list: &&[&str]| {
            show(&mut s, list);
            s.settings.league.clone()
        };
        lists.iter().map(next).collect()
    }

    const BREAK: &[&str] = &["Standard", "Hardcore"];
    const NEXT: &[&str] = &["Omens", "HC Omens", "Standard", "Hardcore"];

    #[test]
    fn after_a_break_between_two_leagues_the_new_one_is_used() {
        assert_eq!(follow("Runes", &[BREAK, BREAK, NEXT, NEXT]), ["Standard", "Standard", "Omens", "Omens"]);
        assert_eq!(follow("", &[BREAK, NEXT]), ["Standard", "Omens"], "the same for whoever installs the program then");
        assert_eq!(follow("Standard", &[BREAK, NEXT]), ["Standard", "Standard"], "that is where this one plays");
        assert_eq!(follow("Us (PL123)", &[BREAK, NEXT]), ["Us (PL123)", "Us (PL123)"]);
    }

    #[test]
    fn whoever_plays_hardcore_goes_on_there() {
        assert_eq!(follow("HC Runes", &[BREAK, NEXT]), ["Hardcore", "HC Omens"]);
        assert_eq!(follow("HC Runes", &[NEXT]), ["HC Omens"]);
        assert_eq!(follow("Hardcore", &[BREAK, NEXT]), ["Hardcore", "Hardcore"]);
        assert_eq!(follow("HC Runes", &[&["Omens", "Standard", "Hardcore"], NEXT]), ["Hardcore", "HC Omens"], "it begins later");
    }

    #[test]
    fn a_league_chosen_during_the_break_stays() {
        for chosen in ["Hardcore", "Us (PL123)", "Standard"] {
            let mut s = State::default();
            s.settings.league = "Runes".into();
            assert!(show(&mut s, BREAK) && s.settings.league_is_stand_in);
            s.apply_settings(Settings { league: chosen.into(), league_is_stand_in: chosen != "Standard", ..s.settings.clone() });
            assert!(!show(&mut s, NEXT) && s.settings.league == chosen, "{chosen}");
        }
        // Back in Standard after that, nothing remembers the break.
        let mut s = State::default();
        s.settings.league = "Runes".into();
        show(&mut s, BREAK);
        for chosen in ["Us (PL123)", "Standard"] {
            s.apply_settings(Settings { league: chosen.into(), ..s.settings.clone() });
        }
        assert!(!show(&mut s, NEXT));
    }

    #[test]
    fn another_league_is_told_until_the_player_has_read_it_or_chooses_one() {
        let told = |s: &State| s.troubles.get(&Trouble::LeagueOver).cloned();
        let mut s = State::default();
        s.settings.league = "Runes".into();
        assert!(show(&mut s, BREAK));
        assert_eq!(told(&s).as_deref(), Some("Now comparing in Standard: Runes is over"));
        assert!(!show(&mut s, BREAK) && told(&s).is_some());
        assert!(show(&mut s, NEXT));
        assert_eq!(told(&s).as_deref(), Some("Now comparing in Omens: it has just begun"));
        assert!(s.notice.is_none() && !s.opens_panel());
        s.apply_settings(Settings { undercut: 5, ..s.settings.clone() });
        assert!(told(&s).is_some());
        s.apply_settings(Settings { league: "HC Omens".into(), ..s.settings.clone() });
        assert_eq!(told(&s), None, "the player knows better");
        let mut s = State::default();
        assert!(show(&mut s, NEXT) && told(&s).is_none(), "nothing was there before");
    }
}
