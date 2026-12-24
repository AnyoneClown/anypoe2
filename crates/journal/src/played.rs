//! From the lines of the log to the maps that were played.
//!
//! A map is known by its area together with the seed it was made from: both stay the same however often the player leaves
//! it and comes back, and no other map has them. Its clock runs only while the player is in it, and in what is entered
//! straight from it, such as the depths of an abyss.
//!
//! Nothing in the log tells that a map is finished. So this is the time in the map, and not the time to clear it.

use super::line::Event;
use std::collections::{BTreeMap, HashSet};

/// The game notices only after this long that nobody is there.
const IDLE: i64 = 15 * 60;
/// After a break this long the player has begun anew.
const BREAK: i64 = 2 * 3600;
/// The player may come back to a map after a few others: those of the friends, or something short from the hideout.
const OPEN: usize = 10;
/// Below this level it is still the campaign.
const FIRST_LEVEL: u32 = 65;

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
}

impl Played {
    /// How long the last map has taken until now.
    pub fn seconds(&self, now: i64) -> u32 {
        let going = self.inside_since.map_or(0, |since| (now - since).max(0));
        self.runs.last().map_or(0, |run| run.seconds) + going as u32
    }

    /// Without the one the player is in.
    pub fn finished(&self) -> &[Run] {
        let count = self.runs.len() - (self.is_inside && !self.runs.is_empty()) as usize;
        &self.runs[..count]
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
    let mut all: Vec<u32> = runs.into_iter().filter(|run| run.is_map).map(|run| run.seconds).collect();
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
    // The Well of Souls is a place to change items, not to play.
    if id.starts_with("Hideout") || id == "Abyss_Pinnacle" || id.ends_with("_Claimable") || is_town || is_campaign {
        Place::Rest
    } else if id.starts_with("Map") {
        Place::Map(!id.starts_with("MapUberBoss") && !id.contains("Tower"))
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
}

/// Reads the log line by line.
#[derive(Default)]
pub(crate) struct Reader {
    pub played: Played,
    /// Something is different from what it was.
    pub changed: bool,
    /// The area of every run, and the seed.
    areas: Vec<(String, u32)>,
    stay: Stay,
    /// The player has come here straight from the last run.
    is_near: bool,
    /// Others who were seen. Their names are never told to anybody.
    others: HashSet<String>,
    /// Those whose deaths the last run counts. The one who was there first is seen only when they leave.
    fallen: Vec<String>,
    /// The moment of the last line. After a crash nothing else tells when it was.
    pub at: i64,
}

impl Reader {
    pub fn read(&mut self, at: i64, event: Event) {
        // The computer has slept, or the game has not told in English that nobody was there. If it does tell, it knows better.
        let is_silent = at - self.at > IDLE && event != Event::Idle(true);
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
            }
            Event::Seen(name) => {
                self.speaks_english();
                if !self.others.contains(name) {
                    self.others.insert(name.into());
                    let count = self.fallen.len();
                    self.fallen.retain(|fallen| fallen != name);
                    let theirs = (count - self.fallen.len()) as u32;
                    if let Some(run) = self.played.runs.last_mut().filter(|_| theirs > 0) {
                        run.deaths -= theirs;
                        self.changed = true;
                    }
                }
            }
            Event::Died(name) => {
                self.speaks_english();
                if self.stay.counts && !self.others.contains(name) {
                    if let Some(run) = self.played.runs.last_mut() {
                        run.deaths += 1;
                        self.fallen.push(name.into());
                        self.changed = true;
                    }
                }
            }
            Event::Idle(true) => {
                self.speaks_english();
                if let Some(since) = self.played.inside_since {
                    self.stop((at - IDLE).max(since));
                }
                self.stay.is_idle = true;
            }
            Event::Idle(false) => {
                self.stay.is_idle = false;
                self.go_on(at);
            }
        }
        self.at = at;
    }

    /// The game is not running any more. It has not said when it stopped, so that was at its last line.
    pub fn end(&mut self) {
        self.leave(self.at);
        self.is_near = false;
    }

    fn speaks_english(&mut self) {
        self.changed |= !std::mem::replace(&mut self.played.tells_deaths, true);
    }

    fn enter(&mut self, at: i64, id: &str, level: u32, seed: u32) {
        self.leave(at);
        let count = self.areas.len();
        let same = (count.saturating_sub(OPEN)..count).rev().find(|run| self.areas[*run].0 == id && self.areas[*run].1 == seed);
        let place = place(id);
        let counts = match place {
            Place::Rest => false,
            Place::Map(_) => level >= FIRST_LEVEL,
            Place::Other => self.is_near || same.is_some() || level >= FIRST_LEVEL,
        };
        let is_part = place == Place::Other && self.is_near;
        self.stay = Stay { counts, ..Stay::default() };
        self.changed |= std::mem::replace(&mut self.played.is_inside, counts) != counts;
        match same {
            _ if !counts || is_part => {}
            Some(run) if run + 1 == count => {}
            Some(run) => {
                // It goes on, and everything is about the last one.
                self.areas[run..].rotate_left(1);
                self.played.runs[run..].rotate_left(1);
                self.played.runs[count - 1].ended = at;
                self.fallen.clear();
                self.changed = true;
            }
            None => {
                self.areas.push((id.into(), seed));
                self.stay.is_nameless = true;
                let is_map = place == Place::Map(true);
                self.played.runs.push(Run { level, started: at, ended: at, is_map, ..Run::default() });
                self.fallen.clear();
                self.changed = true;
            }
        }
        self.is_near = counts;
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
            run.seconds += (at - since).max(0) as u32;
            run.ended = at.max(since);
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
    use crate::line;

    const AUGURY: &str = "Generating level 80 area \"MapAugury\" with seed 7";
    const BLUFF: &str = "Generating level 79 area \"MapBluff\" with seed 8";
    const HIDEOUT: &str = "Generating level 65 area \"HideoutFelled\" with seed 1";
    const LEAVING: &str = "Got Instance Details from login server";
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
            ("Sanctum_4_Foyer_3", 80, Some(false)),
            ("Conquerors_GoblinCamp_Endgame", 66, Some(false)),
            ("Conquerors_GoblinCamp", 23, None),
            ("MapHideoutShrine_Claimable", 79, None),
            ("Abyss_Pinnacle", 82, None),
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

    fn run(started: i64, seconds: u32, level: u32, deaths: u32) -> Run {
        Run { name: "A".into(), level, started, ended: started + seconds as i64, seconds, deaths, is_map: true }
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
