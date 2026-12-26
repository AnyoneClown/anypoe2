//! How far the next level is.
//!
//! The log tells when a level was reached, and at that moment the experience is known to the last digit. So one look at the
//! experience later on is enough to tell what a map brings.

use super::gain::{are_two, can_be_one};
use super::{Experience, Gain, Look, Played};

/// Fewer maps tell nothing about the next ones.
const ENOUGH: usize = 5;
/// So many are left only when a death has taken nearly everything they have brought, and that tells nothing either.
const MOST: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Road {
    pub level: u32,
    /// When it was reached, or when the player has looked at it first.
    pub since: i64,
    /// It was reached then, so nothing of it is missing.
    pub is_whole: bool,
    /// What was played since then, without the map the player is in.
    pub maps: usize,
    pub seconds: u32,
    pub deaths: u32,
    /// The last look at this level.
    pub look: Option<Look>,
    /// Every one of them has taken some experience that the look does not know of.
    pub deaths_since: u32,
    pub ahead: Option<Ahead>,
    /// The character, if the log tells when it has reached this level.
    pub(crate) who: Option<u32>,
}

/// What it takes to the next level, if everything goes on as it did on this one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ahead {
    pub maps: u32,
    pub seconds: u32,
    /// Both are parts of this level.
    pub per_map: f64,
    pub per_hour: f64,
}

impl Road {
    /// `None` until the player has got a level or has looked at the experience.
    pub fn of(looks: &[Look], played: &Played) -> Option<Self> {
        let last = looks.last();
        // Whichever character has got a level or was looked at last is the one the player plays now.
        let newest = played.levels.last().filter(|reached| last.is_none_or(|look| look.at < reached.at));
        let reached = newest.copied().or_else(|| played.reached_by(last?));
        let who = reached.map(|reached| reached.who);
        let start = match (reached, last) {
            (Some(reached), _) => Look { at: reached.at, experience: Experience::at(reached.level)? },
            (None, Some(last)) => {
                // The first look at this level, unless another character was looked at in between.
                let mut start = *last;
                for look in looks.iter().rev().skip(1).take_while(|look| look.experience.level() == last.experience.level()) {
                    if are_two(look, last, played) || !can_be_one(look, &start, played) {
                        break;
                    }
                    start = *look;
                }
                start
            }
            (None, None) => return None,
        };
        let look = last.filter(|look| look.at >= start.at).copied();
        let runs = || played.finished().iter().filter(|run| run.started >= start.at && run.is_of(who));
        let later = || runs().filter(|run| look.is_some_and(|look| run.started > look.at));
        let ahead = look.and_then(|look| {
            let gain = Gain::of(&[start, look], played).filter(|gain| gain.maps >= ENOUGH)?;
            let (maps, seconds) = gain.to_next().filter(|(maps, _)| *maps <= MOST)?;
            let left = maps.saturating_sub(later().filter(|run| run.is_map).count() as u32).max(1);
            Some(Ahead {
                maps: left,
                seconds: (seconds as u64 * left as u64 / maps.max(1) as u64) as u32,
                per_map: gain.per_map()?,
                per_hour: gain.per_hour()? / look.experience.whole() as f64,
            })
        });
        Some(Self {
            level: start.experience.level(),
            since: start.at,
            is_whole: reached.is_some(),
            maps: runs().filter(|run| run.is_map).count(),
            seconds: runs().map(|run| run.seconds).sum(),
            deaths: runs().map(|run| run.deaths).sum(),
            look,
            // Also those in the map in which the player has looked, and in the one the player is in now.
            deaths_since: look.map_or(0, |look| {
                let all = played.runs.iter().filter(|run| run.is_of(who));
                all.flat_map(|run| run.deaths_at(played.inside_since)).filter(|at| *at > look.at).count() as u32
            }),
            ahead,
            who,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Happened, Moment, Reached, Run};

    /// Maps of three minutes that begin every four minutes, and level 95 was reached before the first one.
    fn played(maps: i64) -> Played {
        let run = |i: i64| {
            let (started, ended) = (1000 + i * 240, 1180 + i * 240);
            Run { started, ended, seconds: 180, stays: vec![(started, ended)], is_map: true, ..Run::default() }
        };
        let levels = vec![Reached { level: 94, at: 10, who: 0 }, Reached { level: 95, at: 900, who: 0 }];
        Played { runs: (0..maps).map(run).collect(), levels, ..Played::default() }
    }

    /// After so many seconds in it.
    fn die(run: &mut Run, at: u32) {
        run.deaths += 1;
        run.moments.push(Moment { at, what: Happened::Death });
    }

    fn look(at: i64, level: u32, share: f64) -> Look {
        let start = Experience::at(level).unwrap();
        Look { at, experience: Experience::new(start.points() + (start.whole() as f64 * share).ceil() as u64).unwrap() }
    }

    #[test]
    fn one_look_is_enough_after_a_new_level() {
        let road = Road::of(&[look(1000 + 10 * 240, 95, 0.25)], &played(10)).unwrap();
        assert_eq!((road.level, road.since, road.is_whole, road.maps, road.seconds), (95, 900, true, 10, 1800));
        let ahead = road.ahead.unwrap();
        assert_eq!(ahead.maps, 30, "a quarter took ten maps");
        assert!((ahead.per_map - 0.025).abs() < 1e-6 && (ahead.per_hour - 0.36).abs() < 0.02, "{ahead:?}");
        assert!((ahead.seconds as i64 - 7500).abs() < 120, "{ahead:?}");
    }

    #[test]
    fn the_maps_after_the_look_bring_the_level_closer() {
        let mut played = played(14);
        let looks = [look(1000 + 10 * 240 - 1, 95, 0.25)];
        assert_eq!(Road::of(&looks, &played).unwrap().ahead.unwrap().maps, 26);
        die(&mut played.runs[12], 60);
        die(&mut played.runs[3], 60);
        let road = Road::of(&looks, &played).unwrap();
        assert_eq!((road.deaths, road.deaths_since), (2, 1));
        // It took longer than it should have, but the level is not reached.
        let road = Road::of(&[look(1000 + 6 * 240 - 1, 95, 0.95)], &played).unwrap();
        assert_eq!(road.ahead.unwrap().maps, 1);
    }

    #[test]
    fn a_death_in_the_map_of_the_look_counts_if_it_came_later() {
        let mut played = played(10);
        let looks = [look(1000 + 9 * 240 + 60, 95, 0.25)];
        die(&mut played.runs[9], 50);
        assert_eq!(Road::of(&looks, &played).unwrap().deaths_since, 0);
        die(&mut played.runs[9], 70);
        assert_eq!(Road::of(&looks, &played).unwrap().deaths_since, 1);
        // The player is still there.
        (played.is_inside, played.inside_since) = (true, Some(1000 + 9 * 240));
        (played.runs[9].stays, played.runs[9].seconds) = (Vec::new(), 0);
        let road = Road::of(&looks, &played).unwrap();
        assert_eq!((road.maps, road.deaths, road.deaths_since), (9, 0, 1));
    }

    #[test]
    fn the_maps_of_another_character_do_not_count() {
        let mut played = played(30);
        // The first ten and the last five are those of the one at level 95, and of the first ones it is not known.
        played.runs[10..25].iter_mut().for_each(|run| run.who = Some(1));
        played.runs[25..].iter_mut().for_each(|run| run.who = Some(0));
        die(&mut played.runs[12], 60);
        let alone = look(1000 + 10 * 240 - 1, 95, 0.2);
        played.levels.push(Reached { level: 80, at: 1000 + 15 * 240, who: 1 });
        let last = look(1000 + 30 * 240, 95, 0.3);
        let road = Road::of(&[alone, last], &played).unwrap();
        assert_eq!((road.level, road.is_whole, road.maps, road.deaths, road.deaths_since), (95, true, 15, 0, 0));
        assert_eq!(road.ahead.unwrap().maps, 35, "fifteen maps have brought 30%");
        // The other one is played now.
        let road = Road::of(&[alone], &played).unwrap();
        assert_eq!((road.level, road.maps, road.ahead), (80, 10, None));
    }

    #[test]
    fn a_forecast_of_thousands_of_maps_is_none() {
        let road = |share| Road::of(&[look(1000 + 6 * 240, 95, share)], &played(6)).unwrap();
        assert_eq!(road(0.0001).ahead, None, "the player has died just before the look");
        assert_eq!(road(0.01).ahead.unwrap().maps, 594);
    }

    #[test]
    fn a_few_maps_tell_nothing_yet() {
        let road = Road::of(&[look(1000 + 4 * 240, 95, 0.1)], &played(4)).unwrap();
        assert!(road.ahead.is_none() && road.look.is_some() && road.maps == 4);
        // There was no look since the new level, but it is known.
        let road = Road::of(&[look(800, 94, 0.9)], &played(9)).unwrap();
        assert_eq!((road.level, road.look, road.ahead, road.maps), (95, None, None, 9));
        assert_eq!(Road::of(&[], &Played::default()), None);
    }

    #[test]
    fn without_the_log_the_first_look_at_the_level_is_the_beginning() {
        let mut played = played(20);
        played.levels.clear();
        let looks = [look(500, 94, 0.9), look(1239, 95, 0.1), look(2000, 95, 0.2), look(1000 + 11 * 240 - 1, 95, 0.3)];
        let road = Road::of(&looks, &played).unwrap();
        assert_eq!((road.level, road.since, road.is_whole, road.maps), (95, 1239, false, 19));
        assert_eq!(road.ahead.unwrap().maps, 35 - 9);
        // One with the same level was looked at before, and nothing was played until the look at this one.
        let road = Road::of(&[look(1239, 95, 0.1), look(2145, 95, 0.15), look(2150, 95, 0.2), looks[3]], &played).unwrap();
        assert_eq!((road.since, road.is_whole), (2150, false));
        // Another character is played now.
        let road = Road::of(&[looks[3], look(9000, 60, 0.5)], &played).unwrap();
        assert_eq!((road.level, road.maps, road.ahead), (60, 0, None));
    }
}
