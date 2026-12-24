//! Writes the icon of the program as a file for the setup and the shortcuts:
//! `cargo run --example icon -- tools/setup.ico`

#[path = "../src/icon.rs"]
mod icon;

const SIZES: [u32; 5] = [16, 24, 32, 48, 128];

fn main() {
    let path = std::env::args().nth(1).expect("where to write it");
    let usual = icon::icon();
    assert_eq!(usual.rgba, icon::rgba(usual.width));
    let pictures = SIZES.map(|size| (size, bitmap(size)));
    let mut file: Vec<u8> = [0u16, 1, SIZES.len() as u16].iter().flat_map(|n| n.to_le_bytes()).collect();
    let mut offset = 6 + 16 * SIZES.len();
    for (size, picture) in &pictures {
        file.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend((offset as u32).to_le_bytes());
        offset += picture.len();
    }
    pictures.iter().for_each(|(_, picture)| file.extend(picture));
    std::fs::write(path, file).expect("it cannot be written");
}

/// Icons are kept like the oldest bitmaps: from the last row to the first one, blue before red, and with a mask
/// after them that nobody looks at.
fn bitmap(size: u32) -> Vec<u8> {
    let mut picture = Vec::new();
    for value in [40, size, size * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        picture.extend(value.to_le_bytes());
    }
    let rgba = icon::rgba(size);
    for row in rgba.chunks(size as usize * 4).rev() {
        row.chunks(4).for_each(|p| picture.extend([p[2], p[1], p[0], p[3]]));
    }
    let mask = size.div_ceil(32) * 4 * size;
    picture.resize(picture.len() + mask as usize, 0);
    picture
}
