//! What the maps since the last look at the experience have brought, as it is told beside the cursor.

use app::{plural, Maps};
use journal::{percent, short, span, Experience, Gain};

/// Every state has the same lines, so the card always has the same size.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// `Level 95`
    pub level: String,
    /// How much of the level is behind, where the headline does not tell it.
    pub share: String,
    pub headline: String,
    pub is_loss: bool,
    /// How many maps it took.
    pub beside: String,
    /// The part of the bar that is new, and the whole of it, from 0 to 1.
    pub bar: [f64; 2],
    pub rows: [(&'static str, String); 2],
    pub state: String,
    /// How many times the player has died, if they have.
    pub died: String,
    /// When the last look was.
    pub note: String,
}

impl Progress {
    /// `None` until the player has looked at the experience.
    pub fn of(maps: &Maps) -> Option<Self> {
        let now = maps.looks.last()?.experience;
        Some(maps.gain().map_or_else(|| Self::first(now), |gain| Self::since(now, &gain)))
    }

    /// There is nothing yet to compare it with.
    fn first(now: Experience) -> Self {
        let is_last = now.left() == 0;
        Self {
            level: format!("Level {}", now.level()),
            share: String::new(),
            headline: if is_last { "The last level".into() } else { percent(now.share()) },
            is_loss: false,
            beside: String::new(),
            bar: [now.share(); 2],
            rows: [("To the next level", if is_last { "nothing".into() } else { short(now.left() as f64, 1) }), ("", String::new())],
            state: if is_last { String::new() } else { "Look again after a few maps".into() },
            died: String::new(),
            note: String::new(),
        }
    }

    fn since(now: Experience, gain: &Gain) -> Self {
        let before = gain.from.experience;
        let level = match before.level() {
            old if old < now.level() => format!("Level {}, up from {old}", now.level()),
            level => format!("Level {level}"),
        };
        let is_loss = gain.points() < 0;
        let sign = if is_loss { "−" } else { "+" };
        let next = match gain.to_next() {
            Some((0, seconds)) => format!("≈ {}", span(seconds)),
            Some((maps, seconds)) => format!("≈ {}, {}", plural(maps as usize, "map"), span(seconds)),
            None => "not any closer".into(),
        };
        let rows = if now.left() == 0 {
            [("This is the last level", String::new()), ("", String::new())]
        } else {
            [("One map", gain.per_map().map_or("…".into(), percent)), ("Next level", next)]
        };
        Self {
            level,
            share: if now.left() == 0 { String::new() } else { percent(now.share()) },
            headline: format!("{sign}{}", percent(gain.levels().abs())),
            is_loss,
            beside: format!("in {}", if gain.maps > 0 { plural(gain.maps, "map") } else { span(gain.seconds) }),
            bar: [if before.level() < now.level() { 0.0 } else { before.share().min(now.share()) }, now.share()],
            rows,
            state: gain.per_hour().map(|points| format!("{} an hour", short(points, 0))).unwrap_or_default(),
            died: if gain.deaths > 0 { plural(gain.deaths as usize, "death") } else { String::new() },
            note: format!("looked {} ago", span((gain.to.at - gain.from.at).max(0) as u32)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use journal::{Happened, Moment, Played, Run};

    /// Level 95 begins at 2,876,116,901 and ends at 3,111,280,300.
    const START: u64 = 2_876_116_901;

    fn state(looks: &[(i64, u64)], maps: u32, deaths: u32) -> Maps {
        let mut state = Maps::default();
        looks.iter().for_each(|(at, points)| state.look(*at, Experience::new(*points).unwrap()));
        let run = |i: i64| {
            let (started, ended) = (60 + i * 300, 260 + i * 300);
            Run { started, ended, seconds: 200, stays: vec![(started, ended)], is_map: true, ..Run::default() }
        };
        let mut runs: Vec<Run> = (0..maps as i64).map(run).collect();
        runs[0].deaths = deaths;
        runs[0].moments = (0..deaths).map(|i| Moment { at: 100 + i, what: Happened::Death }).collect();
        state.played = Played { runs, tells_deaths: true, ..Played::default() }.into();
        state
    }

    #[test]
    fn a_tower_brings_the_next_level_closer_too() {
        let mut state = state(&[(0, START), (900, START + 20_000_000)], 1, 0);
        let mut played = Played::clone(&state.played);
        played.runs[0].is_map = false;
        state.played = played.into();
        let card = Progress::of(&state).unwrap();
        assert_eq!((card.rows[0].1.as_str(), card.rows[1].1.as_str()), ("…", "≈ 1 h 40 min"));
    }

    #[test]
    fn the_first_look_tells_where_the_player_is() {
        let state = state(&[(0, START + 82_779_517)], 1, 0);
        let card = Progress::of(&state).unwrap();
        assert_eq!((card.level.as_str(), card.headline.as_str(), card.beside.as_str()), ("Level 95", "35.2%", ""));
        assert_eq!(card.rows[0], ("To the next level", "152.4 M".into()));
        assert_eq!((card.state.as_str(), card.note.as_str()), ("Look again after a few maps", ""));
        assert!(card.bar[0] == card.bar[1] && Progress::of(&Maps::default()).is_none());
    }

    #[test]
    fn the_next_look_tells_what_the_maps_have_brought() {
        let state = state(&[(0, START + 15_000_000), (2500, START + 82_779_517)], 8, 0);
        let card = Progress::of(&state).unwrap();
        assert_eq!((card.level.as_str(), card.share.as_str(), card.headline.as_str()), ("Level 95", "35.2%", "+28.8%"));
        assert_eq!((card.beside.as_str(), card.is_loss, card.died.as_str()), ("in 8 maps", false, ""));
        assert_eq!(card.rows, [("One map", "3.6%".into()), ("Next level", "≈ 18 maps, 1 h 34 min".into())]);
        assert_eq!((card.state.as_str(), card.note.as_str()), ("98 M an hour", "looked 42 min ago"));
        assert!((card.bar[0] - 0.0638).abs() < 1e-3 && (card.bar[1] - 0.352).abs() < 1e-3);
    }

    #[test]
    fn a_death_is_told_by_one_card_and_not_by_the_next_one() {
        // They die after a hundred seconds in the first map, look, and finish it. The next map has only begun.
        let card = |looks: &[(i64, u64)]| Progress::of(&state(looks, 2, 1)).unwrap();
        let died = [(0, START + 80_000_000), (200, START + 70_000_000)];
        assert_eq!((card(&died).beside.as_str(), card(&died).died.as_str()), ("in 1 map", "1 death"));
        let next = card(&[died[0], died[1], (300, START + 75_000_000)]);
        assert_eq!((next.headline.as_str(), next.beside.as_str(), next.died.as_str()), ("+2.1%", "in 1 map", ""));
    }

    #[test]
    fn a_death_is_a_loss_and_a_new_level_is_told() {
        let card = Progress::of(&state(&[(0, START + 82_779_517), (900, START + 68_000_000)], 3, 1)).unwrap();
        assert_eq!((card.headline.as_str(), card.is_loss, card.state.as_str(), card.died.as_str()), ("−6.3%", true, "", "1 death"));
        assert_eq!(card.rows, [("One map", "…".into()), ("Next level", "not any closer".into())]);
        assert!(card.bar[0] == card.bar[1], "nothing is new");

        let card = Progress::of(&state(&[(0, START - 20_000_000), (900, START + 10_000_000)], 3, 0)).unwrap();
        assert_eq!((card.level.as_str(), card.bar[0]), ("Level 95, up from 94", 0.0));
        assert_eq!(card.headline, "+13.4%");

        let card = Progress::of(&state(&[(0, 4_200_000_000), (900, 4_250_334_444)], 3, 0)).unwrap();
        assert_eq!((card.level.as_str(), card.share.as_str(), card.rows[0].0), ("Level 100, up from 99", "", "This is the last level"));
    }
}
