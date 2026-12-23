//! The colours of the themes. The panel and the prices over the game are drawn with the same ones.

use epaint::Color32;
use settings::ThemeName;

pub struct Theme {
    pub name: ThemeName,
    /// The title bar and the footer.
    pub chrome: Color32,
    pub background: Color32,
    /// List rows, buttons and cards.
    pub surface: Color32,
    pub hover: Color32,
    pub selected: Color32,
    /// Fields and everything else that looks pressed in.
    pub inset: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub accent: Color32,
    /// Text on the accent colour.
    pub on_accent: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
}

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Dark stone and gold, like the game itself.
const EMBER: Theme = Theme {
    name: ThemeName::Ember,
    chrome: rgb(0x100d0b),
    background: rgb(0x181411),
    surface: rgb(0x231d18),
    hover: rgb(0x2d251f),
    selected: rgb(0x3a2b19),
    inset: rgb(0x0f0c0a),
    line: rgb(0x40362c),
    text: rgb(0xf0e8dc),
    dim: rgb(0xc0b4a2),
    faint: rgb(0xa09483),
    accent: rgb(0xdcab4e),
    on_accent: rgb(0x1c1306),
    good: rgb(0x86cf83),
    warn: rgb(0xedbf55),
    bad: rgb(0xf58a78),
};

/// The colours of Exiled Exchange 2.
const SLATE: Theme = Theme {
    name: ThemeName::Slate,
    chrome: rgb(0x141a24),
    background: rgb(0x1a202c),
    surface: rgb(0x2d3748),
    hover: rgb(0x364257),
    selected: rgb(0x24405f),
    inset: rgb(0x141924),
    line: rgb(0x4a5568),
    text: rgb(0xedf2f7),
    dim: rgb(0xcbd5e0),
    faint: rgb(0xabb8ca),
    accent: rgb(0x7cc4f8),
    on_accent: rgb(0x0b1a29),
    good: rgb(0x7bdca0),
    warn: rgb(0xf6e05e),
    bad: rgb(0xfc9a9a),
};

/// Deep water: calm and cold.
const ABYSS: Theme = Theme {
    name: ThemeName::Abyss,
    chrome: rgb(0x080e12),
    background: rgb(0x0d161b),
    surface: rgb(0x15232a),
    hover: rgb(0x1c2f38),
    selected: rgb(0x0f3a40),
    inset: rgb(0x070c10),
    line: rgb(0x274049),
    text: rgb(0xe3f1f2),
    dim: rgb(0xaac4c8),
    faint: rgb(0x8ba7ac),
    accent: rgb(0x55d6c2),
    on_accent: rgb(0x04211d),
    good: rgb(0x83d98d),
    warn: rgb(0xefca62),
    bad: rgb(0xf98f8f),
};

pub const THEMES: [&Theme; 3] = [&EMBER, &SLATE, &ABYSS];
