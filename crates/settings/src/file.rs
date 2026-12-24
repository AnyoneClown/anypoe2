//! Files next to the program: the settings, and whatever else has to survive until the next start.

use std::fs;
use std::io::{ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

/// Where the file with this name is.
pub fn beside_program(name: &str) -> Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(name))
}

/// `None`: there is no such file, or it cannot be read.
pub fn read(path: &Path) -> Option<String> {
    // Another program may have it open for a moment, and what is used instead would be written over it.
    let mut tries = 20;
    loop {
        match fs::read(path) {
            Ok(bytes) => return Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(error) if error.kind() == ErrorKind::NotFound || tries == 0 => return None,
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
        tries -= 1;
    }
}

/// Written to a temporary file first, so neither a crash nor a power cut can leave a half-written one.
pub fn write(path: &Path, text: &str) -> Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = path.with_file_name(format!("{name}.tmp"));
    let mut file = fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?; // or the disk could have the new name before it has what is in the file
    drop(file);
    fs::rename(temporary, path)
}

/// Nobody can read what is in it, but the next `write` would lose it for good: `settings.json` is kept as
/// `settings.damaged.json`.
pub fn keep_damaged(path: &Path) {
    let _ = fs::copy(path, path.with_extension("damaged.json"));
}
