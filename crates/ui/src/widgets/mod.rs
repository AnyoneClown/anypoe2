//! The building blocks of the interface. Icons are painted, so they need neither a font nor files.
//!
//! Here are the lines, the corners and the text that all of them are made of. The rest is in the files
//! below. The panel takes it from here too, so that a new block changes only its own file.

mod controls;
mod fields;
mod icons;
mod items;

pub(super) use controls::*;
pub(super) use fields::*;
pub(super) use icons::*;
pub(super) use items::*;

use super::theme::theme;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Response, Stroke, Ui};
use std::sync::Arc;

pub(super) const ROUND: CornerRadius = CornerRadius::same(5);

pub(super) fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

// ---------- text ----------

/// One line that ends in `…` when it does not fit.
pub(super) fn elided(painter: &Painter, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    painter.layout_job(job)
}

/// A line of differently coloured pieces.
pub(super) fn pieces(painter: &Painter, font: FontId, parts: &[(&str, Color32)], width: f32) -> Arc<Galley> {
    let mut job = LayoutJob { wrap: TextWrapping::truncate_at_width(width.max(0.0)), ..Default::default() };
    for (text, color) in parts {
        job.append(text, 0.0, TextFormat::simple(font.clone(), *color));
    }
    painter.layout_job(job)
}

/// Draws the galley with its anchor point at `pos` and returns the area it takes.
pub(super) fn put(painter: &Painter, pos: Pos2, anchor: Align2, galley: Arc<Galley>) -> Rect {
    let rect = anchor.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, theme().text);
    rect
}

/// A paragraph that wraps.
pub(super) fn note(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    ui.label(egui::RichText::new(text).size(12.5).color(color))
}
