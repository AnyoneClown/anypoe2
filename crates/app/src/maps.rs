//! The maps the player has played, and how the experience has grown with them.
//!
//! A thread of its own reads the log of the game from the last days, and then whatever the game adds to it. The experience
//! is not in the log: it comes from the presses of the player on the experience bar.

use super::Shared;
use journal::{usual, Experience, Follower, Gain, Look, Played, Run};
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;
use trade::unix_now;

const EVERY: Duration = Duration::from_secs(1);
/// After one mistake after another the log is read anew no more often than this.
const SELDOM: Duration = Duration::from_secs(300);
/// What is older is of no use any more: another league, another character.
const DAYS: i64 = 30 * 86_400;
/// A few weeks of looking after every map or two.
const LOOKS: usize = 300;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Log {
    /// The game has not been seen yet, and only it tells where its log is.
    #[default]
    Unknown,
    Read,
    /// It cannot be read, and why.
    Failed(String),
}

#[derive(Default)]
pub struct Maps {
    pub log: Log,
    pub played: Arc<Played>,
    /// The experience at every press on its bar, from the first to the last one.
    pub looks: Vec<Look>,
    /// Where the log was the last time, so that the maps are there without the game too.
    pub(super) path: Option<PathBuf>,
    /// How many seconds the clock on the wall is ahead of that of the world. The log knows only the first one.
    pub ahead: i64,
}

impl Maps {
    /// What the clock on the wall shows.
    pub fn now(&self) -> i64 {
        unix_now() + self.ahead
    }

    /// The runs since the player has sat down to play, or none after a long break.
    pub fn session(&self) -> &[Run] {
        if self.played.is_over(self.now()) {
            return &[];
        }
        self.played.session()
    }

    /// The player is in the last map, even if its clock stands still for the moment.
    pub fn is_inside(&self) -> bool {
        self.played.is_inside
    }

    /// The clock of the last map runs.
    pub fn is_running(&self) -> bool {
        self.played.inside_since.is_some()
    }

    /// How long the maps of this session usually took before the last one, which would pull it down while it is played.
    pub fn usual(&self) -> Option<u32> {
        usual(self.session().split_last()?.1)
    }

    /// How much of this time the last map has taken so far. More than all of it is all of it.
    pub fn share(&self) -> Option<f32> {
        self.session().last().filter(|run| run.is_map)?;
        let usual = self.usual().filter(|usual| *usual > 0)?;
        Some((self.played.seconds(self.now()) as f32 / usual as f32).min(1.0))
    }

    /// Since the last look before the maps played last.
    pub fn gain(&self) -> Option<Gain> {
        Gain::of(&self.looks, &self.played)
    }

    /// Since this moment.
    pub fn gain_since(&self, moment: i64) -> Option<Gain> {
        Gain::since(&self.looks, &self.played, moment)
    }

    /// The player has looked at the experience.
    pub fn look(&mut self, at: i64, experience: Experience) {
        // After the clock has been put back this would be earlier than the last one, and nothing would be right any more.
        self.looks.retain(|look| look.at <= at);
        self.looks.push(Look { at, experience });
        let old = self.looks.len().saturating_sub(LOOKS);
        self.looks.drain(..old);
    }
}

/// Follows the log for as long as the program is open. `find` tells where the log of the running game is, and `ahead` how far
/// the clock on the wall is ahead of that of the world.
pub fn run_maps(shared: Arc<Shared>, find: impl Fn() -> Option<PathBuf>, ahead: impl Fn() -> i64) {
    let (mut follower, mut pause) = (None, EVERY);
    loop {
        pause = follow_or_begin_anew(&shared, &mut follower, &find, &ahead, pause);
        sleep(pause);
    }
}

/// Goes on even if there is a mistake in it. Returns the pause after it, which was so long the last time: what has gone wrong
/// may go wrong every time, and reading the whole log again takes a while.
fn follow_or_begin_anew(
    shared: &Shared,
    follower: &mut Option<Follower>,
    find: impl Fn() -> Option<PathBuf>,
    ahead: impl Fn() -> i64,
    pause: Duration,
) -> Duration {
    if catch_unwind(AssertUnwindSafe(|| follow(shared, follower, find(), ahead()))).is_ok() {
        return EVERY;
    }
    // Nobody knows what is still right. So the log is read from the start again, and until then no clock goes on.
    *follower = None;
    let log = Log::Failed("there is a mistake in this program, see error.log".into());
    let is_known = {
        let maps = &shared.lock().maps;
        maps.log == log && !maps.is_inside() && !maps.is_running()
    };
    if !is_known {
        {
            let maps = &mut shared.lock().maps;
            let played = Arc::make_mut(&mut maps.played);
            (played.is_inside, played.inside_since) = (false, None);
            maps.log = log;
        }
        shared.show();
    }
    (pause * 2).min(SELDOM)
}

fn follow(shared: &Shared, follower: &mut Option<Follower>, found: Option<PathBuf>, ahead: i64) {
    // Reading the log for the first time takes a moment, and somebody may look at the experience in the meantime.
    let has_moved = shared.lock().maps.ahead != ahead;
    if has_moved {
        shared.lock().maps.ahead = ahead;
    }
    let is_running = found.is_some();
    let path = found.or_else(|| shared.lock().maps.path.clone());
    let news = match &path {
        None => Ok(false),
        Some(path) => read(follower, path, unix_now() + ahead - DAYS, is_running),
    };
    let log = match &news {
        _ if path.is_none() => Log::Unknown,
        Ok(_) => Log::Read,
        Err(error) => Log::Failed(error.to_string()),
    };
    let played = news.unwrap_or_default().then(|| follower.as_ref().map(|follower| Arc::new(follower.played().clone()))).flatten();
    {
        let mut state = shared.lock();
        let maps = &state.maps;
        if played.is_none() && maps.log == log && maps.path == path && !has_moved {
            return;
        }
        let maps = &mut state.maps;
        (maps.log, maps.path) = (log, path);
        if let Some(played) = played {
            maps.played = played;
        }
    }
    shared.show();
}

/// Tells whether anything is different now.
fn read(follower: &mut Option<Follower>, path: &PathBuf, since: i64, is_running: bool) -> io::Result<bool> {
    let is_new = follower.as_ref().is_none_or(|follower| follower.path() != path);
    if is_new {
        *follower = Some(Follower::new(path, since)?);
    }
    let Some(follower) = follower else { return Ok(false) };
    let mut has_changed = is_new || follower.read_on()?;
    if !is_running && (follower.played().is_inside || follower.played().away_since.is_none()) {
        has_changed |= follower.stop();
    }
    Ok(has_changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const LINES: &str = "2026/12/24 20:00:00 5 a [INFO Client 5] Generating level 80 area \"MapAugury\" with seed 1\r\n\
                         2026/12/24 20:00:00 5 a [INFO Client 5] [LOADING SCREEN] (Augury) Duration = 1 seconds\r\n\
                         2026/12/24 20:03:00 5 a [INFO Client 5] nothing of interest\r\n";

    fn experience(points: u64) -> Experience {
        Experience::new(points).unwrap()
    }

    #[test]
    fn the_log_is_known_after_the_game_has_been_closed_too() {
        let folder = std::env::temp_dir().join(format!("waystone-maps-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("Client.txt");
        let (shared, mut follower) = (Shared::default(), None);
        let mut step = |found: Option<&PathBuf>| {
            let before = shared.revision();
            follow(&shared, &mut follower, found.cloned(), 7200);
            shared.revision() != before
        };
        assert!(step(None) && !step(None), "only the clock is new, and only once");
        let look = || {
            let maps = &shared.lock().maps;
            (maps.log.clone(), maps.ahead, maps.is_inside())
        };
        assert_eq!(look(), (Log::Unknown, 7200, false));

        assert!(step(Some(&path)));
        assert!(matches!(look().0, Log::Failed(_)), "there is no such file yet");
        fs::write(&path, LINES).unwrap();
        assert!(step(Some(&path)) && !step(Some(&path)), "whoever changes the state has the prices drawn again");
        assert_eq!(look(), (Log::Read, 7200, true));

        // The game has been closed in the map, and nothing in the log tells it.
        assert!(step(None) && !step(None));
        let maps = &shared.lock().maps;
        assert_eq!((maps.is_inside(), maps.played.runs[0].seconds, &maps.path), (false, 180, &Some(path)));
        assert_eq!(maps.played.away_since, Some(maps.played.runs[0].ended));
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_mistake_stops_the_clock_and_the_log_is_read_anew() {
        let folder = std::env::temp_dir().join(format!("waystone-maps-mistake-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("Client.txt");
        fs::write(&path, LINES).unwrap();
        let (shared, mut follower) = (Shared::default(), None);
        let mut step = |is_wrong: bool, pause: Duration| {
            let find = || if is_wrong { panic!("made up") } else { Some(path.clone()) };
            follow_or_begin_anew(&shared, &mut follower, find, || 0, pause)
        };
        assert_eq!(step(false, EVERY), EVERY);
        let played = shared.lock().maps.played.clone();
        assert!(shared.lock().maps.is_running());

        let mut pause = step(true, EVERY);
        {
            let maps = &shared.lock().maps;
            assert!(!maps.is_running() && !maps.is_inside() && matches!(maps.log, Log::Failed(_)));
            assert_eq!(maps.played.runs, played.runs, "the maps are still there");
        }
        // It happens again and again.
        let revision = shared.revision();
        for _ in 0..9 {
            let longer = step(true, pause);
            assert!(longer > pause || longer == SELDOM);
            pause = longer;
        }
        assert_eq!((pause, shared.revision()), (SELDOM, revision));

        assert_eq!(step(false, pause), EVERY);
        let maps = &shared.lock().maps;
        assert_eq!((&maps.log, &maps.played), (&Log::Read, &played));
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_session_is_empty_after_a_long_break() {
        let mut maps = Maps::default();
        let run = |ago: i64| Run { started: maps.now() - ago - 100, ended: maps.now() - ago, is_map: true, ..Run::default() };
        let runs = vec![run(9000), run(300), run(100)];
        maps.played = Arc::new(Played { runs: runs.clone(), ..Played::default() });
        assert_eq!(maps.session(), &runs[1..]);
        maps.ahead = 7200;
        assert!(maps.session().is_empty());
    }

    #[test]
    fn looks_are_in_order_and_not_too_many() {
        let mut maps = Maps::default();
        (0..400).for_each(|i| maps.look(i, experience(i as u64)));
        assert_eq!((maps.looks.len(), maps.looks[0].at, maps.looks[299].at), (300, 100, 399));
        maps.look(200, experience(7));
        assert_eq!(maps.looks.len(), 102, "the clock has been put back");
        assert!(maps.looks.is_sorted_by_key(|look| look.at));
    }
}
