//! What has happened between two looks at the experience.

use super::{since, Experience, Played};

/// A break between two maps counts as playing until it gets longer than this.
const SHORT_BREAK: i64 = 5 * 60;

/// The player has only pressed again, to read on.
const AGAIN: i64 = 2 * 60;

/// The experience at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub at: i64,
    pub experience: Experience,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    pub from: Look,
    pub to: Look,
    /// Only the ordinary ones, and without the one in which the player has looked, unless there is no other.
    pub maps: usize,
    /// Only those between the looks. One before the first of them was told by it.
    pub deaths: u32,
    /// The time of playing: that in the maps and the short breaks between them.
    pub seconds: u32,
}

/// `3.6%`, or `0.42%` where one more digit matters.
pub fn percent(share: f64) -> String {
    let digits = if share.abs() < 0.0095 { 2 } else { 1 };
    format!("{:.digits$}%", share * 100.0)
}

/// About how many points: `152.3 M`, or `73 M` where the rest does not matter.
pub fn short(points: f64, digits: usize) -> String {
    let (number, unit) = match points {
        _ if points >= 999.95e6 => (points / 1e9, " B"),
        _ if points >= 999.95e3 => (points / 1e6, " M"),
        _ if points >= 1e3 => (points / 1e3, " k"),
        _ => return format!("{points:.0}"),
    };
    let digits = if number < 10.0 { 1 } else { digits };
    format!("{number:.digits$}{unit}")
}

impl Gain {
    /// Compares the last look with the latest one before something was played. `None`: there is nothing to compare it with.
    pub fn of(looks: &[Look], played: &Played) -> Option<Self> {
        let (to, before) = looks.split_last()?;
        before.iter().rev().find_map(|from| Self::between(*from, *to, played))
    }

    /// The same for everything since this moment. It begins with the first look after what was played last before then, so
    /// that nothing else is in it.
    pub fn since(looks: &[Look], played: &Played, moment: i64) -> Option<Self> {
        let (to, before) = looks.split_last()?;
        let earlier = played.runs.partition_point(|run| run.ended < moment);
        let quiet = earlier.checked_sub(1).map_or(i64::MIN, |last| played.runs[last].ended);
        let first = before.partition_point(|look| look.at < quiet);
        // Back from the last one, for as long as every look can be one at the same character as the look after it.
        let mut own = vec![*to];
        for look in before[first..].iter().rev().filter(|look| !are_two(look, to, played)) {
            if !can_be_one(look, &own[own.len() - 1], played) {
                break;
            }
            own.push(*look);
        }
        let of_then = own[1..].iter().rev().find_map(|from| Self::between(*from, *to, played));
        of_then.filter(|_| to.at >= moment)
    }

    fn between(from: Look, to: Look, played: &Played) -> Option<Self> {
        if are_two(&from, &to, played) || !can_be_one(&from, &to, played) {
            return None;
        }
        let runs = &played.runs;
        let current = played.is_inside.then(|| runs.len().wrapping_sub(1));
        let end = |number: usize| if Some(number) == current { i64::MAX } else { runs[number].ended };
        let who = played.reached_by(&to).map(|reached| reached.who);
        let going = |number: usize| played.inside_since.filter(|_| Some(number) == current);
        // One that was left before the first look may have been entered once more after the last one.
        let is_between = |number: &usize| {
            let mut times = runs[*number].times(going(*number), played);
            runs[*number].is_of(who) && times.any(|(since, until)| until > from.at && since < to.at)
        };
        let all: Vec<usize> = (0..runs.len()).filter(is_between).collect();
        let [first, ..] = all[..] else { return None };
        // Whether the player was in it when they looked. Where they are now must not change what a look has told.
        let has_player = |number: usize| runs[number].has_player(to.at, going(number), played);
        if has_player(first) && from.at >= runs[first].started && to.at - from.at < AGAIN {
            return None;
        }
        // Every part of the time is over at the latest when the next one begins.
        let (mut seconds, mut until) = (0, from.at);
        for number in &all {
            let run = &runs[*number];
            let (start, end) = (run.started.max(until), end(*number).clamp(until, to.at));
            let going = going(*number).map_or(0, |since| (to.at - since).max(0));
            let after: i64 = run.stays.iter().map(|(since, until)| (until - to.at.max(*since)).max(0)).sum();
            let inside = (run.seconds as i64 - after).max(0) + going;
            // What was done outside in the meantime is a break like the others.
            seconds += (start - until).min(SHORT_BREAK) + (end - start).clamp(0, inside + SHORT_BREAK);
            until = end.max(start);
        }
        seconds += (to.at - until).clamp(0, SHORT_BREAK);
        let maps = all.iter().filter(|number| runs[**number].is_map).count();
        let is_in_map = all.iter().any(|number| runs[*number].is_map && has_player(*number));
        let deaths = all.iter().flat_map(|number| runs[*number].deaths_at(going(*number)));
        Some(Self {
            from,
            to,
            maps: if is_in_map && maps > 1 { maps - 1 } else { maps },
            // A death while nobody was there has the moment of the last key, which may be that of a look. Then the next look
            // tells it, and only that one.
            deaths: deaths.filter(|at| (from.at..to.at).contains(at)).count() as u32,
            seconds: seconds as u32,
        })
    }

    pub fn points(&self) -> i64 {
        self.to.experience.points() as i64 - self.from.experience.points() as i64
    }

    /// The same as a part of a level, or as more than one of them.
    pub fn levels(&self) -> f64 {
        self.to.experience.height() - self.from.experience.height()
    }

    /// How much of the level the player has now one map brings, with everything that was done besides. `None` when it
    /// brings nothing, and at the last level.
    pub fn per_map(&self) -> Option<f64> {
        let per_map = self.points() as f64 / self.maps as f64;
        (self.maps > 0 && per_map > 0.0 && self.to.experience.left() > 0).then(|| per_map / self.to.experience.whole().max(1) as f64)
    }

    /// The points of an hour of playing.
    pub fn per_hour(&self) -> Option<f64> {
        (self.seconds > 0 && self.points() > 0).then(|| self.points() as f64 / self.seconds as f64 * 3600.0)
    }

    /// How many more such maps it takes to the next level, and how many seconds. Only the time is known when no ordinary map was
    /// played. `None` when it does not get any closer.
    pub fn to_next(&self) -> Option<(u32, u32)> {
        let left = self.to.experience.left();
        let times = left as f64 / self.points() as f64;
        (left > 0 && self.points() > 0).then(|| ((times * self.maps as f64).ceil() as u32, (times * self.seconds as f64).round() as u32))
    }
}

/// The log tells that these are looks at two characters of the player. No gain is better than one between them.
pub(crate) fn are_two(from: &Look, to: &Look, played: &Played) -> bool {
    let who = |look: &Look| played.reached_by(look).map(|reached| reached.who);
    match (who(from), who(to)) {
        (None, None) => false,
        // The log may tell only about a later level of this one, and then it had the level before that.
        (None, Some(who)) => {
            let first = played.levels.iter().find(|reached| reached.who == who);
            first.is_none_or(|first| first.at <= from.at || first.level != from.experience.level() + 1)
        }
        (from, to) => from != to,
    }
}

/// Nothing speaks against it that both are looks at the same character. Only an English game tells more than this.
pub(crate) fn can_be_one(from: &Look, to: &Look, played: &Played) -> bool {
    // No death takes a level away.
    if to.experience.level() < from.experience.level() {
        return false;
    }
    let who = played.reached_by(to).map(|reached| reached.who);
    // The player is still in the last one, so its end is not known yet.
    let going = played.runs.last().filter(|last| played.is_inside && last.ended <= from.at);
    let all = since(&played.runs, from.at + 1).iter().chain(going);
    let mut runs = all.filter(|run| run.started < to.at && run.is_of(who));
    if to.experience.points() < from.experience.points() {
        // But nothing else takes experience away, and an English game tells every one.
        return runs.any(|run| run.deaths > 0 || !played.tells_deaths);
    }
    // Nobody gets so much in a map.
    let most = if from.experience.level() < 90 { 1.0 } else { 0.25 };
    let height = to.experience.height() - from.experience.height();
    height <= most * runs.take((height / most) as usize + 1).count() as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::Event;
    use crate::played::Reader;
    use crate::{Happened, Moment, Reached, Road, Run};

    const MINUTE: i64 = 60;

    /// The experience at this height: `95.5` is the middle of level 95.
    fn look(minute: i64, height: f64) -> Look {
        let start = |level: u32| start_of(level).unwrap();
        let (low, high) = (start(height as u32), start(height as u32 + 1));
        let points = low + ((high - low) as f64 * height.fract()).round() as u64;
        Look { at: minute * MINUTE, experience: Experience::new(points).unwrap() }
    }

    fn start_of(level: u32) -> Option<u64> {
        // Found by halves, because the table is not told to anybody.
        let (mut low, mut high) = (0u64, 4_250_334_444u64);
        while low < high {
            let middle = (low + high) / 2;
            if Experience::new(middle)?.level() >= level {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        Some(low)
    }

    /// A map from this minute to that one.
    fn map(from: i64, to: i64) -> Run {
        let (started, ended) = (from * MINUTE, to * MINUTE);
        Run { started, ended, seconds: (ended - started) as u32, is_map: true, stays: vec![(started, ended)], ..Run::default() }
    }

    /// The player has died in it in this minute.
    fn die(run: &mut Run, minute: i64) {
        run.deaths += 1;
        run.moments.push(Moment { at: (minute * MINUTE - run.started) as u32, what: Happened::Death });
    }

    fn played(runs: &[Run], is_inside: bool) -> Played {
        let inside_since = runs.last().filter(|_| is_inside).map(|run| run.ended);
        Played { runs: runs.to_vec(), is_inside, inside_since, tells_deaths: true, ..Played::default() }
    }

    fn of(looks: &[Look], runs: &[Run], is_inside: bool) -> Option<Gain> {
        Gain::of(looks, &played(runs, is_inside))
    }

    fn close(one: f64, other: f64) -> bool {
        (one - other).abs() < 1e-3
    }

    #[test]
    fn a_gain_tells_what_a_map_brings_and_how_many_more_it_takes() {
        let runs = [map(2, 6), map(7, 11), map(20, 24), map(25, 29)];
        let looks = [look(0, 95.1), look(30, 95.3)];
        let gain = of(&looks, &runs, false).unwrap();
        assert!(close(gain.levels(), 0.2) && close(gain.per_map().unwrap(), 0.05), "{gain:?}");
        // Four maps of four minutes, three breaks of one or two, five of the long one, and one at the end.
        assert_eq!((gain.maps, gain.seconds), (4, (2 + 4 + 1 + 4 + 5 + 4 + 1 + 4 + 1) * 60));
        let (maps, seconds) = gain.to_next().unwrap();
        assert!((14..=15).contains(&maps) && close(seconds as f64 / 60.0, 26.0 * 3.5), "{maps} {seconds}");
        assert!(close(gain.per_hour().unwrap() / gain.points() as f64, 60.0 / 26.0));
    }

    #[test]
    fn two_looks_with_no_map_between_them_are_one() {
        let runs = [map(2, 6), map(7, 11)];
        assert_eq!(of(&[look(0, 95.1)], &runs, false), None);
        assert_eq!(of(&[look(12, 95.1), look(13, 95.1)], &runs, false), None);
        let gain = of(&[look(0, 95.1), look(12, 95.3), look(13, 95.3)], &runs, false).unwrap();
        assert_eq!((gain.from.at, gain.maps), (0, 2));
        // Only the map that was played since the last look counts.
        assert_eq!(of(&[look(0, 95.1), look(7, 95.2), look(13, 95.3)], &runs, false).unwrap().maps, 1);
        // The player is still in it, so its end is not known yet.
        let going = [map(2, 6), Run { is_map: true, started: 7 * MINUTE, ended: 7 * MINUTE, ..Run::default() }];
        let looks = [look(0, 95.1), look(8, 95.2), look(11, 95.3)];
        assert_eq!(of(&looks, &going, true).map(|gain| (gain.maps, gain.seconds)), Some((1, 180)));
    }

    #[test]
    fn a_second_press_tells_the_same_as_the_first_one() {
        let going = [map(2, 6), Run { is_map: true, started: 7 * MINUTE, ended: 7 * MINUTE, ..Run::default() }];
        let gain = of(&[look(0, 95.1), look(8, 95.2), look(9, 95.2)], &going, true).unwrap();
        assert_eq!((gain.from.at, gain.maps), (0, 1), "the map the player is in has not brought it");
    }

    #[test]
    fn nobody_plays_while_the_player_is_away() {
        // An hour of dinner in the middle of the first map, which took four minutes.
        let runs = [Run { seconds: 240, ..map(2, 66) }, map(67, 71)];
        let gain = of(&[look(0, 95.1), look(72, 95.3)], &runs, false).unwrap();
        assert_eq!(gain.seconds, (2 + 4 + 5 + 1 + 4 + 1) * 60);
    }

    #[test]
    fn a_death_takes_experience_and_no_level() {
        let mut runs = [map(2, 6)];
        die(&mut runs[0], 5);
        let gain = of(&[look(0, 95.3), look(7, 95.2)], &runs, false).unwrap();
        assert!(close(gain.levels(), -0.1) && gain.points() < 0 && gain.deaths == 1);
        assert_eq!((gain.per_map(), gain.per_hour(), gain.to_next()), (None, None, None));
    }

    #[test]
    fn a_death_that_was_told_already_is_not_told_again() {
        let mut runs = [map(2, 10), map(11, 15)];
        die(&mut runs[0], 5);
        let told = |looks: &[Look], runs: &[Run]| of(looks, runs, false).map(|gain| (gain.maps, gain.deaths));
        assert_eq!(told(&[look(0, 95.3), look(6, 95.2)], &runs), Some((1, 1)));
        assert_eq!(told(&[look(0, 95.3), look(6, 95.2), look(10, 95.3)], &runs), Some((1, 0)));
        assert_eq!(told(&[look(0, 95.3), look(6, 95.2), look(16, 95.4)], &runs), Some((2, 0)));
        // The player dies once more in the same map, after they have looked.
        die(&mut runs[0], 8);
        assert_eq!(told(&[look(0, 95.3), look(6, 95.2), look(10, 95.1)], &runs), Some((1, 1)));
        assert_eq!(told(&[look(0, 95.3), look(10, 95.1)], &runs), Some((1, 2)));
        assert_eq!(told(&[look(0, 95.3), look(10, 95.1), look(16, 95.2)], &runs), Some((1, 0)));
    }

    #[test]
    fn a_death_while_the_player_was_away_is_told_once() {
        let mut reader = Reader::default();
        reader.read(0, Event::Area { id: "MapAugury", level: 80, seed: 7 });
        reader.read(1, Event::Loaded);
        // They have looked and gone to the door, and the game notices it a quarter of an hour later.
        reader.read(8 * MINUTE, Event::Died("Me"));
        reader.read(20 * MINUTE, Event::Idle(true));
        reader.read(30 * MINUTE, Event::Idle(false));
        let told = |looks: &[Look]| Gain::of(looks, &reader.played).map(|gain| (gain.points() < 0, gain.deaths));
        let looks = [look(3, 95.2), look(5, 95.3), look(31, 95.2), look(35, 95.3)];
        assert_eq!([2, 3, 4].map(|count| told(&looks[..count])), [Some((false, 0)), Some((true, 1)), Some((false, 0))]);
        let since = |looks: &[Look]| Road::of(looks, &reader.played).unwrap().deaths_since;
        assert_eq!([2, 3].map(|count| since(&looks[..count])), [1, 0]);
    }

    #[test]
    fn a_death_before_a_long_silence_is_told_once() {
        let mut reader = Reader::default();
        reader.read(0, Event::Area { id: "MapAugury", level: 80, seed: 7 });
        reader.read(1, Event::Loaded);
        // They have looked after it, and then the computer has slept.
        reader.read(5 * MINUTE, Event::Died("Me"));
        reader.read(60 * MINUTE, Event::Other);
        let deaths = |looks: &[Look]| Gain::of(looks, &reader.played).map(|gain| gain.deaths);
        let looks = [look(3, 95.3), look(6, 95.2), look(65, 95.3)];
        assert_eq!([2, 3].map(|count| deaths(&looks[..count])), [Some(1), Some(0)]);
        assert_eq!(Road::of(&looks[..2], &reader.played).unwrap().deaths_since, 0);
    }

    #[test]
    fn a_map_entered_once_more_after_two_looks_was_not_played_between_them() {
        let mut played = played(&[map(2, 6)], false);
        let looks = [look(7, 95.3), look(12, 95.3)];
        let told = |played: &Played| (Gain::of(&looks, played), Gain::since(&looks, played, 0));
        assert_eq!(told(&played), (None, None));
        (played.is_inside, played.inside_since) = (true, Some(13 * MINUTE));
        assert_eq!(told(&played), (None, None), "nothing was gained in no map");
        (played.is_inside, played.inside_since) = (false, None);
        played.runs[0] = Run { stays: vec![(2 * MINUTE, 6 * MINUTE), (13 * MINUTE, 16 * MINUTE)], seconds: 7 * 60, ..map(2, 16) };
        assert_eq!(told(&played), (None, None));
        // A look after that is another matter.
        assert_eq!(Gain::of(&[looks[1], look(17, 95.4)], &played).map(|gain| gain.maps), Some(1));
    }

    #[test]
    fn a_look_tells_the_same_whatever_the_player_does_after_it() {
        let before = [map(2, 6), map(7, 11)];
        let and = |run: Run| [&before[..], &[run]].concat();
        // They look after two minutes in the third map.
        let looks = [look(0, 95.1), look(15, 95.3)];
        let going = Run { started: 13 * MINUTE, ended: 13 * MINUTE, is_map: true, ..Run::default() };
        let gain = of(&looks, &and(going), true).unwrap();
        assert_eq!((gain.maps, gain.seconds), (2, (2 + 4 + 1 + 4 + 2 + 2) * 60));
        // Then nobody was there for an hour in the middle of the map, and now it is finished.
        let left = Run { stays: vec![(13 * MINUTE, 20 * MINUTE), (80 * MINUTE, 85 * MINUTE)], seconds: 12 * 60, ..map(13, 85) };
        assert_eq!(of(&looks, &and(left), false), Some(gain));
        // They had pressed twice.
        assert_eq!(of(&[looks[0], look(14, 95.3), looks[1]], &and(map(13, 18)), false), Some(gain));

        // They look in the hideout, and go back into the same map after that.
        let looks = [look(0, 95.1), look(80, 95.3)];
        let gain = of(&looks, &and(map(13, 16)), false).unwrap();
        assert_eq!((gain.maps, gain.seconds), (3, (2 + 4 + 1 + 4 + 2 + 3 + 5) * 60));
        let back = Run { ended: 90 * MINUTE, ..map(13, 16) };
        assert_eq!(of(&looks, &and(back), true), Some(gain));
        let left = Run { stays: vec![(13 * MINUTE, 16 * MINUTE), (90 * MINUTE, 99 * MINUTE)], seconds: 12 * 60, ..map(13, 99) };
        assert_eq!(of(&looks, &and(left), false), Some(gain));
    }

    #[test]
    fn a_new_level_is_a_part_of_the_gain() {
        let gain = of(&[look(0, 95.9), look(7, 96.1)], &[map(2, 6)], false).unwrap();
        assert!(close(gain.levels(), 0.2) && gain.per_map().unwrap() > 0.19);
    }

    #[test]
    fn after_the_last_level_there_is_no_next_one() {
        let last = Look { at: 7 * MINUTE, experience: Experience::new(4_250_334_444).unwrap() };
        let gain = of(&[look(0, 99.9), last], &[map(2, 6)], false).unwrap();
        assert!(close(gain.levels(), 0.1) && gain.per_map().is_none() && gain.to_next().is_none());
    }

    #[test]
    fn another_character_is_not_compared() {
        let runs = [map(2, 6), map(7, 11)];
        for other in [30.5, 94.0, 97.0] {
            assert_eq!(of(&[look(0, other), look(12, 95.3)], &runs, false), None, "{other}");
        }
        // The one before it was the same again.
        assert_eq!(of(&[look(0, 95.1), look(6, 30.5), look(12, 95.3)], &runs, false).unwrap().maps, 2);
    }

    /// These levels were reached in this minute by the character with this number.
    fn with_levels(runs: &[Run], levels: &[(i64, u32, u32)]) -> Played {
        let reached = |(minute, level, who): &(i64, u32, u32)| Reached { level: *level, at: minute * MINUTE, who: *who };
        Played { levels: levels.iter().map(reached).collect(), ..played(runs, false) }
    }

    /// The first two maps are those of one character, and the others those of another one.
    fn of_two() -> Vec<Run> {
        [map(2, 6), map(7, 11), map(15, 19), map(20, 24), map(26, 30)]
            .into_iter()
            .zip([0, 0, 1, 1, 1])
            .map(|(run, who)| Run { who: Some(who), ..run })
            .collect()
    }

    #[test]
    fn a_character_of_nearly_the_same_level_is_not_compared_when_the_log_knows_it() {
        // The first one is at 92.9, and the other one at 93.4 after two maps, which is not too much for them.
        let looks = [look(12, 92.9), look(25, 93.4)];
        assert!(of(&looks, &[map(15, 19), map(20, 24)], false).is_some(), "without the log nothing tells them apart");
        for levels in [
            &[(-90, 92, 0), (-50, 93, 1)][..], // both have got their level in the last days
            &[(-50, 93, 1)],                   // or only the one that is played now
            &[(-90, 92, 0)],                   // or only the one before it
            &[(-90, 92, 0), (17, 93, 1)],      // or the other one has just got it
            &[(28, 94, 1), (-90, 92, 0)],      // or much later
            &[(-90, 91, 0), (-80, 92, 0), (-50, 93, 1)],
        ] {
            assert_eq!(Gain::of(&looks, &with_levels(&of_two(), levels)), None, "{levels:?}");
        }
        // One and the same has got a new level in between, and the log may know nothing older.
        for levels in [&[(17, 93, 1)][..], &[(-90, 92, 1), (17, 93, 1)]] {
            assert_eq!(Gain::of(&looks, &with_levels(&of_two(), levels)).map(|gain| gain.maps), Some(2), "{levels:?}");
        }
        // Then it is compared with itself.
        let looks = [look(12, 92.9), look(14, 93.4), look(25, 93.5)];
        let played = with_levels(&of_two(), &[(-90, 92, 0), (-50, 93, 1)]);
        assert_eq!(Gain::of(&looks, &played).map(|gain| (gain.from.at, gain.maps)), Some((14 * MINUTE, 2)));
        assert_eq!(Gain::since(&looks, &played, 0).map(|gain| (gain.from.at, gain.maps)), Some((14 * MINUTE, 2)));
    }

    #[test]
    fn of_two_characters_with_the_same_level_the_one_that_was_played_is_looked_at() {
        let played = with_levels(&of_two(), &[(-90, 93, 0), (-50, 93, 1)]);
        assert_eq!(Gain::of(&[look(12, 93.1), look(25, 93.4)], &played), None);
        assert_eq!(Gain::of(&[look(5, 93.0), look(12, 93.1)], &played).map(|gain| gain.maps), Some(2));
    }

    #[test]
    fn a_session_does_not_begin_with_a_look_at_another_character() {
        // Nobody has got a level, or the game is not in English. Nothing was played between the second look and the third.
        let (runs, looks) = (
            of_two().into_iter().map(|run| Run { who: None, ..run }).collect::<Vec<_>>(),
            [look(1, 92.8), look(12, 92.9), look(13, 93.4), look(31, 93.5)],
        );
        let gain = Gain::since(&looks, &played(&runs, false), 0).unwrap();
        assert!((gain.from.at, gain.maps) == (13 * MINUTE, 3) && close(gain.levels(), 0.1), "{gain:?}");
        // It is the same when the other one has more.
        let looks = [look(1, 93.6), look(12, 93.7), look(13, 93.4), look(31, 93.5)];
        assert_eq!(Gain::since(&looks, &played(&runs, false), 0).map(|gain| gain.from.at), Some(13 * MINUTE));
        // One that has nothing to begin with has no gain.
        assert_eq!(Gain::since(&looks[..3], &played(&runs, false), 0), None);
    }

    #[test]
    fn who_has_not_died_has_not_lost_anything() {
        let (runs, looks) = ([map(2, 6)], [look(0, 93.6), look(7, 93.4)]);
        assert_eq!(of(&looks, &runs, false), None, "this is another character");
        let silent = Played { tells_deaths: false, ..played(&runs, false) };
        assert!(Gain::of(&looks, &silent).unwrap().points() < 0, "nobody knows whether the player has died");
    }

    #[test]
    fn the_gain_of_a_session_has_nothing_older_in_it() {
        let runs = [map(2, 6), map(300, 304), map(305, 309), map(310, 314)];
        let gain = |looks: &[Look]| Gain::since(looks, &played(&runs, false), 300 * MINUTE).map(|gain| (gain.from.at / MINUTE, gain.maps));
        // The one after the last map of the other session is as good as one at the beginning of this one.
        assert_eq!(gain(&[look(0, 95.1), look(7, 95.2), look(305, 95.3), look(315, 95.5)]), Some((7, 3)));
        assert_eq!(gain(&[look(0, 95.1), look(305, 95.3), look(315, 95.5)]), Some((305, 2)));
        assert_eq!(gain(&[look(0, 95.1), look(315, 95.5)]), None);
        assert_eq!(gain(&[look(0, 95.1), look(7, 95.2)]), None, "nobody has looked in this one");
    }

    #[test]
    fn numbers_are_as_exact_as_it_matters() {
        assert_eq!([0.286, -0.063, 0.0042, 1.688].map(percent), ["28.6%", "-6.3%", "0.42%", "168.8%"]);
        assert_eq!(
            [152_340_000.0, 1_234_000_000.0, 8_400_000.0, 999.0].map(|points| short(points, 1)),
            ["152.3 M", "1.2 B", "8.4 M", "999"]
        );
        assert_eq!([73_120_400.0, 8_400_000.0, 12_345.0].map(|points| short(points, 0)), ["73 M", "8.4 M", "12 k"]);
    }

    #[test]
    fn what_is_not_a_map_counts_only_as_time() {
        let runs = [map(2, 6), Run { is_map: false, ..map(7, 11) }];
        let gain = of(&[look(0, 95.1), look(12, 95.3)], &runs, false).unwrap();
        assert_eq!((gain.maps, gain.seconds), (1, 12 * 60));
        let gain = of(&[look(6, 95.1), look(12, 95.3)], &runs, false).unwrap();
        assert_eq!((gain.maps, gain.per_map(), gain.to_next().map(|(maps, _)| maps)), (0, None, Some(0)));
        assert!(gain.per_hour().is_some());
    }
}
