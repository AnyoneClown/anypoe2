//! Which keys open and close the inventory in the game, and which move the character. The player chooses them there, and
//! the game writes them into a file. Only these lines of it are looked at.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::SystemTime;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_SPACE;
use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

/// The folder of the game among the documents of the player.
const FOLDER: &str = r"My Games\Path of Exile 2";
/// How the name of the file ends. What comes before it is different in the version of Kakao.
const ENDING: &str = "_Config.ini";

/// In the numbers Windows uses for them. 0 is no key at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bindings {
    pub inventory: u16,
    /// It closes all panels.
    pub close: u16,
    pub walk: [u16; Self::WALK],
}

impl Default for Bindings {
    /// Those of a player who has changed nothing.
    fn default() -> Self {
        Self { inventory: b'I' as u16, close: VK_SPACE, walk: [b'W' as u16, b'A' as u16, b'S' as u16, b'D' as u16, VK_SPACE] }
    }
}

impl Bindings {
    /// Four directions and the dodge roll.
    pub const WALK: usize = 5;

    /// What is not in the file, or cannot be read, is as usual.
    fn read(text: &str) -> Self {
        let lines = || text.lines().map(str::trim);
        // Whoever walks with the mouse has keys of their own.
        let section = if lines().any(|line| line == "use_wasd_to_move=false") { "[ACTION_KEYS]" } else { "[WASD_ACTION_KEYS]" };
        let own = || lines().skip_while(|line| *line != section).skip(1).take_while(|line| !line.starts_with('['));
        let key = |name: &str, usual: u16| {
            let value = own().find_map(|line| line.strip_prefix(name)?.strip_prefix('='));
            // The number of a modifier may follow it.
            value.and_then(|value| value.split_whitespace().next()?.parse().ok()).unwrap_or(usual)
        };
        let usual = Self::default();
        let [up, left, down, right, roll] = usual.walk;
        Self {
            inventory: key("open_inventory_panel", usual.inventory),
            close: key("close_panels", usual.close),
            walk: [
                key("move_up", up),
                key("move_left", left),
                key("move_down", down),
                key("move_right", right),
                key("use_dodge_roll", roll),
            ],
        }
    }
}

/// The file with the settings of the game.
#[derive(Default)]
pub(super) struct Config {
    /// Which one was read last, and when it had been written.
    known: Option<(PathBuf, SystemTime)>,
}

impl Config {
    /// The keys, if the file has been written since the last call. It is cheap to ask once in a second.
    pub fn news(&mut self) -> Option<Bindings> {
        self.news_in(folder()?)
    }

    fn news_in(&mut self, folder: &Path) -> Option<Bindings> {
        // The one that was written last, if there is more than one.
        let files = folder.read_dir().ok()?.flatten().filter(|file| file.file_name().to_string_lossy().ends_with(ENDING));
        let (path, written) =
            files.filter_map(|file| Some((file.path(), file.metadata().ok()?.modified().ok()?))).max_by_key(|(_, written)| *written)?;
        if self.known.as_ref().is_some_and(|known| (&known.0, known.1) == (&path, written)) {
            return None;
        }
        let text = std::fs::read(&path).ok()?; // the game may be writing it, and then the next call reads it
        self.known = Some((path, written));
        Some(Bindings::read(&String::from_utf8_lossy(&text)))
    }
}

/// The made-up game of the example `hotkey_test` has no such file, and its keys are the usual ones.
fn folder() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || std::env::var_os("WAYSTONE_GAME_TITLE").is_none().then(documents).flatten().map(|documents| documents.join(FOLDER));
    FOUND.get_or_init(find).as_deref()
}

fn documents() -> Option<PathBuf> {
    let mut path = null_mut();
    unsafe {
        let is_found = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT as u32, null_mut(), &mut path) == 0;
        let documents = is_found.then(|| {
            let length = (0..).take_while(|i| *path.add(*i) != 0).count();
            OsString::from_wide(std::slice::from_raw_parts(path, length)).into()
        });
        CoTaskMemFree(path.cast());
        documents
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A part of such a file.
    const FILE: &str = "[UI]\r\nuse_wasd_to_move=false\r\n[ACTION_KEYS]\r\nmove_up=0\r\nmove_left=0\r\nmove_down=0\r\nmove_right=0\r\n\
                        use_dodge_roll=32\r\nopen_inventory_panel=66\r\nopen_atlas_passives_screen=85 2\r\nclose_panels=88 2\r\n\
                        [WASD_ACTION_KEYS]\r\nmove_up=69\r\nopen_inventory_panel=73\r\nclose_panels=0\r\n[NOTIFICATIONS]\r\nmove_down=1\r\n";

    #[test]
    fn the_keys_are_those_of_the_way_the_player_walks() {
        let walk = [0, 0, 0, 0, VK_SPACE];
        assert_eq!(Bindings::read(FILE), Bindings { inventory: b'B' as u16, close: b'X' as u16, walk });
        let usual = Bindings::default();
        let walk = [b'E' as u16, usual.walk[1], usual.walk[2], usual.walk[3], VK_SPACE];
        assert_eq!(Bindings::read(&FILE.replace("=false", "=true")), Bindings { close: 0, walk, ..usual });
    }

    #[test]
    fn what_is_not_in_the_file_is_as_usual() {
        for text in ["", "[ACTION_KEYS]", "[WASD_ACTION_KEYS]\nopen_inventory_panel=\nclose_panels=?\nopen_inventory_panel_2=5"] {
            assert_eq!(Bindings::read(text), Bindings::default(), "{text}");
        }
    }

    #[test]
    fn the_file_is_read_again_only_when_the_game_has_written_it() {
        let folder = std::env::temp_dir().join(format!("waystone-bindings-{}", std::process::id()));
        let mut config = Config::default();
        assert_eq!(config.news_in(&folder), None, "there is no such folder");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("something.ini"), FILE).unwrap();
        assert_eq!(config.news_in(&folder), None);
        let path = folder.join("poe2_production_Config.ini");
        fs::write(&path, FILE).unwrap();
        assert_eq!(config.news_in(&folder), Some(Bindings::read(FILE)));
        assert_eq!(config.news_in(&folder), None);
        fs::write(&path, "").unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
        assert_eq!(config.news_in(&folder), Some(Bindings::default()));
        let _ = fs::remove_dir_all(folder);
    }

    /// Only tells the keys: `cargo test -p win -- --ignored --nocapture real_bindings`.
    #[test]
    #[ignore = "needs the settings of the game"]
    fn real_bindings() {
        println!("{:?}", Config::default().news().expect("the settings of the game were not found"));
    }
}
