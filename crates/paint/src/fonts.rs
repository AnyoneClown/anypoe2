//! Our own font, and those of Windows for the languages it has no letters for.

use ab_glyph::FontRef;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::path::Path;
use std::ptr::null;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::Memory::{CreateFileMappingW, MapViewOfFile, FILE_MAP_READ, PAGE_READONLY};

/// Exo 2 has Latin and Cyrillic letters.
pub const REGULAR: &[u8] = include_bytes!("../assets/Exo2-Regular.ttf");
pub const SEMIBOLD: &[u8] = include_bytes!("../assets/Exo2-SemiBold.ttf");

/// Windows fonts that cover the scripts of the Asian game clients, one for each script.
const SYSTEM_FONTS: [&[&str]; 4] =
    [&["malgun.ttf"], &["msjh.ttc", "msyh.ttc"], &["YuGothR.ttc", "YuGothM.ttc", "msgothic.ttc"], &["LeelawUI.ttf", "tahoma.ttf"]];

/// They take a hundred megabytes, so they stay in their files, and only the letters that are drawn are read.
pub fn system_fonts() -> Vec<&'static [u8]> {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from(r"C:\Windows"));
    fonts_in(&Path::new(&windows).join("Fonts"))
}

fn fonts_in(folder: &Path) -> Vec<&'static [u8]> {
    // egui panics when it is given a damaged one.
    let font = |name: &&str| map_file(&folder.join(name)).filter(|font| FontRef::try_from_slice(font).is_ok());
    SYSTEM_FONTS.iter().filter_map(|names| names.iter().find_map(font)).collect()
}

/// The file as a part of the memory. Windows reads only what is looked at, and shares it with the other
/// programs that use the same file. It stays there until this program ends.
fn map_file(path: &Path) -> Option<&'static [u8]> {
    // Nobody may write to it from now on, or what is behind the reference would change.
    let file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).ok()?;
    let size = usize::try_from(file.metadata().ok()?.len()).ok()?;
    let view = unsafe {
        let mapping = CreateFileMappingW(file.as_raw_handle(), null(), PAGE_READONLY, 0, 0, null());
        if mapping.is_null() {
            return None; // an empty file, for example
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0).Value;
        CloseHandle(mapping); // the view does not need it
        view
    };
    std::mem::forget(file);
    (!view.is_null()).then(|| unsafe { std::slice::from_raw_parts(view.cast(), size) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_can_be_read_in_its_place() {
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        assert_eq!(map_file(&fonts.join("Exo2-Bold.ttf")), None);
        let path = fonts.join("Exo2-Regular.ttf");
        assert!(map_file(&path) == Some(REGULAR));
        // It cannot change any more.
        assert!(OpenOptions::new().write(true).open(path).is_err());
    }

    #[test]
    fn a_damaged_font_is_left_out() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/damaged-fonts");
        std::fs::create_dir_all(&folder).unwrap();
        for (name, content) in [("malgun.ttf", &[0x5a; 1000][..]), ("tahoma.ttf", REGULAR)] {
            // It may be there from the last time, and then it is the same.
            let _ = std::fs::write(folder.join(name), content);
        }
        assert!(fonts_in(&folder) == [REGULAR]);
    }
}
