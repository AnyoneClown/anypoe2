//! Reading the file of the log: once from some day on, and then whatever the game adds to it.

use super::line;
use super::played::{Played, Reader};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// As much is read at once.
const PIECE: usize = 1 << 20;
/// A place in the file is looked for until it is known this well.
const NEAR: u64 = 1 << 16;
/// No line of the game is as long. What is longer is not worth keeping.
const LONGEST: usize = 1 << 16;

pub struct Follower {
    path: PathBuf,
    /// Everything before this place has been read.
    place: u64,
    /// The beginning of a line whose end the game has not written yet.
    rest: Vec<u8>,
    reader: Reader,
    /// Lines up to this moment have been read already.
    known: Option<i64>,
}

impl Follower {
    /// Reads this log from the first line at or after this moment. What was before it takes no time, however large the file
    /// has become.
    pub fn new(path: &Path, since: i64) -> io::Result<Self> {
        let place = start(&mut File::open(path)?, since)?;
        let mut follower = Self { path: path.into(), place, rest: Vec::new(), reader: Reader::default(), known: None };
        follower.read_on()?;
        Ok(follower)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn played(&self) -> &Played {
        &self.reader.played
    }

    /// The game is not running, so the clock of the last map has to stand still, however the game was closed. Tells whether
    /// it was still running.
    pub fn stop(&mut self) -> bool {
        self.reader.end();
        std::mem::take(&mut self.reader.changed)
    }

    /// Reads what is new, and tells whether that has changed anything. The file is not held open in the meantime: the game,
    /// or the player, may want to remove it.
    pub fn read_on(&mut self) -> io::Result<bool> {
        let mut file = File::open(&self.path)?;
        let length = file.seek(SeekFrom::End(0))?;
        if length < self.place {
            // It was cleaned up. The game has begun a new one, or the player has kept a part of it.
            (self.place, self.rest, self.known) = (0, Vec::new(), Some(self.reader.at));
        }
        if length == self.place {
            return Ok(false);
        }
        file.seek(SeekFrom::Start(self.place))?;
        let mut piece = vec![0; PIECE.min((length - self.place) as usize)];
        loop {
            let count = file.read(&mut piece)?;
            if count == 0 {
                break;
            }
            self.place += count as u64;
            self.take(&piece[..count]);
        }
        Ok(std::mem::take(&mut self.reader.changed))
    }

    fn take(&mut self, piece: &[u8]) {
        let mut lines = piece.split(|byte| *byte == b'\n').peekable();
        while let Some(line) = lines.next() {
            let is_whole = lines.peek().is_some();
            if is_whole && self.rest.is_empty() {
                read(&mut self.reader, &mut self.known, line);
                continue;
            }
            if self.rest.len() < LONGEST {
                self.rest.extend_from_slice(line);
            }
            if is_whole {
                read(&mut self.reader, &mut self.known, &self.rest);
                self.rest.clear();
            }
        }
    }
}

fn read(reader: &mut Reader, known: &mut Option<i64>, line: &[u8]) {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    if let Some((at, event)) = std::str::from_utf8(line).ok().and_then(line::read) {
        if known.is_some_and(|known| at <= known) {
            return;
        }
        *known = None;
        reader.read(at, event);
    }
}

/// Where the first line at or after this moment begins, or a little before it. Every line is later than those before it, so
/// half of the file can be left out again and again.
fn start(file: &mut File, since: i64) -> io::Result<u64> {
    let (mut before, mut after) = (0, file.seek(SeekFrom::End(0))?);
    let mut piece = vec![0; NEAR as usize];
    while after - before > 2 * NEAR {
        let middle = before + (after - before) / 2;
        file.seek(SeekFrom::Start(middle))?;
        file.read_exact(&mut piece)?;
        // The first one has no beginning.
        let lines = piece.split(|byte| *byte == b'\n').skip(1);
        let moment = lines.filter_map(|line| Some(line::read(std::str::from_utf8(line).ok()?)?.0)).next();
        match moment {
            Some(at) if at < since => before = middle,
            _ => after = middle,
        }
    }
    Ok(before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when;
    use std::fs::{self, OpenOptions};
    use std::io::Write;

    struct Log(PathBuf);

    impl Log {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("waystone-journal-{}", std::process::id()));
            fs::create_dir_all(&folder).unwrap();
            let log = Self(folder.join(name));
            let _ = fs::remove_file(&log.0);
            log.add("");
            log
        }

        fn add(&self, text: &str) {
            OpenOptions::new().create(true).append(true).open(&self.0).unwrap().write_all(text.as_bytes()).unwrap();
        }
    }

    impl Drop for Log {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn map(day: u32, seed: u32) -> String {
        let line = |minute: u32, words: &str| format!("2026/12/{day:02} 20:{minute:02}:00 5 a [INFO Client 5] {words}\r\n");
        line(0, &format!("Generating level 80 area \"MapAugury\" with seed {seed}"))
            + &line(0, "[LOADING SCREEN] (Augury) Duration = 1 seconds")
            + &line(1, "Путівник: кілька слів із чату,\r\nі ще рядок")
            + &line(3, "Got Instance Details from login server")
    }

    #[test]
    fn what_the_game_adds_is_read_once() {
        let log = Log::new("grows.txt");
        let mut follower = Follower::new(&log.0, 0).unwrap();
        assert!(follower.played().runs.is_empty() && !follower.read_on().unwrap());
        // The game writes in pieces that end anywhere, even within a letter.
        let text = map(24, 1);
        for piece in text.as_bytes().chunks(7) {
            OpenOptions::new().append(true).open(&log.0).unwrap().write_all(piece).unwrap();
            follower.read_on().unwrap();
        }
        assert_eq!(follower.played().runs.iter().map(|run| run.seconds).collect::<Vec<_>>(), [180]);
        log.add("2026/12/24 20:05:00 5 a [INFO Client 5] nothing of interest\r\n");
        assert!(!follower.read_on().unwrap(), "nothing has changed");
        log.add(&map(24, 2));
        assert!(follower.read_on().unwrap() && follower.played().runs.len() == 2);
    }

    #[test]
    fn the_clock_stops_when_the_game_has_been_closed_in_a_map() {
        let log = Log::new("closed.txt");
        let text = map(24, 1);
        log.add(text.rsplit_once("2026").unwrap().0);
        let mut follower = Follower::new(&log.0, 0).unwrap();
        assert!(follower.played().inside_since.is_some());
        assert!(follower.stop() && !follower.stop());
        assert_eq!((follower.played().inside_since, follower.played().runs[0].seconds), (None, 60), "its last line was a minute later");
    }

    #[test]
    fn a_log_that_was_cleaned_up_is_read_from_its_beginning() {
        let log = Log::new("cleaned.txt");
        log.add(&(map(20, 1) + &map(21, 2)));
        let mut follower = Follower::new(&log.0, 0).unwrap();
        fs::write(&log.0, map(24, 3)).unwrap();
        assert!(follower.read_on().unwrap());
        assert_eq!(follower.played().runs.len(), 3, "what was known already is not forgotten");
        fs::remove_file(&log.0).unwrap();
        assert!(follower.read_on().is_err() && Follower::new(&log.0, 0).is_err());
        assert_eq!(follower.played().runs.len(), 3);
    }

    #[test]
    fn only_the_last_days_are_read() {
        let log = Log::new("long.txt");
        let noise = |day: u32| format!("2026/12/{day:02} 21:00:00 5 a [INFO Client 5] nothing of interest\r\n").repeat(8000);
        for day in 1..=20 {
            log.add(&(map(day, day) + &noise(day)));
        }
        let days = |since: &str| {
            let played = Follower::new(&log.0, when::read(since).unwrap()).unwrap().played().clone();
            played.runs.iter().map(|run| when::date(run.started).0).collect::<Vec<_>>()
        };
        assert_eq!(days("2026/12/17 00:00:00"), [17, 18, 19, 20]);
        assert_eq!(days("2026/12/20 19:00:00"), [20]);
        assert_eq!(days("2026/11/01 00:00:00").len(), 20);
        assert!(days("2026/12/21 00:00:00").is_empty());
    }

    /// Reads the log of this computer and prints only numbers and the names of areas: `cargo test -p journal --release --
    /// --ignored --nocapture real_log`, with the path of the log in `WAYSTONE_LOG`.
    #[test]
    #[ignore = "needs the log of a player"]
    fn real_log() {
        let path = PathBuf::from(std::env::var("WAYSTONE_LOG").expect("WAYSTONE_LOG is the path of the log"));
        let since = std::env::var("WAYSTONE_SINCE").map_or(0, |text| when::read(&text).unwrap());
        let started = std::time::Instant::now();
        let follower = Follower::new(&path, since).unwrap();
        let played = follower.played();
        eprintln!("{} runs in {:?}", played.runs.len(), started.elapsed());
        for run in &played.runs {
            let (name, bosses, met) = (&run.name, run.bosses.join(" & "), run.met().join(", "));
            println!("{}\t{name}\t{}\t{}\t{}\t{}\t{bosses}\t{met}", run.started, run.level, run.is_map, run.seconds, run.deaths);
        }
        let (all, session) = (&played.runs, played.session());
        eprintln!(
            "{:?}\n{:?}\n{:?}",
            crate::by_level(all),
            crate::by_met(all),
            crate::Road::of(&[], played).map(|road| played.took(&road))
        );
        eprintln!(
            "{} in the last session, {:?}, {:?}",
            session.len(),
            played.between(session),
            played.outside(session, session.last().map_or(0, |run| run.ended))
        );
    }
}
