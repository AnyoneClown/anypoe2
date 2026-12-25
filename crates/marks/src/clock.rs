//! The clock of the map that can stay over the game.
//!
//! Nothing in the log tells that a map is finished. So it shows the time in the map, and stands still outside of it.

use app::{Log, Maps};
use journal::clock;

#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    pub time: String,
    /// Which map it is, and how long one usually takes.
    pub note: String,
    /// How much of this time is over.
    pub share: Option<f32>,
    pub is_running: bool,
    /// It has been running, and goes on when the player comes back to the map.
    pub is_paused: bool,
}

impl Clock {
    pub fn of(maps: &Maps) -> Self {
        let session = maps.session();
        let Some(last) = session.last() else {
            let note = if maps.log == Log::Read { "no map yet" } else { "no log of the game" };
            return Self { time: clock(0), note: note.into(), share: None, is_running: false, is_paused: false };
        };
        let is_running = maps.is_running();
        let is_loaded = maps.is_inside() && last.seconds == 0;
        let count = session.iter().filter(|run| run.is_map).count();
        let note = match maps.usual() {
            _ if !last.is_map => "not a usual map".into(),
            Some(usual) => format!("map {count}  ·  usually {}", clock(usual)),
            None => format!("map {count}"),
        };
        let time = clock(maps.played.seconds(maps.now()));
        Self { time, note, share: maps.share(), is_running, is_paused: !is_running && !is_loaded }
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

    fn shown(maps: &Maps) -> (String, String, [bool; 2]) {
        let Clock { time, note, is_running, is_paused, .. } = Clock::of(maps);
        (time, note, [is_running, is_paused])
    }

    #[test]
    fn the_clock_tells_which_map_it_is_and_what_is_usual() {
        // A second may pass while this is checked.
        let near = |maps: &Maps, times: [&str; 2], note: &str, state: [bool; 2]| {
            let (time, said, is) = shown(maps);
            assert!(times.contains(&time.as_str()), "{time}");
            assert_eq!((said.as_str(), is), (note, state));
        };
        near(&maps(&[], None), ["0:00"; 2], "no map yet", [false; 2]);
        near(&maps(&[0], Some(48)), ["0:48", "0:49"], "map 1", [true, false]);
        near(&maps(&[100, 137, 400, 20], Some(202)), ["3:42", "3:43"], "map 4  ·  usually 2:17", [true, false]);
        near(&maps(&[100, 137, 400, 222], None), ["3:42"; 2], "map 4  ·  usually 2:17", [false, true]);
    }

    #[test]
    fn the_line_tells_how_much_of_the_usual_time_is_over() {
        let share = |seconds: &[u32]| Clock::of(&maps(seconds, None)).share;
        assert_eq!(share(&[100, 200, 400, 50]), Some(0.25));
        assert_eq!(share(&[100, 200, 400, 900]), Some(1.0));
        assert_eq!(share(&[50]), None, "there is no other map yet");
    }

    #[test]
    fn without_the_log_there_is_no_map() {
        assert_eq!(shown(&Maps::default()), ("0:00".into(), "no log of the game".into(), [false; 2]));
    }

    #[test]
    fn a_boss_is_not_counted_among_the_maps() {
        let mut maps = maps(&[100, 137, 400], Some(5));
        let mut played = Played::clone(&maps.played);
        played.runs[2].is_map = false;
        maps.played = played.into();
        assert_eq!(shown(&maps).1, "not a usual map");
        assert_eq!(Clock::of(&maps).share, None);
    }
}
