//! Colours, fonts and the common look of egui widgets.

pub use paint::{Theme, THEMES};

use eframe::egui::style::{KineticScrollStyle, ScrollFadeStyle, ScrollStyle};
use eframe::egui::{self, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke};
use item::Rarity;
use paint::{rgb, REGULAR, SEMIBOLD};
use pricing::Confidence;
use settings::ThemeName;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, LazyLock};

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The colours everything is drawn with right now. The interface lives in one thread.
pub fn theme() -> &'static Theme {
    THEMES[CURRENT.load(Relaxed) as usize]
}

pub fn confidence_color(confidence: Confidence) -> Color32 {
    let t = theme();
    match confidence {
        Confidence::High => t.good,
        Confidence::Medium => t.warn,
        Confidence::Low => t.bad,
        Confidence::None => t.faint,
    }
}

/// The colours the game uses for item names, a little lighter so that they stay readable.
pub fn rarity_color(rarity: Rarity) -> Color32 {
    match rarity {
        Rarity::Normal => rgb(0xd8d8d8),
        Rarity::Magic => rgb(0xa3a8ff),
        Rarity::Rare => rgb(0xfcf37a),
        Rarity::Unique => rgb(0xf0a26c),
        Rarity::Currency => rgb(0xd6c08a),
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

/// The colour of the damage of one element.
pub fn element_color(name: &str) -> Option<Color32> {
    Some(rgb(match name {
        "Fire" => 0xff9a80,
        "Cold" => 0x7cc0ff,
        "Lightning" => 0xffe95c,
        _ => return None,
    }))
}

/// What an empty field shows as an example: fainter than what is typed there, but not too faint to read.
pub fn example_ink(t: &Theme) -> Color32 {
    t.faint.gamma_multiply(0.85)
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semibold(size: f32) -> FontId {
    // Shared, or every text would allocate the name again.
    static NAME: LazyLock<Arc<str>> = LazyLock::new(|| "semibold".into());
    FontId::new(size, FontFamily::Name(NAME.clone()))
}

/// `extra` are fonts for the languages of the client that ours has no letters for.
pub fn install_fonts(context: &egui::Context, extra: Vec<&'static [u8]>) {
    let mut fonts = FontDefinitions::empty();
    let fallback: Vec<String> = (0..extra.len()).map(|i| format!("extra-{i}")).collect();
    let ours = [("exo".to_string(), REGULAR), ("exo-semibold".to_string(), SEMIBOLD)];
    for (name, data) in ours.into_iter().chain(fallback.iter().cloned().zip(extra)) {
        fonts.font_data.insert(name, Arc::new(FontData::from_static(data)));
    }
    for (family, name) in
        [(FontFamily::Proportional, "exo"), (FontFamily::Monospace, "exo"), (FontFamily::Name("semibold".into()), "exo-semibold")]
    {
        fonts.families.insert(family, [vec![name.to_string()], fallback.clone()].concat());
    }
    context.set_fonts(fonts);
}

/// Whether our own font has no letters for it, and it takes one of Windows.
pub fn needs_system_fonts(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x0e00..=0x0e7f | 0x1100..=0x11ff | 0x3000..=0x9fff | 0xac00..=0xd7af | 0xff00..=0xffef))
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
        style.spacing.interact_size = vec2(40.0, 18.0);
        // The thin bar is there without the mouse too, or a page that ends between two lines would look like all of it. The last
        // line is as bright as the others, and nothing goes on moving after the hand has stopped.
        style.spacing.scroll = ScrollStyle {
            bar_width: 6.0,
            dormant_handle_opacity: 0.3,
            fade: ScrollFadeStyle { strength: 0.0, ..Default::default() },
            kinetic: KineticScrollStyle { decay_time: 0.0, rubber_band: false, ..Default::default() },
            ..ScrollStyle::floating()
        };
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.35;
        // The panel is hardly wider, and what does not fit into it is cut off.
        style.spacing.tooltip_width = 440.0;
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
        v.selection.bg_fill = t.selected;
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
            // These are drawn a little fainter than the others.
            let examples = [t.inset].map(|background| (example_ink(t), background));
            let units = [t.text, t.faint].map(|ink| crate::widgets::unit_ink(ink, t));
            let rows = [t.background, t.surface, t.hover, t.selected, t.inset];
            for (ink, background) in examples.into_iter().chain(units.into_iter().flat_map(|ink| rows.map(|row| (ink, row)))) {
                let ratio = contrast(background.blend(ink), background);
                assert!(ratio >= 4.5, "{:?}: {ink:?} on {background:?} is only {ratio:.2}", t.name);
            }
        }
    }

    /// The option that is on in a list of choices, and the selected text in a field.
    #[test]
    fn what_is_chosen_is_readable() {
        let context = egui::Context::default();
        for t in THEMES {
            apply(&context, t.name);
            let visuals = context.global_style().visuals.clone();
            let (ink, wash) = (visuals.selection.stroke.color, visuals.selection.bg_fill);
            for under in [visuals.window_fill, visuals.extreme_bg_color] {
                let ratio = contrast(ink, under.blend(wash));
                assert!(ratio >= 4.5, "{:?}: only {ratio:.2}", t.name);
            }
        }
    }

    #[test]
    fn every_type_of_tablets_has_its_own_color() {
        let colors: std::collections::HashSet<Color32> = item::table::types().iter().map(|t| tablet_color(t.name())).collect();
        assert_eq!(colors.len(), item::table::types().len());
        assert!(!colors.contains(&tablet_color("Another Tablet")));
    }

    /// They stand on small buttons. These get lighter when somebody points at them, and then the word is as bright as any other.
    #[test]
    fn every_element_is_readable_on_its_button() {
        for t in THEMES {
            for name in ["Fire", "Cold", "Lightning"] {
                let ratio = contrast(element_color(name).unwrap(), t.hover);
                assert!(ratio >= 4.5, "{:?}: {name} is only {ratio:.2}", t.name);
            }
            assert!(contrast(t.text, t.line) >= 4.5, "{:?}", t.name);
        }
    }

    #[test]
    fn only_asian_names_need_system_fonts() {
        assert!(!needs_system_fonts("Ancestral Progression · Путевой камень – Pierre de téléportation"));
        for name in ["경로석", "換界石", "ウェイストーン", "ศิลานำทาง"] {
            assert!(needs_system_fonts(name), "{name}");
        }
    }
}
