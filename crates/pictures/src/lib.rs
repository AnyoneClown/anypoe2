//! Pictures of the currencies, the tablets and the types of rare items. The real ones belong to Grinding Gear Games, so they
//! are not a part of this program: `trade` loads them, and here they are kept in a folder next to the program, like a
//! browser does.

use epaint::ColorImage;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, RwLock};
use std::{fs, io};
use trade::Icon;

static PICTURES: RwLock<BTreeMap<String, Arc<ColorImage>>> = RwLock::new(BTreeMap::new());
/// How many times pictures were added.
static VERSION: AtomicUsize = AtomicUsize::new(0);
/// The missing ones may still come.
static AWAITED: AtomicBool = AtomicBool::new(true);

fn folder() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("pictures"))
}

/// Takes the pictures that were loaded before the program was started.
pub fn read_saved() {
    set_pictures(folder().map(|folder| read(&folder)).unwrap_or_default());
}

/// Whether this picture is known by now. That of a type of rare items is in a folder inside the usual one, and only taken
/// from there when the player has such an item: there are hundreds of them. It may have to wait for the disk.
pub fn recall(name: &str) -> bool {
    if picture(name).is_some() {
        return true;
    }
    let png = folder().and_then(|folder| fs::read(folder.join(format!("{name}.png"))).ok());
    let Some(png) = png.filter(|png| decode(png).is_some()) else { return false };
    set_pictures(vec![Icon { name: name.into(), png }]);
    true
}

/// Takes the pictures that have just been loaded, and keeps them for the next start. If they cannot be
/// written, they are only loaded again.
pub fn keep(icons: Vec<Icon>) {
    let _ = folder().map(|folder| save(&folder, &icons));
    set_pictures(icons);
}

/// Until it is known that a picture is not going to come, nothing is drawn in its place: something else
/// would only be there for a moment.
pub fn are_awaited() -> bool {
    AWAITED.load(SeqCst)
}

pub fn stop_waiting() {
    AWAITED.store(false, SeqCst);
}

fn save(folder: &Path, icons: &[Icon]) -> io::Result<()> {
    icons.iter().try_for_each(|icon| {
        let file = folder.join(format!("{}.png", icon.name));
        fs::create_dir_all(file.parent().unwrap_or(folder))?;
        fs::write(file, &icon.png)
    })
}

fn read(folder: &Path) -> Vec<Icon> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    let icon = |file: PathBuf| Some(Icon { name: file.file_stem()?.to_str()?.to_string(), png: fs::read(&file).ok()? });
    files.filter(|file| file.extension().is_some_and(|e| e == "png")).filter_map(icon).collect()
}

/// Pictures that cannot be read are left out.
pub fn set_pictures(icons: Vec<Icon>) {
    let read = icons.into_iter().filter_map(|icon| Some((icon.name, Arc::new(decode(&icon.png)?))));
    PICTURES.write().unwrap_or_else(|e| e.into_inner()).extend(read);
    VERSION.fetch_add(1, SeqCst);
}

/// What was drawn before this number changed may lack pictures that are known now.
pub fn pictures_version() -> usize {
    VERSION.load(SeqCst)
}

pub fn picture(name: &str) -> Option<Arc<ColorImage>> {
    PICTURES.read().unwrap_or_else(|e| e.into_inner()).get(base(name)).cloned()
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size().filter(|size| *size <= 1024 * 1024)?];
    let info = reader.next_frame(&mut pixels).ok()?;
    let size = [info.width as usize, info.height as usize];
    (info.color_type == png::ColorType::Rgba).then(|| ColorImage::from_rgba_unmultiplied(size, &pixels[..info.buffer_size()]))
}

/// `Greater` and `Perfect` orbs have the picture of the usual ones.
pub fn base(currency: &str) -> &str {
    let plain = currency.trim_start_matches("greater-").trim_start_matches("perfect-");
    match plain {
        "exalted-orb" => "exalted",
        "chaos-orb" => "chaos",
        "regal-orb" => "regal",
        "orb-of-augmentation" => "aug",
        "orb-of-transmutation" => "transmute",
        _ => currency, // a better rune or essence looks different
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use epaint::Color32;

    #[test]
    fn pictures_are_read() {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&[200, 200, 200, 255, 90, 90, 90, 0]).unwrap();
        let image = decode(&file).unwrap();
        assert_eq!((image.resolution(), image.pixels()), ([2, 1], &[Color32::from_gray(200), Color32::TRANSPARENT][..]));
        assert!(decode(b"<!DOCTYPE html>").is_none() && decode(&file[..40]).is_none());
    }

    #[test]
    fn saved_pictures_are_there_the_next_time() {
        let folder = std::env::temp_dir().join(format!("waystone-pricer-test-{}", std::process::id()));
        let icon = |name: &str, png: &[u8]| Icon { name: name.into(), png: png.into() };
        save(&folder, &[]).unwrap();
        assert!(!folder.exists() && read(&folder).is_empty());
        save(&folder, &[icon("Breach Tablet", b"old"), icon("chaos", b"two")]).unwrap();
        save(&folder, &[icon("Breach Tablet", b"new")]).unwrap();
        fs::write(folder.join("notes.txt"), "not a picture").unwrap();
        // This one waits in its folder until somebody has such a ring.
        save(&folder, &[icon("Rings/Basetypes/GoldRing", b"ring")]).unwrap();
        assert_eq!(fs::read(folder.join("Rings/Basetypes/GoldRing.png")).unwrap(), b"ring");
        let mut saved: Vec<_> = read(&folder).into_iter().map(|icon| (icon.name, icon.png)).collect();
        fs::remove_dir_all(&folder).unwrap();
        saved.sort();
        assert_eq!(saved, [("Breach Tablet".into(), b"new".to_vec()), ("chaos".into(), b"two".to_vec())]);
    }

    #[test]
    fn better_orbs_share_the_picture() {
        for (currency, picture) in [
            ("perfect-chaos-orb", "chaos"),
            ("greater-orb-of-transmutation", "transmute"),
            ("greater-regal-orb", "regal"),
            ("divine", "divine"),
        ] {
            assert_eq!(base(currency), picture);
        }
    }
}
