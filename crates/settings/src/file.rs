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

/// Nobody can read what is in it, but the next `write` would lose it for good: `settings.json` is kept as
/// `settings.damaged.json`.
pub fn keep_damaged(path: &Path) {
    let _ = fs::copy(path, path.with_extension("damaged.json"));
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
    fn a_file_that_stays_busy_is_not_taken_for_a_missing_one() {
        let (path, held) = busy("read.json");
        let error = read_within(1, &path).unwrap_err();
        assert!(error.to_string().starts_with("read.json cannot be read: "), "{error}");
        drop(held);
        assert_eq!(read_within(1, &path).unwrap().as_deref(), Some("old"));
        assert_eq!(read_within(1, &path.with_file_name("missing.json")).unwrap(), None);
    }
}
