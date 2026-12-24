//! The icon of the program: the waystone from the title bar, computed point by point.

use eframe::egui::IconData;

/// For the taskbar.
pub fn icon() -> IconData {
    const SIZE: u32 = 64;
    IconData { rgba: rgba(SIZE), width: SIZE, height: SIZE }
}

/// The points of a picture of this size, row by row.
pub fn rgba(size: u32) -> Vec<u8> {
    // How far a point is inside a hexagon or a diamond around the centre; negative means outside.
    let hexagon = |x: f32, y: f32| 26.0 - (x.abs() * 0.87 + y.abs() * 0.5).max(y.abs() * 0.9).max(x.abs() * 1.2);
    let diamond = |x: f32, y: f32| 12.0 - (x.abs() * 1.35 + y.abs() * 0.8);
    // Everything is measured in points of the usual size, and an edge is one point of this picture wide.
    let step = 64.0 / size as f32;
    let place = |i: u32| (i as f32 + 0.5) * step - 32.0;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (x, y) = (place(x), place(y));
            let (outer, inner) = (hexagon(x, y), diamond(x, y));
            let gold = (inner / step).clamp(0.0, 1.0).max(((5.0 - outer) / step).clamp(0.0, 1.0));
            let mix = |dark: f32, light: f32| (dark + (light - dark) * gold) as u8;
            rgba.extend([mix(43.0, 220.0), mix(33.0, 171.0), mix(22.0, 78.0), ((outer / step).clamp(0.0, 1.0) * 255.0) as u8]);
        }
    }
    rgba
}
