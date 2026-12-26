//! Files next to the program: the settings, and whatever else has to survive until the next start.

use std::borrow::Cow;
use std::fs;
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

/// Where the file with this name is.
pub fn beside_program(name: &str) -> Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(name))
}

/// How often to try before giving up: this takes a second.
const TRIES: u32 = 20;

/// Another program may have the file open for a moment, for example one that makes copies of everything.
fn insist<T>(mut tries: u32, action: impl Fn() -> Result<T>) -> Result<T> {
    loop {
        match action() {
            Err(error) if error.kind() != ErrorKind::NotFound && tries > 0 => thread::sleep(Duration::from_millis(50)),
            result => return result,
        }
        tries -= 1;
    }
}

/// `None`: there is no such file. After an error there is one, and nothing may be written over it.
pub fn read(path: &Path) -> Result<Option<String>> {
    read_within(TRIES, path)
}

fn read_within(tries: u32, path: &Path) -> Result<Option<String>> {
    match insist(tries, || fs::read(path)) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::new(error.kind(), format!("{} cannot be read: {error}", name(path)))),
    }
}

fn name(path: &Path) -> Cow<'_, str> {
    path.file_name().unwrap_or_default().to_string_lossy()
}

/// Written to a temporary file first, so neither a crash nor a power cut can leave a half-written one.
pub fn write(path: &Path, text: &str) -> Result<()> {
    let temporary = path.with_file_name(format!("{}.tmp", name(path)));
    let mut file = fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?; // or the disk could have the new name before it has what is in the file
    drop(file);
    insist(TRIES, || fs::rename(&temporary, path))
}

/// So many damaged files with the same name are kept, each under a name of its own.
const COPIES: usize = 5;

/// What has become of a file that could not be read.
#[derive(Clone, Debug, PartialEq)]
pub struct Damaged {
    /// The name of the copy, unless there is none.
    pub copy: Option<String>,
    /// The same file was kept before, so the player has been told about it already.
    pub is_known: bool,
}

impl Damaged {
    /// Where the player finds what was in it, to follow after a comma.
    pub fn words(&self) -> String {
        match &self.copy {
            Some(name) => format!("and the old file is kept as {name}"),
            None => "and the old file could not be kept".into(),
        }
    }
}

/// Nobody can read what is in it, or not all of it, but the next `write` would lose it for good: `settings.json` is kept as
/// `settings.damaged.json`. A copy from another day stays: there may be more in it than in this one. Only when there are too
/// many of them, the oldest one gives way.
pub fn keep_damaged(path: &Path) -> Damaged {
    let copies = (1..=COPIES).map(|number| match number {
        1 => path.with_extension("damaged.json"),
        _ => path.with_extension(format!("damaged-{number}.json")),
    });
    let copies: Vec<PathBuf> = copies.collect();
    let named = |copy: &Path, is_known| Damaged { copy: Some(name(copy).into_owned()), is_known };
    let content = fs::read(path).ok();
    if let Some(same) = copies.iter().find(|copy| content.is_some() && fs::read(copy).ok() == content) {
        return named(same, true);
    }
    let written = |copy: &&PathBuf| copy.metadata().and_then(|data| data.modified()).ok();
    let place = copies.iter().find(|copy| !copy.exists()).or_else(|| copies.iter().min_by_key(written));
    // On a full disk there is no room for a copy, but the file itself can get the other name.
    let kept = place.filter(|copy| fs::copy(path, copy).is_ok() || fs::rename(path, copy).is_ok());
    kept.map_or(Damaged { copy: None, is_known: false }, |copy| named(copy, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    /// The file is there, and another program holds it so that nobody else can open or replace it.
    fn busy(name: &str) -> (PathBuf, fs::File) {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/busy-files");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        fs::write(&path, "old").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        (path, held)
    }

    #[test]
    fn a_file_that_is_busy_for_a_moment_is_written_all_the_same() {
        let (path, held) = busy("written.json");
        let other = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        write(&path, "new").unwrap();
        other.join().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn a_damaged_file_takes_the_place_of_no_other_one() {
        let folder = std::env::temp_dir().join(format!("waystone-damaged-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("list.json");
        let keep = |text: &str| {
            fs::write(&path, text).unwrap();
            let kept = keep_damaged(&path);
            thread::sleep(Duration::from_millis(20)); // so that the next one is newer
            (kept.copy.unwrap(), kept.is_known)
        };
        assert_eq!(keep("one"), ("list.damaged.json".into(), false));
        assert_eq!(keep("two"), ("list.damaged-2.json".into(), false));
        assert_eq!(keep("one"), ("list.damaged.json".into(), true), "it is there already");
        let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!([read("list.damaged.json"), read("list.damaged-2.json")], ["one", "two"]);
        for text in ["three", "four", "five"] {
            assert!(!keep(text).1);
        }
        assert_eq!(keep("six"), ("list.damaged.json".into(), false), "the oldest one gives way");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1 + COPIES);
        fs::remove_file(&path).unwrap();
        assert_eq!(keep_damaged(&path), Damaged { copy: None, is_known: false });
        assert_eq!(fs::read_dir(&folder).unwrap().count(), COPIES, "a file that is gone takes nothing with it");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_that_stays_busy_is_not_taken_for_a_missing_one() {
        let (path, held) = busy("read.json");
        let error = read_within(1, &path).unwrap_err();
        assert!(error.to_string().starts_with("read.json cannot be read: "), "{error}");
        drop(held);
        assert_eq!(read_within(1, &path).unwrap().as_deref(), Some("old"));
        assert_eq!(read_within(1, &path.with_file_name("missing.json")).unwrap(), None);
    }
}
