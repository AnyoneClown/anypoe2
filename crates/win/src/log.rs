//! Where the game writes its log, and how far the clock on the wall is ahead: the log knows no other clock.

use super::game::find_game;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

/// The version of Kakao calls it differently.
const NAMES: [&str; 2] = ["Client.txt", "KakaoClient.txt"];

/// The log of the running game: it is in the folder of its program.
pub fn game_log() -> Option<PathBuf> {
    log_beside(&program_of(find_game()?)?)
}

fn program_of(window: HWND) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        // Only its name is asked for. Nothing in the game itself is looked at.
        let game = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if game.is_null() {
            return None;
        }
        let is_known = QueryFullProcessImageNameW(game, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) != 0;
        CloseHandle(game);
        is_known.then(|| String::from_utf16_lossy(&path[..length as usize]).into())
    }
}

/// The one that was written to last, if there is more than one.
fn log_beside(program: &Path) -> Option<PathBuf> {
    let logs = program.parent()?.join("logs");
    let written = |path: &PathBuf| path.metadata().and_then(|data| data.modified()).ok();
    NAMES.iter().map(|name| logs.join(name)).filter(|path| path.is_file()).max_by_key(written)
}

/// How many seconds the clock on the wall is ahead of that of the world.
pub fn wall_clock_ahead() -> i64 {
    let mut zone: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    const SUMMER: u32 = 2;
    let minutes = match unsafe { GetTimeZoneInformation(&mut zone) } {
        u32::MAX => 0, // Windows does not know it
        SUMMER => zone.Bias + zone.DaylightBias,
        _ => zone.Bias + zone.StandardBias,
    };
    minutes as i64 * -60
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_log_is_in_the_folder_of_the_game() {
        let folder = std::env::temp_dir().join(format!("waystone-log-{}", std::process::id()));
        let program = folder.join("PathOfExile.exe");
        fs::create_dir_all(folder.join("logs")).unwrap();
        assert_eq!(log_beside(&program), None);
        let path = folder.join("logs").join("KakaoClient.txt");
        fs::write(&path, "").unwrap();
        assert_eq!(log_beside(&program), Some(path));
        let _ = fs::remove_dir_all(folder);
    }

    /// Only asks where it is and how old it is: `cargo test -p win -- --ignored --nocapture real_game`.
    #[test]
    #[ignore = "needs the game to be running"]
    fn real_game_has_a_log() {
        let path = game_log().expect("the log was not found");
        let age = path.metadata().and_then(|data| data.modified()).unwrap().elapsed();
        println!("{}, written {age:?} ago", path.display());
    }

    #[test]
    fn the_clock_on_the_wall_is_not_far_from_that_of_the_world() {
        let ahead = wall_clock_ahead();
        assert!(ahead.abs() <= 14 * 3600 && ahead % 900 == 0, "{ahead}");
    }
}
