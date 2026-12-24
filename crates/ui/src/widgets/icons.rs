//! The icons, and the sign of the program itself.

use super::stroke;
use crate::theme::theme;
use eframe::egui::{vec2, Color32, Painter, Pos2, Shape, Stroke, Vec2};
use std::f32::consts::TAU;

// ---------- icons ----------

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Icon {
    Close,
    Minimize,
    Settings,
    Open,
    Copy,
    Trash,
    Refresh,
    Paste,
    Plus,
    Minus,
    Check,
    Warning,
    Instant,
    Person,
    Hide,
    Sort,
    Shop,
    Search,
    Edit,
    Clock,
}

/// Points around a centre, given in units of `r`.
pub(super) fn at(c: Pos2, r: f32, points: &[(f32, f32)]) -> Vec<Pos2> {
    points.iter().map(|(x, y)| c + vec2(x * r, y * r)).collect()
}

pub(super) fn arc(c: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    (0..=20).map(|i| c + Vec2::angled((from + (to - from) * i as f32 / 20.0) * TAU) * r).collect()
}

/// Draws the icon about `2 * r` pixels in size.
pub(crate) fn icon(painter: &Painter, icon: Icon, c: Pos2, r: f32, color: Color32) {
    let s = stroke((r * 0.27).max(1.3), color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(at(c, r, points), s));
    };
    let closed = |points: &[(f32, f32)]| {
        painter.add(Shape::closed_line(at(c, r, points), s));
    };
    let filled = |points: &[(f32, f32)]| {
        painter.add(Shape::convex_polygon(at(c, r, points), color, Stroke::NONE));
    };
    match icon {
        Icon::Close => {
            line(&[(-0.7, -0.7), (0.7, 0.7)]);
            line(&[(-0.7, 0.7), (0.7, -0.7)]);
        }
        Icon::Minimize => line(&[(-0.8, 0.5), (0.8, 0.5)]),
        Icon::Settings => {
            for (y, knob) in [(-0.7, 0.35), (0.0, -0.4), (0.7, 0.15)] {
                line(&[(-1.0, y), (1.0, y)]);
                painter.circle_filled(c + vec2(knob, y) * r, r * 0.32, color);
            }
        }
        Icon::Open => {
            line(&[(-0.1, -0.7), (-0.8, -0.7), (-0.8, 0.8), (0.7, 0.8), (0.7, 0.1)]);
            line(&[(-0.1, 0.1), (0.85, -0.85)]);
            line(&[(0.3, -0.85), (0.85, -0.85), (0.85, -0.3)]);
        }
        Icon::Copy => {
            closed(&[(-0.35, -0.4), (0.8, -0.4), (0.8, 0.9), (-0.35, 0.9)]);
            line(&[(-0.7, 0.45), (-0.8, 0.45), (-0.8, -0.85), (0.35, -0.85), (0.35, -0.75)]);
        }
        Icon::Trash => {
            line(&[(-0.85, -0.55), (0.85, -0.55)]);
            line(&[(-0.3, -0.6), (-0.3, -0.9), (0.3, -0.9), (0.3, -0.6)]);
            line(&[(-0.6, -0.5), (-0.5, 0.9), (0.5, 0.9), (0.6, -0.5)]);
        }
        Icon::Refresh => {
            painter.add(Shape::line(arc(c, r * 0.8, 0.02, 0.8), s));
            filled(&[(0.95, -0.85), (0.95, -0.05), (0.2, -0.45)]);
        }
        Icon::Paste => {
            closed(&[(-0.75, -0.65), (0.75, -0.65), (0.75, 0.95), (-0.75, 0.95)]);
            filled(&[(-0.4, -0.95), (0.4, -0.95), (0.4, -0.35), (-0.4, -0.35)]);
        }
        Icon::Hide => line(&[(-0.75, -0.3), (0.0, 0.4), (0.75, -0.3)]),
        Icon::Sort => {
            for (y, end) in [(-0.65, 0.9), (0.0, 0.35), (0.65, -0.2)] {
                line(&[(-0.9, y), (end, y)]);
            }
        }
        Icon::Shop => {
            // A label with a price, on a string.
            closed(&[(-0.9, -0.15), (-0.15, -0.9), (0.9, -0.9), (0.9, 0.15), (0.15, 0.9)]);
            painter.circle_filled(c + vec2(0.42, -0.42) * r, r * 0.2, color);
        }
        Icon::Search => {
            painter.add(Shape::closed_line(arc(c + vec2(-0.2, -0.2) * r, r * 0.62, 0.0, 1.0), s));
            line(&[(0.27, 0.27), (0.9, 0.9)]);
        }
        Icon::Edit => {
            // A pencil.
            closed(&[(-0.9, 0.9), (-0.72, 0.2), (0.35, -0.87), (0.87, -0.35), (-0.2, 0.72)]);
            line(&[(0.05, -0.57), (0.57, -0.05)]);
        }
        Icon::Clock => {
            // The kind that is stopped with a press.
            let c = c + vec2(0.0, 0.15) * r;
            painter.add(Shape::closed_line(arc(c, r * 0.8, 0.0, 1.0), s));
            painter.add(Shape::line(at(c, r, &[(0.0, -0.4), (0.0, 0.05), (0.3, 0.25)]), s));
            line(&[(-0.3, -1.0), (0.3, -1.0)]);
        }
        Icon::Plus => {
            line(&[(-0.75, 0.0), (0.75, 0.0)]);
            line(&[(0.0, -0.75), (0.0, 0.75)]);
        }
        Icon::Minus => line(&[(-0.75, 0.0), (0.75, 0.0)]),
        Icon::Check => line(&[(-0.75, 0.05), (-0.2, 0.6), (0.8, -0.6)]),
        Icon::Warning => {
            closed(&[(0.0, -0.9), (0.95, 0.75), (-0.95, 0.75)]);
            line(&[(0.0, -0.3), (0.0, 0.2)]);
            painter.circle_filled(c + vec2(0.0, 0.48) * r, r * 0.13, color);
        }
        Icon::Instant => {
            filled(&[(0.25, -1.0), (0.1, 0.1), (-0.6, 0.1)]);
            filled(&[(-0.25, 1.0), (-0.1, -0.1), (0.6, -0.1)]);
        }
        Icon::Person => {
            painter.circle_filled(c + vec2(0.0, -0.45) * r, r * 0.42, color);
            filled(&[(-0.8, 0.9), (-0.65, 0.3), (-0.3, 0.1), (0.3, 0.1), (0.65, 0.3), (0.8, 0.9)]);
        }
    }
}

/// The program's own sign: a waystone.
pub(crate) fn logo(painter: &Painter, c: Pos2, r: f32) {
    let t = theme();
    let stone = [(0.0, -1.0), (0.72, -0.55), (0.72, 0.55), (0.0, 1.0), (-0.72, 0.55), (-0.72, -0.55)];
    painter.add(Shape::convex_polygon(at(c, r, &stone), t.accent.gamma_multiply(0.22), stroke((r * 0.14).max(1.2), t.accent)));
    painter.add(Shape::convex_polygon(at(c, r, &[(0.0, -0.5), (0.3, 0.0), (0.0, 0.5), (-0.3, 0.0)]), t.accent, Stroke::NONE));
}
