//! What is left of a mistake in this program: a line in `error.log` next to it. There is no console to write to, and
//! nothing is sent to anybody, so without it nobody could find out what has happened.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic::{set_hook, take_hook};
use std::path::PathBuf;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

pub const FILE: &str = "error.log";
/// A mistake may come again and again. A file larger than this is begun anew.
const MOST_BYTES: u64 = 64 * 1024;

/// From now on every panic adds the Unix time, the version, the name of the thread and the place in the code to this
/// file. Its message is left out: there may be something of the player in it, such as a proxy with its password.
pub fn leave_traces(path: PathBuf) {
    let usual = take_hook();
    set_hook(Box::new(move |panic| {
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let place = panic.location().map(|at| format!("{}:{}", short(at.file()), at.line())).unwrap_or_default();
        let line = format!("{time} {} {} {place}\n", env!("CARGO_PKG_VERSION"), thread::current().name().unwrap_or("unnamed"));
        if fs::metadata(&path).is_ok_and(|file| file.len() > MOST_BYTES) {
            let _ = fs::remove_file(&path);
        }
        let _ = OpenOptions::new().create(true).append(true).open(&path).and_then(|mut file| file.write_all(line.as_bytes()));
        usual(panic);
    }));
}

/// The end of a path is enough to find the place. That of a library begins with the folder of whoever has built the
/// program, and that is often the name of a person.
fn short(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    parts[parts.len().saturating_sub(4)..].join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_leaves_its_place_but_not_its_message() {
        let path = std::env::temp_dir().join(format!("waystone-pricer-error-{}.log", std::process::id()));
        fs::write(&path, vec![b'x'; MOST_BYTES as usize + 1]).unwrap();
        leave_traces(path.clone());
        for _ in 0..2 {
            let thread = thread::Builder::new().name("made-up".into()).spawn(|| panic!("user:password@10.0.0.1:80")).unwrap();
            assert!(thread.join().is_err());
        }
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(text.lines().count(), 2, "what was there before was too much: {text}");
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            assert!(words[0].parse::<u64>().is_ok_and(|time| time > 0) && words[3].starts_with("src/crash.rs:"), "{line}");
            assert_eq!((words.len(), words[1], words[2]), (4, env!("CARGO_PKG_VERSION"), "made-up"));
        }
    }

    #[test]
    fn a_place_in_a_library_does_not_tell_who_has_built_the_program() {
        let library = r"C:\Users\Somebody\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\egui-0.33.3\src\context.rs";
        assert_eq!(short(library), "index.crates.io-1949cf8c6b5b557f/egui-0.33.3/src/context.rs");
        assert_eq!(short(r"crates\app\src\worker\mod.rs"), "app/src/worker/mod.rs");
        assert_eq!(short(r"src\main.rs"), "src/main.rs");
    }
}
