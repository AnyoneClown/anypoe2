//! What many maps tell together: the breaks between them, what was in them, and what every level has taken.

use super::played::middle;
use super::{usual, Played, Reached, Road, Run};
use std::collections::BTreeMap;

/// Where the time of a session went that was not spent in the maps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outside {
    /// Mostly that. A town and the loading screens are in it too.
    pub hideout: u32,
    /// Nobody was at the keyboard, or the game was closed.
    pub away: u32,
}

/// The maps in which something was met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    pub name: &'static str,
    pub maps: usize,
    pub usual: u32,
    /// How many of them have killed the player.
    pub deadly: usize,
}

/// What was played while the character had this level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Took {
    pub level: u32,
    /// When the level was reached.
    pub since: i64,
    pub maps: usize,
    /// The time in the maps, and in whatever else counts, such as the towers and the last bosses.
    pub seconds: u32,
    pub deaths: u32,
}

/// From what was met most to what was met least. Nothing in the log tells that something was not there.
pub fn by_met(runs: &[Run]) -> Vec<Met> {
    let mut all: BTreeMap<&str, Vec<&Run>> = BTreeMap::new();
    for run in runs.iter().filter(|run| run.is_map) {
        for name in run.met() {
            all.entry(name).or_default().push(run);
        }
    }
    let sum = |(name, runs): (&'static str, Vec<&Run>)| Met {
        name,
        maps: runs.len(),
        usual: usual(runs.iter().copied()).unwrap_or_default(),
        deadly: runs.iter().filter(|run| run.deaths > 0).count(),
    };
    let mut all: Vec<Met> = all.into_iter().map(sum).collect();
    all.sort_by_key(|met| std::cmp::Reverse(met.maps));
    all
}

impl Run {
    /// The names of what was met in it, every one of them once.
    pub fn met(&self) -> Vec<&'static str> {
        let mut names = Vec::new();
        for name in self.moments.iter().filter_map(|moment| moment.what.name()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }
}

impl Played {
    /// How long the player usually needs from one map to the next. The breaks in which nobody was there are left out.
    pub fn between(&self, runs: &[Run]) -> Option<u32> {
        let breaks = runs.windows(2).filter(|pair| pair[0].is_map && pair[1].is_map).map(|pair| (pair[0].ended, pair[1].started));
        middle(breaks.filter(|(from, to)| from <= to && self.away(*from, *to) == 0).map(|(from, to)| (to - from) as u32).collect())
    }

    /// The time around these maps, from when the first of them was entered until this moment.
    pub fn outside(&self, runs: &[Run], until: i64) -> Outside {
        let Some(from) = runs.iter().map(|run| run.started).min() else { return Outside::default() };
        let has_last = self.runs.last().is_some_and(|last| runs.last().is_some_and(|run| run.started == last.started));
        let going = self.inside_since.filter(|_| has_last).map_or(0, |since| (until - since).max(0));
        let inside = runs.iter().map(|run| run.seconds as i64).sum::<i64>() + going;
        let away = self.away(from, until);
        Outside { hideout: (until - from - inside - away).max(0) as u32, away: away as u32 }
    }

    /// How long nobody was there between these two moments.
    fn away(&self, from: i64, to: i64) -> i64 {
        let open = self.away_since.map(|since| (since, i64::MAX));
        let all = self.away.iter().copied().chain(open);
        all.map(|(since, until)| (until.min(to) - since.max(from)).max(0)).sum()
    }

    /// What the levels of this character before the one it has now have taken, from the last to the first one that is known. A
    /// map belongs to the level it was begun with, and that of the player is not finished yet, so it is left out.
    pub fn took(&self, road: &Road) -> Vec<Took> {
        let levels: Vec<Reached> = self.levels.iter().filter(|reached| Some(reached.who) == road.who).copied().collect();
        // They are in the order in which they were left, and a map may have been left once more after another one.
        let runs = || self.finished().iter().filter(|run| run.is_of(road.who));
        let of = |since: i64, until: i64| runs().filter(move |run| (since..until).contains(&run.started));
        let ends = levels.iter().skip(1).map(|next| next.at);
        let sum = |(reached, until): (&Reached, i64)| Took {
            level: reached.level,
            since: reached.at,
            maps: of(reached.at, until).filter(|run| run.is_map).count(),
            seconds: of(reached.at, until).map(|run| run.seconds).sum(),
            deaths: of(reached.at, until).map(|run| run.deaths).sum(),
        };
        let mut all: Vec<Took> = levels.iter().zip(ends).map(sum).collect();
        all.reverse();
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Happened, Moment};

    fn run(started: i64, seconds: u32) -> Run {
        Run { started, ended: started + seconds as i64, seconds, is_map: true, ..Run::default() }
    }

    #[test]
    fn a_break_is_short_when_nobody_was_away() {
        let runs = [run(0, 100), run(150, 100), run(310, 100), run(2000, 100), run(2170, 100)];
        let mut played = Played { away: vec![(500, 1900)], ..Played::default() };
        assert_eq!(played.between(&runs), Some(60), "50, 60 and 70 seconds");
        assert_eq!(played.between(&runs[..1]), None);
        played.away.clear();
        assert_eq!(played.between(&runs[2..4]), Some(1590));
        // A tower between two maps is no break.
        let tower = Run { is_map: false, ..run(150, 100) };
        assert_eq!(played.between(&[run(0, 100), tower, run(310, 100)]), None);
    }

    #[test]
    fn the_rest_of_the_session_was_spent_in_the_hideout_or_away() {
        let runs = vec![run(1000, 100), run(1200, 100), run(3000, 0)];
        let mut played = Played { runs, is_inside: true, inside_since: Some(3010), away: vec![(1400, 2900)], ..Played::default() };
        let all = played.runs.clone();
        assert_eq!(played.outside(&all, 3110), Outside { hideout: 100 + 100 + 100 + 10, away: 1500 });
        assert_eq!(played.outside(&all[..2], 1300), Outside { hideout: 100, away: 0 });
        // Nobody has touched a key for a while.
        (played.inside_since, played.away_since) = (None, Some(3010));
        assert_eq!(played.outside(&all, 4010), Outside { hideout: 310, away: 2500 });
        assert_eq!(played.outside(&[], 4010), Outside::default());
    }

    #[test]
    fn what_was_met_is_counted_once_in_a_map() {
        let met = |all: &[Happened], seconds: u32, deaths: u32| Run {
            moments: all.iter().map(|what| Moment { at: 0, what: *what }).collect(),
            deaths,
            ..run(0, seconds)
        };
        let exile = Happened::Exile;
        let runs = [
            met(&[Happened::Boss, exile("One"), exile("Another"), Happened::Delirium], 300, 1),
            met(&[Happened::Delirium, Happened::Death], 100, 1),
            met(&[Happened::Delirium], 200, 0),
            Run { is_map: false, ..met(&[Happened::Ritual], 200, 0) },
        ];
        assert_eq!(runs[0].met(), ["Rogue exile", "Delirium"]);
        let of = |name, maps, usual, deadly| Met { name, maps, usual, deadly };
        assert_eq!(by_met(&runs), [of("Delirium", 3, 200, 2), of("Rogue exile", 1, 300, 1)]);
    }

    #[test]
    fn a_level_has_taken_the_maps_that_were_begun_with_it() {
        let reached = |level, at| Reached { level, at, who: 0 };
        let runs = vec![run(0, 90), Run { deaths: 2, ..run(100, 90) }, Run { is_map: false, ..run(200, 90) }, run(300, 90), run(400, 0)];
        let other = Reached { who: 1, ..reached(20, 120) };
        let levels = vec![reached(93, 0), reached(94, 50), other, reached(95, 250)];
        let mut played = Played { runs, is_inside: true, levels, ..Played::default() };
        let took = |played: &Played| played.took(&Road::of(&[], played).unwrap());
        let of = |level, since, maps, seconds, deaths| Took { level, since, maps, seconds, deaths };
        assert_eq!(took(&played), [of(94, 50, 1, 180, 2), of(93, 0, 1, 90, 0)]);
        played.runs[1].who = Some(1);
        assert_eq!(took(&played)[0], of(94, 50, 0, 90, 0), "another character has played it");
    }
}
