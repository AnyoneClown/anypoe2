//! The clock of the map that can stay over the game.
//!
//! Nothing in the log tells that a map is finished. So it shows the time in the map, and stands still outside of it.

use app::{Log, Maps};
use journal::{clock, usual};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    pub time: String,
    /// Which map it is.
    pub note: String,
    pub is_running: bool,
}

impl Clock {
    pub fn of(maps: &Maps) -> Self {
        let session = maps.session();
        let Some(last) = session.last() else {
            let note = if maps.log == Log::Read { "no map yet" } else { "no log of the game" };
            return Self { time: clock(0), note: note.into(), is_running: false };
        };
        let is_running = maps.is_running();
        let is_loaded = maps.is_inside() && last.seconds == 0;
        let count = session.iter().filter(|run| run.is_map).count();
        // The one that is being played would pull it down.
        let usual = usual(&session[..session.len() - 1]);
        let note = match usual {
            _ if !last.is_map => "not a usual map".into(),
            _ if !is_running && !is_loaded => format!("map {count}, paused"),
            Some(usual) => format!("map {count}, usually {}", clock(usual)),
            None => format!("map {count}"),
        };
        Self { time: clock(maps.played.seconds(maps.now())), note, is_running }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use journal::{Played, Run};

    /// These maps took so many seconds, one minute after the other, and the last one has ended a minute ago.
    fn maps(seconds: &[u32], inside_for: Option<i64>) -> Maps {
        let mut maps = Maps::default();
        maps.log = Log::Read;
        let now = maps.now();
        let mut end = now - 60;
        let mut runs: Vec<Run> = Vec::new();
        for seconds in seconds.iter().rev() {
            let started = end - *seconds as i64;
            runs.insert(0, Run { started, ended: end, seconds: *seconds, is_map: true, ..Run::default() });
            end = started - 60;
        }
        maps.played =
            Played { runs, is_inside: inside_for.is_some(), inside_since: inside_for.map(|seconds| now - seconds), ..Played::default() }
                .into();
        maps
    }

    fn shown(maps: &Maps) -> (String, String, bool) {
        let Clock { time, note, is_running } = Clock::of(maps);
        (time, note, is_running)
    }

    #[test]
    fn the_clock_tells_which_map_it_is_and_what_is_usual() {
        // A second may pass while this is checked.
        let near = |maps: &Maps, times: [&str; 2], note: &str, is_running: bool| {
            let (time, said, runs) = shown(maps);
            assert!(times.contains(&time.as_str()), "{time}");
            assert_eq!((said.as_str(), runs), (note, is_running));
        };
        near(&maps(&[], None), ["0:00"; 2], "no map yet", false);
        near(&maps(&[0], Some(48)), ["0:48", "0:49"], "map 1", true);
        near(&maps(&[100, 137, 400, 20], Some(202)), ["3:42", "3:43"], "map 4, usually 2:17", true);
        near(&maps(&[100, 137, 400, 222], None), ["3:42"; 2], "map 4, paused", false);
    }

    #[test]
    fn without_the_log_there_is_no_map() {
        assert_eq!(shown(&Maps::default()), ("0:00".into(), "no log of the game".into(), false));
    }

    #[test]
    fn a_boss_is_not_counted_among_the_maps() {
        let mut maps = maps(&[100, 137, 400], Some(5));
        let mut played = Played::clone(&maps.played);
        played.runs[2].is_map = false;
        maps.played = played.into();
        assert_eq!(shown(&maps).1, "not a usual map");
    }
}
