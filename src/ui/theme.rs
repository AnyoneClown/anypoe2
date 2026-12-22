//! Colours, fonts and the common look of egui widgets.

use crate::item::Rarity;
use crate::pricing::Confidence;
use crate::settings::ThemeName;
use eframe::egui::{self, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, LazyLock};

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

const fn rgb(hex: u32) -> Color32 {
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

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The colours everything is drawn with right now. The interface lives in one thread.
pub fn theme() -> &'static Theme {
    THEMES[CURRENT.load(Relaxed) as usize]
}

impl Theme {
    pub fn confidence(&self, confidence: Confidence) -> Color32 {
        match confidence {
            Confidence::High => self.good,
            Confidence::Medium => self.warn,
            Confidence::Low => self.bad,
            Confidence::None => self.faint,
        }
    }
}

/// The colours the game uses for item names, a little lighter so that they stay readable.
pub fn rarity_color(rarity: Rarity) -> Color32 {
    match rarity {
        Rarity::Normal => rgb(0xd8d8d8),
        Rarity::Magic => rgb(0xa3a8ff),
        Rarity::Rare => rgb(0xfcf37a),
        Rarity::Unique => rgb(0xf0a26c),
    }
}

/// The colour of the sign on a tablet of this type.
pub fn tablet_color(base: &str) -> Color32 {
    rgb(match base {
        "Abyss Tablet" => 0x86c95c,
        "Breach Tablet" => 0xb277e8,
        "Delirium Tablet" => 0xaab3e6,
        "Expedition Tablet" => 0x6ea4dc,
        "Irradiated Tablet" => 0xe0a349,
        "Overseer Tablet" => 0xe8694c,
        "Ritual Tablet" => 0xd24a5f,
        "Temple Tablet" => 0xe58a80,
        _ => 0xb0a99c,
    })
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semibold(size: f32) -> FontId {
    // Shared, or every text would allocate the name again.
    static NAME: LazyLock<Arc<str>> = LazyLock::new(|| "semibold".into());
    FontId::new(size, FontFamily::Name(NAME.clone()))
}

pub const SEMIBOLD: &[u8] = include_bytes!("../../assets/Exo2-SemiBold.ttf");

/// Exo 2 has Latin and Cyrillic letters. `extra` are fonts for the other client languages.
pub fn install_fonts(context: &egui::Context, extra: Vec<FontData>) {
    let mut fonts = FontDefinitions::empty();
    let mut fallback = Vec::new();
    for (i, font) in extra.into_iter().enumerate() {
        let name = format!("extra-{i}");
        fallback.push(name.clone());
        fonts.font_data.insert(name, Arc::new(font));
    }
    let regular: &'static [u8] = include_bytes!("../../assets/Exo2-Regular.ttf");
    for (name, data) in [("exo", regular), ("exo-semibold", SEMIBOLD)] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    for (family, name) in
        [(FontFamily::Proportional, "exo"), (FontFamily::Monospace, "exo"), (FontFamily::Name("semibold".into()), "exo-semibold")]
    {
        fonts.families.insert(family, [vec![name.to_string()], fallback.clone()].concat());
    }
    context.set_fonts(fonts);
}

/// Windows fonts that cover the scripts of the Asian game clients, one for each script.
const SYSTEM_FONTS: [&[&str]; 4] =
    [&["malgun.ttf"], &["msjh.ttc", "msyh.ttc"], &["YuGothR.ttc", "YuGothM.ttc", "msgothic.ttc"], &["LeelawUI.ttf", "tahoma.ttf"]];

/// These fonts take tens of megabytes, so they are read only when such a name really appears.
pub fn needs_system_fonts(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x0e00..=0x0e7f | 0x1100..=0x11ff | 0x3000..=0x9fff | 0xac00..=0xd7af | 0xff00..=0xffef))
}

pub fn system_fonts() -> Vec<FontData> {
    let folder = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into()).join("Fonts");
    let load = |names: &&[&str]| names.iter().find_map(|name| std::fs::read(folder.join(name)).ok()).map(FontData::from_owned);
    SYSTEM_FONTS.iter().filter_map(load).collect()
}

/// Makes the theme current and gives egui's own widgets its colours.
pub fn apply(context: &egui::Context, name: ThemeName) {
    let index = THEMES.iter().position(|t| t.name == name).unwrap_or(0);
    CURRENT.store(index as u8, Relaxed);
    let t = theme();

    context.set_theme(egui::Theme::Dark);
    context.all_styles_mut(|style| {
        for font in style.text_styles.values_mut() {
            *font = regular(14.0);
        }
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.scroll = egui::style::ScrollStyle { bar_width: 6.0, ..egui::style::ScrollStyle::floating() };
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.35;
        style.animation_time = 0.1;
        let v = &mut style.visuals;
        v.panel_fill = t.background;
        v.window_fill = t.surface;
        v.window_stroke = Stroke::new(1.0_f32, t.line);
        v.window_corner_radius = CornerRadius::same(6);
        v.menu_corner_radius = CornerRadius::same(6);
        v.extreme_bg_color = t.inset;
        v.text_edit_bg_color = Some(t.inset);
        v.override_text_color = None;
        v.selection.bg_fill = t.accent.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0_f32, t.accent);
        for (w, fill, border, text) in [
            (&mut v.widgets.noninteractive, t.background, t.line, t.dim),
            (&mut v.widgets.inactive, t.surface, t.line, t.text),
            (&mut v.widgets.hovered, t.hover, t.faint, t.text),
            (&mut v.widgets.active, t.inset, t.accent, t.text),
            (&mut v.widgets.open, t.inset, t.accent, t.text),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0_f32, border);
            w.fg_stroke = Stroke::new(1.0_f32, text);
            w.corner_radius = CornerRadius::same(5);
            w.expansion = 0.0;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn luminance(c: Color32) -> f32 {
        let channel = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_text_is_readable_on_every_background() {
        for t in THEMES {
            let texts = [t.text, t.dim, t.faint, t.accent, t.good, t.warn, t.bad];
            let names = [Rarity::Normal, Rarity::Magic, Rarity::Rare, Rarity::Unique].map(rarity_color);
            for background in [t.chrome, t.background, t.surface, t.hover, t.selected, t.inset] {
                for text in texts.iter().chain(&names) {
                    let ratio = contrast(*text, background);
                    assert!(ratio >= 4.5, "{:?}: {text:?} on {background:?} is only {ratio:.2}", t.name);
                }
            }
            assert!(contrast(t.on_accent, t.accent) >= 4.5);
        }
    }

    #[test]
    fn every_type_of_tablets_has_its_own_color() {
        let colors: std::collections::HashSet<Color32> = crate::item::table::types().iter().map(|t| tablet_color(t.name())).collect();
        assert_eq!(colors.len(), crate::item::table::types().len());
        assert!(!colors.contains(&tablet_color("Another Tablet")));
    }

    #[test]
    fn only_asian_names_need_system_fonts() {
        assert!(!needs_system_fonts("Ancestral Progression · Путевой камень – Pierre de téléportation"));
        for name in ["경로석", "換界石", "ウェイストーン", "ศิลานำทาง"] {
            assert!(needs_system_fonts(name), "{name}");
        }
    }
}
