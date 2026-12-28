//! From the lines of the log to the maps that were played.
//!
//! A map is known by its area together with the seed it was made from: both stay the same however often the player leaves
//! it and comes back, and no other map has them. Its clock runs only while the player is in it, and in what is entered
//! straight from it, such as the depths of an abyss.
//!
//! Nothing in the log tells that a map is finished. So this is the time in the map, and not the time to clear it. What was in
//! it is known from those who have spoken there, and whoever says nothing is not known.

use super::line::Event;
use super::{bosses, Look};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The game notices only after this long that nobody is there.
const IDLE: i64 = 15 * 60;
/// After a break this long the player has begun anew.
const BREAK: i64 = 2 * 3600;
/// The player may come back to a map after a few others: those of the friends, or something short from the hideout.
const OPEN: usize = 10;
/// Below this level it is still the campaign.
const FIRST_LEVEL: u32 = 65;

/// What the log tells about the inside of a map. Only an English game does, except for the abyss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened {
    Delirium,
    Ritual,
    /// The player has gone down into its depths.
    Abyss,
    Wisp,
    Exile(&'static str),
    /// The boss of the map has begun to speak.
    Boss,
    /// The boss has said what only a dying one says.
    Killed,
    /// The player has died.
    Death,
}

impl Happened {
    /// What a mechanic is called.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::Delirium => Some("Delirium"),
            Self::Ritual => Some("Ritual"),
            Self::Abyss => Some("Abyss"),
            Self::Wisp => Some("Azmeri wisp"),
            Self::Exile(_) => Some("Rogue exile"),
            Self::Boss | Self::Killed | Self::Death => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// What the clock of the map has shown.
    pub at: u32,
    pub what: Happened,
}

/// A character of the player has got a new level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reached {
    pub level: u32,
    pub at: i64,
    /// The number of the character. Its name is not kept.
    pub who: u32,
}

/// One map, however many times it was entered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    /// In the language of the game.
    pub name: String,
    /// That of the monsters.
    pub level: u32,
    /// When it was entered first and left last.
    pub started: i64,
    pub ended: i64,
    /// The time in it, without that when nobody was at the keyboard.
    pub seconds: u32,
    pub deaths: u32,
    /// An ordinary map. The others are towers, the last bosses, and whatever is entered from the hideout.
    pub is_map: bool,
    /// Whose area it is, or nobody when that is not known.
    pub bosses: &'static [&'static str],
    /// From when to when the player was in it. The time of all of them is that of the map.
    pub stays: Vec<(i64, i64)>,
    /// How much of the time was spent in the depths of an abyss.
    pub below: u32,
    /// From the first to the last one.
    pub moments: Vec<Moment>,
    /// The character that has played it. Known only if it has got a level before the player logged out.
    pub who: Option<u32>,
}

impl Run {
    /// Nothing tells that another character has played it.
    pub(crate) fn is_of(&self, who: Option<u32>) -> bool {
        self.who.is_none() || self.who == who
    }

    /// From when to when the player was in it, with the pauses: they begin at the last line of the log or the last key, and the
    /// player may have looked at the experience after that. `inside_since` belongs to the run the player is in now.
    pub(crate) fn times<'a>(&'a self, inside_since: Option<i64>, played: &'a Played) -> impl Iterator<Item = (i64, i64)> + 'a {
        let stays = self.stays.iter().map(|(from, to)| (*from, played.back(*to)));
        stays.chain(inside_since.map(|since| (since, i64::MAX)))
    }

    /// The player was in it at this moment, and not only before and after it.
    pub(crate) fn has_player(&self, at: i64, inside_since: Option<i64>, played: &Played) -> bool {
        self.times(inside_since, played).any(|(from, to)| (from..=to).contains(&at))
    }

    /// When the player has died in it. The moments are those of its clock, which does not run all the time. `inside_since`
    /// belongs to the run the player is in.
    pub(crate) fn deaths_at(&self, inside_since: Option<i64>) -> impl Iterator<Item = i64> + '_ {
        let deaths = self.moments.iter().filter(|moment| moment.what == Happened::Death);
        deaths.map(move |moment| {
            let mut left = moment.at as i64;
            for (from, to) in &self.stays {
                if left <= to - from {
                    return from + left;
                }
                left -= to - from;
            }
            inside_since.unwrap_or(self.ended) + left
        })
    }
}

/// All that is known about the maps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Played {
    /// In the order in which they were left last.
    pub runs: Vec<Run>,
    /// The player is in the last of them.
    pub is_inside: bool,
    /// Its clock runs since then. It stands still while the area is loaded, and while nobody is at the keyboard.
    pub inside_since: Option<i64>,
    /// Only the sentences of an English game are known, and without them nobody knows who has died.
    pub tells_deaths: bool,
    /// When nobody was at the keyboard or the game was closed, and since when that is so now.
    pub away: Vec<(i64, i64)>,
    pub away_since: Option<i64>,
    /// When the player has come to another area the last time, whichever it is, or has left the game.
    pub moved: Option<i64>,
    /// Those of all characters of the player, in the order in which they were reached.
    pub levels: Vec<Reached>,
}

impl Played {
    /// How long the last map has taken until now.
    pub fn seconds(&self, now: i64) -> u32 {
        let going = self.inside_since.map_or(0, |since| (now - since).max(0));
        self.runs.last().map_or(0, |run| run.seconds) + going as u32
    }

    /// The end of the pause that begins at this moment, or this moment itself.
    fn back(&self, left: i64) -> i64 {
        let open = self.away_since.map(|since| (since, i64::MAX));
        let mut all = self.away.iter().copied().chain(open);
        all.find(|(since, _)| *since == left).map_or(left, |(_, back)| back)
    }

    /// Without the one the player is in.
    pub fn finished(&self) -> &[Run] {
        let count = self.runs.len() - (self.is_inside && !self.runs.is_empty()) as usize;
        &self.runs[..count]
    }

    /// How the character that has this experience got to its level. `None` when the log does not tell.
    pub(crate) fn reached_by(&self, look: &Look) -> Option<Reached> {
        let mut known = Vec::new();
        let earlier = self.levels.iter().rev().filter(|reached| reached.at <= look.at);
        // Every character has the level it has got last.
        let last = earlier.filter(|reached| {
            let is_last = !known.contains(&reached.who);
            known.push(reached.who);
            is_last
        });
        let same: Vec<&Reached> = last.filter(|reached| reached.level == look.experience.level()).collect();
        if let [_, _, ..] = same[..] {
            // More than one of them has this level, and the one that was played last is the one that is looked at.
            let run = self.runs.iter().filter(|run| run.started <= look.at).max_by_key(|run| run.started);
            if let Some(playing) = same.iter().find(|reached| run.is_some_and(|run| run.who == Some(reached.who))) {
                return Some(**playing);
            }
        }
        same.first().map(|reached| **reached)
    }

    /// Those of the last time.
    pub fn session(&self) -> &[Run] {
        sessions(&self.runs).next().unwrap_or_default()
    }

    /// Nobody has played for so long that the next map will be the first of another session.
    pub fn is_over(&self, now: i64) -> bool {
        self.inside_since.is_none() && self.runs.last().is_none_or(|run| now - run.ended >= BREAK)
    }
}

/// The runs of every time the player has sat down to play, from the last one to the first.
pub fn sessions(runs: &[Run]) -> impl Iterator<Item = &[Run]> {
    runs.chunk_by(|before, after| after.started - before.ended < BREAK).rev()
}

/// Those that were left at this moment or later.
pub fn since(runs: &[Run], moment: i64) -> &[Run] {
    &runs[runs.partition_point(|run| run.ended < moment)..]
}

/// How long a map usually takes: as many were quicker as were slower. A few long ones change nothing in it.
pub fn usual<'a>(runs: impl IntoIterator<Item = &'a Run>) -> Option<u32> {
    middle(runs.into_iter().filter(|run| run.is_map).map(|run| run.seconds).collect())
}

pub(crate) fn middle(mut all: Vec<u32>) -> Option<u32> {
    all.sort_unstable();
    let middle = all.len() / 2;
    match all.len() {
        0 => None,
        count if count % 2 == 0 => Some((all[middle - 1] + all[middle]) / 2),
        _ => Some(all[middle]),
    }
}

/// The maps whose monsters have this level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub level: u32,
    pub maps: usize,
    pub usual: u32,
    /// How many of them have killed the player.
    pub deadly: usize,
}

/// From the highest level to the lowest one.
pub fn by_level(runs: &[Run]) -> Vec<Level> {
    let mut levels: BTreeMap<u32, Vec<&Run>> = BTreeMap::new();
    for run in runs.iter().filter(|run| run.is_map) {
        levels.entry(run.level).or_default().push(run);
    }
    let sum = |(level, runs): (u32, Vec<&Run>)| Level {
        level,
        maps: runs.len(),
        usual: usual(runs.iter().copied()).unwrap_or_default(),
        deadly: runs.iter().filter(|run| run.deaths > 0).count(),
    };
    levels.into_iter().rev().map(sum).collect()
}

/// What kind of an area it is.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// `true` for an ordinary map.
    Map(bool),
    /// A hideout, a town or the campaign: nothing is played there that counts.
    Rest,
    /// A part of the map it was entered from, or something of its own.
    Other,
}

fn place(id: &str) -> Place {
    let is_town = id.to_ascii_lowercase().ends_with("_town");
    let is_campaign = matches!(id.as_bytes(), [b'G' | b'P', b'0'..=b'9', ..]);
    // The Well of Souls, the Monastery of the Keepers and Hilda's Campsite are places to change items and to talk, not to
    // play. The towers of the monastery begin with the same word, and there are fights in them.
    let is_peaceful = matches!(id, "Abyss_Pinnacle" | "ChayulaLeague" | "Map_HildaCampsite");
    if id.starts_with("Hideout") || is_peaceful || id.ends_with("_Claimable") || is_town || is_campaign {
        Place::Rest
    } else if id.starts_with("Map") {
        // The reactors are the gateways of a quest, and the halls of the Mothersoul belong to it too.
        let is_special = ["MapUberBoss", "MapUniqueReactor", "MapMothersoul"].iter().any(|start| id.starts_with(start));
        Place::Map(!is_special && !id.contains("Tower"))
    } else {
        Place::Other
    }
}

/// Where the player is.
#[derive(Default)]
struct Stay {
    /// It counts for the last run.
    counts: bool,
    /// It is the map itself, and nobody has said yet what it is called.
    is_nameless: bool,
    is_loaded: bool,
    /// The game has noticed that nobody is there. Only another area or a key ends that.
    is_idle: bool,
    /// These are the depths of an abyss.
    is_below: bool,
}

/// Somebody has got a new level. It may still turn out that this was not the player.
struct Grown {
    name: String,
    login: u32,
    level: u32,
    at: i64,
}

/// Reads the log line by line.
#[derive(Default)]
pub(crate) struct Reader {
    pub played: Played,
    /// Something is different from what it was.
    pub changed: bool,
    /// The area of every run, the seed, and the login in which it was entered first.
    areas: Vec<(String, u32, u32)>,
    stay: Stay,
    /// The player has come here straight from the last run.
    is_near: bool,
    /// Others who were seen. Their names are never told to anybody.
    others: HashSet<String>,
    /// Who has died in which run, which is known by the moment it was entered. The one who was there first is seen only when
    /// they leave, or even later in another map. There are no more of them than deaths in the runs.
    fallen: Vec<(i64, String)>,
    grown: Vec<Grown>,
    /// How many times the player has logged in. In between it is always the same character.
    login: u32,
    /// When the player has come to this area.
    came: i64,
    /// The moment of the last line. After a crash nothing else tells when it was.
    pub at: i64,
}

impl Reader {
    pub fn read(&mut self, at: i64, event: Event) {
        // The computer has slept, or the game has not told in English that nobody was there. If it does tell, it knows better.
        // And when it has been started again, it was over at the last line before that.
        let is_silent = at - self.at > IDLE && !matches!(event, Event::Idle(true) | Event::Start);
        if is_silent && self.at > 0 && self.played.away_since.is_none() {
            self.go_away(self.at);
            self.come_back(at);
        }
        if let Some(since) = self.played.inside_since.filter(|_| is_silent) {
            self.stop(self.at.max(since));
            self.go_on(at);
        }
        match event {
            Event::Other => {}
            Event::Start => self.end(),
            Event::Area { id, level, seed } => self.enter(at, id, level, seed),
            Event::Loaded => {
                // The name has come a second or two before that.
                if !std::mem::replace(&mut self.stay.is_loaded, true) && self.played.inside_since.is_some() {
                    self.played.inside_since = Some(at);
                    self.changed = true;
                }
                self.go_on(at);
            }
            Event::Name(name) => {
                self.go_on(at); // before June 2026 the game did not tell when the loading screen was gone
                if std::mem::take(&mut self.stay.is_nameless) {
                    if let Some(run) = self.played.runs.last_mut() {
                        run.name = name.into();
                        self.changed = true;
                    }
                }
            }
            Event::Leaving => self.leave(at),
            Event::Gone => {
                self.leave(at);
                self.is_near = false;
                self.login += 1;
                self.go_away(at);
                self.move_on(at);
            }
            Event::Seen(name) => {
                self.speaks_english();
                if !self.others.contains(name) {
                    self.others.insert(name.into());
                    self.take_back(name);
                    self.grown.retain(|grown| grown.name != name);
                    self.tell_levels();
                }
            }
            Event::Died(name) => {
                self.speaks_english();
                if self.stay.counts && !self.others.contains(name) {
                    if let Some(run) = self.played.runs.last_mut() {
                        run.deaths += 1;
                        self.fallen.push((run.started, name.into()));
                        self.note(at, Happened::Death);
                    }
                }
            }
            Event::Grown(name, level) => {
                self.speaks_english();
                if !self.others.contains(name) {
                    self.grown.push(Grown { name: name.into(), login: self.login, level, at });
                    self.tell_levels();
                }
            }
            Event::Speaks(voice) => {
                if let Some((id, ..)) = self.areas.last().filter(|_| self.stay.counts) {
                    if voice.is_boss_of(id) {
                        self.note(at, if voice.is_last { Happened::Killed } else { Happened::Boss });
                    } else if let Some(met) = voice.met {
                        self.note(at, met);
                    }
                }
            }
            Event::Idle(true) => {
                self.speaks_english();
                // Whoever has come to another area was there.
                self.go_away((at - IDLE).max(self.came));
                if let Some(since) = self.played.inside_since {
                    self.stop((at - IDLE).max(since));
                }
                self.stay.is_idle = true;
            }
            Event::Idle(false) => {
                self.stay.is_idle = false;
                self.come_back(at);
                self.go_on(at);
            }
        }
        self.at = at;
    }

    /// The game is not running any more. It has not said when it stopped, so that was at its last line.
    pub fn end(&mut self) {
        self.leave(self.at);
        self.is_near = false;
        self.login += 1;
        self.go_away(self.at);
    }

    fn move_on(&mut self, at: i64) {
        self.changed |= self.played.moved.replace(at) != Some(at);
    }

    fn go_away(&mut self, since: i64) {
        if self.played.away_since.is_none() {
            // The game notices late that nobody is there, and then this may reach back into the time before the last line.
            let back = self.played.away.last().map_or(since, |(_, back)| *back);
            self.played.away_since = Some(since.max(back));
            self.changed = true;
        }
    }

    fn come_back(&mut self, at: i64) {
        if let Some(since) = self.played.away_since.take() {
            self.played.away.push((since, at));
            self.changed = true;
        }
    }

    /// Writes down what has happened in the last run, if that is something new.
    fn note(&mut self, at: i64, what: Happened) {
        let at = self.played.seconds(at);
        let Some(run) = self.played.runs.last_mut() else { return };
        match what {
            Happened::Death => {}
            // Some of them come back once more, so only the last time was their death.
            Happened::Killed => run.moments.retain(|moment| moment.what != what),
            _ if run.moments.iter().any(|moment| moment.what == what) => return,
            _ => {}
        }
        run.moments.push(Moment { at, what });
        self.changed = true;
    }

    /// The deaths of this one were not those of the player, in whichever run they were.
    fn take_back(&mut self, name: &str) {
        while let Some(number) = self.fallen.iter().rposition(|(_, fallen)| fallen == name) {
            let (started, _) = self.fallen[number];
            // The run has the deaths in the same order, and those before this one are not needed to find it.
            let later = self.fallen[number + 1..].iter().filter(|(run, _)| *run == started).count();
            self.fallen.remove(number);
            let Some(run) = self.played.runs.iter_mut().rev().find(|run| run.started == started) else { continue };
            let mut deaths = (0..run.moments.len()).rev().filter(|i| run.moments[*i].what == Happened::Death);
            if let Some(moment) = deaths.nth(later) {
                run.moments.remove(moment);
            }
            run.deaths = run.deaths.saturating_sub(1);
            self.changed = true;
        }
    }

    /// Works out which of those who have got a level were characters of the player, and who has played which run.
    fn tell_levels(&mut self) {
        let mut logins: HashMap<&str, HashSet<u32>> = HashMap::new();
        for grown in &self.grown {
            logins.entry(&grown.name).or_default().insert(grown.login);
        }
        // Only one of them in every login. The player is in more of them than a friend whom nobody has seen coming or
        // leaving, and when that does not tell it, was there first.
        let mut players: HashMap<u32, &str> = HashMap::new();
        for grown in &self.grown {
            let player = players.entry(grown.login).or_insert(&grown.name);
            if logins[grown.name.as_str()].len() > logins[*player].len() {
                *player = &grown.name;
            }
        }
        let mut names: Vec<&str> = Vec::new();
        let mut levels: Vec<Reached> = Vec::new();
        for Grown { name, level, at, .. } in self.grown.iter().filter(|grown| players[&grown.login] == grown.name) {
            let number = names.iter().position(|known| known == name).unwrap_or(names.len());
            if number == names.len() {
                names.push(name);
            }
            let who = number as u32;
            // Before that another character had this name.
            if levels.iter().any(|reached| reached.who == who && reached.level >= *level) {
                levels.retain(|reached| reached.who != who);
            }
            levels.push(Reached { level: *level, at: *at, who });
        }
        for (run, (_, _, login)) in self.played.runs.iter_mut().zip(&self.areas) {
            let player = players.get(login);
            let who = player.and_then(|player| names.iter().position(|name| name == player)).map(|number| number as u32);
            self.changed |= std::mem::replace(&mut run.who, who) != who;
        }
        if self.played.levels != levels {
            self.played.levels = levels;
            self.changed = true;
        }
    }

    fn speaks_english(&mut self) {
        self.changed |= !std::mem::replace(&mut self.played.tells_deaths, true);
    }

    fn enter(&mut self, at: i64, id: &str, level: u32, seed: u32) {
        self.leave(at);
        self.come_back(at);
        self.move_on(at);
        self.came = at;
        let count = self.areas.len();
        let same = (count.saturating_sub(OPEN)..count).rev().find(|run| self.areas[*run].0 == id && self.areas[*run].1 == seed);
        let place = place(id);
        let counts = match place {
            Place::Rest => false,
            Place::Map(_) => level >= FIRST_LEVEL,
            Place::Other => self.is_near || same.is_some() || level >= FIRST_LEVEL,
        };
        let is_part = place == Place::Other && self.is_near;
        self.stay = Stay { counts, is_below: is_part && id.starts_with("Abyss_"), ..Stay::default() };
        self.changed |= std::mem::replace(&mut self.played.is_inside, counts) != counts;
        match same {
            _ if !counts || is_part => {}
            Some(run) if run + 1 == count => {}
            Some(run) => {
                // It goes on, and everything is about the last one.
                self.areas[run..].rotate_left(1);
                self.played.runs[run..].rotate_left(1);
                self.played.runs[count - 1].ended = at;
                self.changed = true;
            }
            None => {
                self.areas.push((id.into(), seed, self.login));
                self.stay.is_nameless = true;
                let is_map = place == Place::Map(true);
                self.played.runs.push(Run { level, started: at, ended: at, is_map, bosses: bosses::of(id), ..Run::default() });
                self.tell_levels();
                self.changed = true;
            }
        }
        self.is_near = counts;
        if self.stay.is_below {
            self.note(at, Happened::Abyss);
        }
    }

    /// The clock runs from now on, if it does not already and this is a place where it should.
    fn go_on(&mut self, at: i64) {
        if self.stay.counts && !self.stay.is_idle && self.played.inside_since.is_none() {
            self.played.inside_since = Some(at);
            self.changed = true;
        }
    }

    fn stop(&mut self, at: i64) {
        let Some(since) = self.played.inside_since.take() else { return };
        if let Some(run) = self.played.runs.last_mut() {
            let seconds = (at - since).max(0) as u32;
            run.seconds += seconds;
            run.below += if self.stay.is_below { seconds } else { 0 };
            run.ended = at.max(since);
            // Even if it took no time: the pause after it belongs to it.
            run.stays.push((since, run.ended));
            // Somebody has spoken after the player had gone.
            run.moments.iter_mut().for_each(|moment| moment.at = moment.at.min(run.seconds));
        }
        self.changed = true;
    }

    /// `is_near` stays as it is: the next area may be a part of this one.
    fn leave(&mut self, at: i64) {
        self.stop(at);
        self.stay = Stay::default();
        self.changed |= std::mem::take(&mut self.played.is_inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{line, Experience};

    const AUGURY: &str = "Generating level 80 area \"MapAugury\" with seed 7";
    const BLUFF: &str = "Generating level 79 area \"MapBluff\" with seed 8";
    const HIDEOUT: &str = "Generating level 65 area \"HideoutFelled\" with seed 1";
    const LEAVING: &str = "Got Instance Details from login server";
    const LOGIN: &str = "Async connecting to fra02.login.pathofexile2.com:20481";
    const LOADED: &str = "[LOADING SCREEN] (Somewhere) Duration = 1.5 seconds";
    const DEATH: &str = ": Player has been slain.";

    /// The lines with the minutes and the seconds after eight in the evening.
    fn read(lines: &[(&str, &str)]) -> Played {
        let mut reader = Reader::default();
        for (time, words) in lines {
            let line = match *words {
                "start" => format!("2026/12/24 20:{time} ***** LOG FILE OPENING *****"),
                words => format!("2026/12/24 20:{time} 1000 abc [INFO Client 5] {words}"),
            };
            let (at, event) = line::read(&line).unwrap();
            reader.read(at, event);
        }
        reader.played
    }

    /// The level, the time and the deaths of every run.
    fn short(played: &Played) -> Vec<(u32, u32, u32)> {
        played.runs.iter().map(|run| (run.level, run.seconds, run.deaths)).collect()
    }

    #[test]
    fn every_new_area_is_noticed_and_not_only_a_map() {
        let moved = |lines: &[(&str, &str)]| {
            let played = read(lines);
            played.moved.map(|at| at - line::read("2026/12/24 20:00:00 x").unwrap().0)
        };
        let mut lines = vec![("00:00", LOADED), ("00:05", "[SCENE] Set Source [Atlas]")];
        assert_eq!(moved(&lines), None);
        for (time, words, seconds) in [("01:00", HIDEOUT, 60), ("02:00", AUGURY, 120), ("03:00", HIDEOUT, 180), ("04:00", LOGIN, 240)] {
            lines.push((time, words));
            assert_eq!(moved(&lines), Some(seconds), "{words}");
        }
    }

    #[test]
    fn a_map_takes_the_time_in_it_and_not_that_in_the_hideout() {
        let played = read(&[
            ("00:00", LEAVING),
            ("00:01", AUGURY),
            ("00:01", "[SCENE] Set Source [(null)]"),
            ("00:01", "[SCENE] Set Source [Augury]"),
            ("00:03", LOADED),
            ("01:00", "[SCENE] Set Source [Atlas]"),
            ("02:03", LEAVING),
            ("02:04", HIDEOUT),
            ("02:05", LOADED),
            ("02:05", "[SCENE] Set Source [Felled Hideout]"),
            ("05:00", LEAVING),
            ("05:01", AUGURY),
            ("05:02", LOADED),
            ("06:02", LEAVING),
            ("06:03", HIDEOUT),
            ("06:04", LOADED),
        ]);
        assert_eq!(short(&played), [(80, 180, 0)]);
        assert_eq!((played.runs[0].name.as_str(), played.runs[0].is_map, played.inside_since), ("Augury", true, None));
        assert_eq!(played.runs[0].ended - played.runs[0].started, 361);
        assert_eq!((played.seconds(i64::MAX), played.finished().len()), (180, 1), "it does not go on in the hideout");
    }

    #[test]
    fn the_clock_of_the_last_map_goes_on() {
        let played = read(&[("00:00", AUGURY), ("00:02", LOADED), ("03:00", LEAVING), ("03:01", BLUFF), ("03:02", LOADED)]);
        let since = played.inside_since.unwrap();
        assert_eq!((played.seconds(since + 70), played.seconds(since - 5)), (70, 0));
        assert_eq!((short(&played), played.finished().len()), (vec![(80, 178, 0), (79, 0, 0)], 1));
    }

    #[test]
    fn a_session_is_over_after_a_long_break() {
        let mut played = read(&[("00:00", AUGURY), ("00:00", LOADED), ("03:00", LEAVING)]);
        let end = played.runs[0].ended;
        assert!(!played.is_over(end + 7199) && played.is_over(end + 7200) && Played::default().is_over(end));
        played.inside_since = Some(end);
        assert!(!played.is_over(end + 9999), "the player is still in the map");
    }

    #[test]
    fn a_death_and_a_side_area_belong_to_the_map() {
        let depths = "Generating level 80 area \"Abyss_Depths1\" with seed 9";
        let lines = [
            ("00:00", AUGURY),
            ("00:00", LOADED),
            ("00:30", ": Friend has joined the area."),
            ("00:40", ": Friend has been slain."),
            ("01:00", DEATH),
            ("01:05", LEAVING),
            ("01:06", AUGURY),
            ("01:06", LOADED),
            ("02:00", LEAVING),
            ("02:01", depths),
            ("02:01", LOADED),
            ("02:02", "[SCENE] Set Source [Abyssal Depths]"),
            ("02:31", DEATH),
            ("03:01", LEAVING),
            ("03:02", AUGURY),
            ("03:02", LOADED),
            ("03:32", LEAVING),
        ];
        let played = read(&lines);
        assert_eq!(short(&played), [(80, 65 + 54 + 60 + 30, 2)]);
        assert!(played.tells_deaths && played.runs[0].name.is_empty(), "the name of the depths is not that of the map");
        // The same area entered from the hideout is something of its own, and no map.
        let played = read(&[("00:00", HIDEOUT), ("00:01", LEAVING), ("00:02", depths), ("00:02", LOADED), ("00:09", LEAVING)]);
        assert_eq!((short(&played), played.runs[0].is_map), (vec![(80, 7, 0)], false));
    }

    #[test]
    fn a_map_goes_on_after_another_one() {
        let of_a_friend = "Generating level 81 area \"MapBluff\" with seed 8";
        let played = read(&[
            ("00:00", AUGURY),
            ("00:00", LOADED),
            ("01:00", DEATH),
            ("03:00", LEAVING),
            ("03:00", HIDEOUT),
            ("04:00", of_a_friend),
            ("04:00", LOADED),
            ("05:00", LEAVING),
            ("05:00", HIDEOUT),
            ("06:00", AUGURY),
            ("06:00", LOADED),
            ("08:00", LEAVING),
        ]);
        assert_eq!(short(&played), [(81, 60, 0), (80, 180 + 120, 1)], "the one that was left last is the last one");
        assert_eq!((since(&played.runs, played.runs[1].ended).len(), played.session().len()), (1, 2));
    }

    #[test]
    fn the_death_of_one_who_was_there_first_is_taken_back() {
        let lines = [
            ("00:00", AUGURY),
            ("00:00", LOADED),
            ("01:00", ": Friend has been slain."),
            ("02:00", DEATH),
            ("03:00", ": Friend has left the area."),
            ("04:00", ": Friend has been slain."),
        ];
        assert_eq!(short(&read(&lines[..4]))[0].2, 2);
        assert_eq!(short(&read(&lines))[0].2, 1);
    }

    #[test]
    fn the_deaths_of_a_friend_are_taken_back_from_the_maps_before_too() {
        let friend = ": Friend has been slain.";
        let lines = [
            ("00:00", AUGURY),
            ("00:00", LOADED),
            ("01:00", friend),
            ("02:00", DEATH),
            ("03:00", LEAVING), // the friend stays there
            ("04:00", BLUFF),
            ("04:00", LOADED),
            ("05:00", friend),
            ("06:00", LEAVING),
            ("07:00", AUGURY),
            ("07:00", LOADED),
            ("08:00", friend),
            ("09:00", ": Friend has joined the area."),
            ("10:00", friend),
        ];
        let deaths = |lines: &[(&str, &str)]| {
            let played = read(lines);
            let moments = |run: &Run| run.moments.iter().map(|moment| moment.at).collect::<Vec<_>>();
            played.runs.iter().map(|run| (run.level, run.deaths, moments(run))).collect::<Vec<_>>()
        };
        assert_eq!(deaths(&lines[..12]), [(79, 1, vec![60]), (80, 3, vec![60, 120, 240])], "nobody has seen the friend yet");
        assert_eq!(deaths(&lines), [(79, 0, vec![]), (80, 1, vec![120])]);
        assert_eq!(deaths(&lines[..5]), [(80, 2, vec![60, 120])]);
    }

    #[test]
    fn a_computer_that_sleeps_does_not_play() {
        let gone = "Abnormal disconnect: An unexpected disconnection occurred.";
        assert_eq!(short(&read(&[("00:00", AUGURY), ("00:00", LOADED), ("02:00", "anything"), ("50:00", gone)])), [(80, 120, 0)]);
        // The game is not in English, so it is not known when the player has gone, but they are back.
        let lines = [("00:00", AUGURY), ("00:00", LOADED), ("02:00", "anything"), ("50:00", "anything"), ("51:00", LEAVING)];
        assert_eq!(short(&read(&lines)), [(80, 180, 0)]);
    }

    #[test]
    fn a_map_is_not_finished_while_it_is_loaded() {
        let played = read(&[("00:00", AUGURY), ("00:02", LOADED), ("03:00", LEAVING), ("03:01", BLUFF)]);
        assert!(played.is_inside && played.inside_since.is_none() && played.finished().len() == 1);
        let played = read(&[("00:00", AUGURY), ("00:02", LOADED), ("03:00", LEAVING), ("03:01", HIDEOUT)]);
        assert!(!played.is_inside && played.finished().len() == 1);
    }

    #[test]
    fn what_is_not_a_map_is_not_counted_as_one() {
        for (area, level, counts) in [
            ("MapAugury", 80, Some(true)),
            ("MapUberBoss_IronCitadel", 80, Some(false)),
            ("MapPrecursorTowerSwamp", 79, Some(false)),
            ("MapLostTowers", 79, Some(false)),
            ("MapUniqueReactor_02", 79, Some(false)),
            ("MapUniqueUntaintedParadise", 80, Some(true)),
            ("MapMothersoul_Female_Quest", 80, Some(false)),
            ("Sanctum_4_Foyer_3", 80, Some(false)),
            ("Conquerors_GoblinCamp_Endgame", 66, Some(false)),
            ("Conquerors_GoblinCamp", 23, None),
            ("MapHideoutShrine_Claimable", 79, None),
            ("Abyss_Pinnacle", 82, None),
            ("ChayulaLeague", 65, None),
            ("ChayulaLeague_Tower", 80, Some(false)),
            ("ChayulaLeague_TowerBoss", 80, Some(false)),
            ("Map_HildaCampsite", 65, None),
            ("HideoutFelled", 65, None),
            ("G_Endgame_Town", 65, None),
            ("P1_Town", 65, None),
            ("G3_12", 65, None),
        ] {
            let played = read(&[("00:00", &format!("Generating level {level} area \"{area}\" with seed 5")), ("00:01", LOADED)]);
            assert_eq!(played.runs.first().map(|run| run.is_map), counts, "{area}");
            assert_eq!(played.inside_since.is_some(), counts.is_some());
        }
    }

    #[test]
    fn a_crash_ends_the_clock_with_the_last_line() {
        let played = read(&[
            ("00:00", AUGURY),
            ("00:00", LOADED),
            ("01:40", "anything"),
            ("30:00", "start"),
            ("31:00", HIDEOUT),
            ("31:01", LOADED),
            ("32:00", LEAVING),
            ("32:00", AUGURY),
            ("32:00", LOADED),
            ("33:00", "Closing game gracefully"),
        ]);
        assert_eq!(short(&played), [(80, 160, 0)], "it goes on after the start of the game");
        assert_eq!(played.runs[0].stays.len(), 2);
        // Nothing else has told that the game was gone, and the player comes back on the next day.
        let lines = [("00:00", AUGURY), ("00:00", LOADED), ("01:40", "anything"), ("30:00", "start")];
        let played = read(&lines);
        assert_eq!((played.runs[0].ended - played.runs[0].started, played.away_since), (100, Some(played.runs[0].ended)));
        // Back from the login, the next area is not a part of the map.
        let depths = "Generating level 80 area \"RitualLeagueBoss\" with seed 9";
        let gone = "Abnormal disconnect: An unexpected disconnection occurred.";
        let played = read(&[("00:00", AUGURY), ("00:00", LOADED), ("01:00", gone), ("02:00", depths), ("02:00", LOADED)]);
        assert_eq!(short(&played), [(80, 60, 0), (80, 0, 0)]);
    }

    #[test]
    fn nobody_plays_while_the_game_sees_no_key() {
        let on = ": AFK mode is now ON. Autoreply \"This player is AFK.\"";
        let lines = [("00:00", AUGURY), ("00:00", LOADED), ("17:00", on), ("20:00", ": AFK mode is now OFF."), ("21:00", LEAVING)];
        assert_eq!(short(&read(&lines)), [(80, 120 + 60, 0)]);
        assert_eq!(read(&lines[..3]).inside_since, None, "its clock stands still in the meantime");
        // The clock began less than a quarter of an hour ago, and the other sentence never came.
        let lines = [
            ("00:00", HIDEOUT),
            ("05:00", AUGURY),
            ("05:00", LOADED),
            ("10:00", on),
            ("12:00", LEAVING),
            ("12:00", BLUFF),
            ("12:00", LOADED),
            ("13:00", LEAVING),
        ];
        assert_eq!(short(&read(&lines)), [(80, 0, 0), (79, 60, 0)]);
    }

    #[test]
    fn a_map_tells_what_was_in_it() {
        let boss = "Gressor-Kul, the Apex: You will feed us.";
        let lines = [
            ("00:00", "The Raven: Not in a map yet."),
            ("00:10", AUGURY),
            ("00:10", LOADED),
            ("00:40", "Drusian, The Artillerist: Ha!"),
            ("00:50", "Drusian, The Artillerist: Ha!"),
            ("01:10", "The Raven: Look!"),
            ("01:20", "Thariel, the Umbral Wraith: The Mists remain..."),
            ("01:30", DEATH),
            ("01:40", LEAVING),
            ("01:41", "Generating level 80 area \"Abyss_Depths1\" with seed 9"),
            ("01:42", LOADED),
            ("02:42", LEAVING),
            ("02:43", AUGURY),
            ("02:43", LOADED),
            ("03:00", boss),
            ("03:10", boss),
            ("03:13", LEAVING),
            ("03:13", HIDEOUT),
            ("03:20", "The Raven: Not in a map any more."),
        ];
        let run = read(&lines).runs.remove(0);
        let moments: Vec<_> = run.moments.iter().map(|moment| (moment.at, moment.what)).collect();
        let exile = Happened::Exile("Drusian, the Artillerist");
        assert_eq!(
            moments,
            [(30, exile), (60, Happened::Delirium), (80, Happened::Death), (90, Happened::Abyss), (90 + 60 + 17, Happened::Boss)],
            "the boss of another map is somebody else"
        );
        assert_eq!((run.bosses, run.below, run.seconds), (&["Gressor-Kul, the Apex"][..], 60, 180));
        assert_eq!(run.stays.iter().map(|(from, to)| to - from).collect::<Vec<_>>(), [90, 60, 30]);
    }

    #[test]
    fn a_boss_is_dead_when_he_has_said_so_for_the_last_time() {
        let words = "Thariel, the Umbral Wraith: The Mists remain... ";
        let map = "Generating level 80 area \"MapSnowfall\" with seed 3";
        let lines = [("00:00", map), ("00:00", LOADED), ("01:00", words), ("01:30", DEATH), ("02:00", words)];
        let what = |lines| read(lines).runs[0].moments.iter().map(|moment| (moment.at, moment.what)).collect::<Vec<_>>();
        assert_eq!(what(&lines), [(90, Happened::Death), (120, Happened::Killed)]);
    }

    #[test]
    fn the_deaths_of_a_friend_leave_the_story_of_the_map() {
        let friend = ": Friend has been slain.";
        let lines = [
            ("00:00", AUGURY),
            ("00:00", LOADED),
            ("01:00", DEATH),
            ("02:00", friend),
            ("03:00", DEATH),
            ("04:00", friend),
            ("05:00", ": Friend has left the area."),
        ];
        let run = read(&lines).runs.remove(0);
        assert_eq!((run.deaths, run.moments.iter().map(|moment| moment.at).collect()), (2, vec![60, 180]));
    }

    #[test]
    fn only_the_levels_of_the_player_are_told() {
        let of = |lines: &[(&str, &str)]| read(lines).levels.iter().map(|reached| reached.level).collect::<Vec<_>>();
        let lines = [
            ("00:00", ": Old (Witch) is now level 93"),
            ("00:30", LOGIN),
            ("01:00", ": Player (Blood Mage) is now level 94"),
            ("02:00", ": Player (Blood Mage) is now level 95"),
            ("03:00", ": Friend (Monk) is now level 40"),
            ("04:00", ": Friend has left the area."),
            ("05:00", ": Friend (Monk) is now level 41"),
        ];
        assert_eq!(of(&lines[..2]), [93]);
        assert_eq!(of(&lines), [93, 94, 95]);
        assert_eq!(of(&lines[..5]), [93, 94, 95], "nobody has seen the friend yet, but the player was there first");
        // The next time the friend is the first one, but the player is known already.
        let again = [LOGIN, ": Friend (Monk) is now level 41", ": Player (Blood Mage) is now level 96"].map(|line| ("06:00", line));
        assert_eq!(of(&[&lines[..4], &again].concat()), [93, 94, 95, 96]);
        // The name was given to a new one.
        assert_eq!(of(&[lines[3], ("03:00", ": Player (Witch) is now level 2"), ("04:00", ": Player (Witch) is now level 3")]), [2, 3]);
    }

    #[test]
    fn it_is_known_which_character_has_played_a_map() {
        let grown = |name: &str, level: u32| format!(": {name} (Witch) is now level {level}");
        let third = "Generating level 80 area \"MapSnowfall\" with seed 3";
        let (old, new, again) = (grown("Old", 95), grown("New", 80), grown("Old", 96));
        let lines = [
            ("00:00", AUGURY),
            ("02:00", &old),
            ("03:00", HIDEOUT),
            ("03:30", LOGIN),
            ("04:00", &new),
            ("05:00", BLUFF),
            ("07:00", LOGIN),
            ("08:00", third),
        ];
        let who = |lines: &[(&str, &str)]| read(lines).runs.iter().map(|run| run.who).collect::<Vec<_>>();
        assert_eq!(who(&lines), [Some(0), Some(1), None], "nobody knows yet who it is this time");
        let lines = [&lines[..], &[("09:00", &again)]].concat();
        assert_eq!(who(&lines), [Some(0), Some(1), Some(0)]);
        let played = read(&lines);
        let look = |level, minutes: i64| Look { at: played.levels[0].at + minutes * 60, experience: Experience::at(level).unwrap() };
        assert_eq!(played.reached_by(&look(95, 4)), Some(played.levels[0]));
        assert_eq!(played.reached_by(&look(80, 20)), Some(played.levels[1]));
        assert_eq!(played.reached_by(&look(95, 20)), None, "it has another level by now");
        assert_eq!(played.reached_by(&look(80, 1)), None);
    }

    #[test]
    fn a_death_has_its_moment_of_the_day() {
        let death = Moment { at: 90, what: Happened::Death };
        let mut run = Run { stays: vec![(1000, 1060), (2000, 2060)], ended: 2060, moments: vec![death], ..Run::default() };
        let of = |run: &Run, since| run.deaths_at(since).collect::<Vec<_>>();
        assert_eq!(of(&run, None), [2030]);
        run.moments = vec![death, Moment { at: 150, what: Happened::Death }];
        assert_eq!(of(&run, Some(3000)), [2030, 3030]);
    }

    #[test]
    fn it_is_known_when_nobody_was_there() {
        let on = ": AFK mode is now ON. Autoreply \"This player is AFK.\"";
        let gone = "Closing game gracefully";
        let lines = [
            ("00:00", HIDEOUT),
            ("20:00", on),
            ("25:00", ": AFK mode is now OFF."),
            ("30:00", gone),
            ("40:00", HIDEOUT),
            ("41:00", "anything"),
            ("57:00", "anything"),
        ];
        let played = read(&lines);
        let start = played.away[0].0 - 5 * 60;
        let away: Vec<_> = played.away.iter().map(|(from, to)| ((from - start) / 60, (to - start) / 60)).collect();
        assert_eq!((away, played.away_since), (vec![(5, 25), (30, 40), (41, 57)], None));
        assert_eq!(read(&lines[..4]).away_since, Some(start + 30 * 60));
        // Whoever has come to another area five minutes ago was there.
        let since = read(&[("00:00", HIDEOUT), ("10:00", BLUFF), ("15:00", on)]).away_since;
        assert_eq!(since, Some(start + 10 * 60));
    }

    fn run(started: i64, seconds: u32, level: u32, deaths: u32) -> Run {
        Run { name: "A".into(), level, started, ended: started + seconds as i64, seconds, deaths, is_map: true, ..Run::default() }
    }

    #[test]
    fn a_long_break_begins_a_new_session() {
        let runs = vec![run(0, 60, 80, 0), run(100, 60, 80, 0), run(160 + BREAK, 60, 80, 0), run(160 + 2 * BREAK, 60, 80, 0)];
        let played = Played { runs, ..Played::default() };
        assert_eq!(sessions(&played.runs).map(<[Run]>::len).collect::<Vec<_>>(), [2, 2]);
        assert_eq!((played.session().len(), since(&played.runs, 100).len()), (2, 3));
        assert!(Played::default().session().is_empty() && Played::default().finished().is_empty());
    }

    #[test]
    fn a_long_map_does_not_change_what_is_usual() {
        let times = |all: &[u32]| usual(&all.iter().map(|seconds| run(0, *seconds, 80, 0)).collect::<Vec<_>>());
        assert_eq!((times(&[]), times(&[200]), times(&[100, 200])), (None, Some(200), Some(150)));
        assert_eq!(times(&[5000, 200, 180]), Some(200));
        let tower = Run { is_map: false, ..run(0, 10, 80, 0) };
        assert_eq!(usual(&[tower.clone(), run(0, 90, 80, 0)]), Some(90));

        let levels = by_level(&[run(0, 100, 79, 1), run(0, 200, 80, 0), run(0, 300, 79, 0), tower]);
        let wanted = |level, maps, usual, deadly| Level { level, maps, usual, deadly };
        assert_eq!(levels, [wanted(80, 1, 200, 0), wanted(79, 2, 200, 1)]);
    }
}
