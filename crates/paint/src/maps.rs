//! What tells about the maps over the game: the card with the experience, and the clock.

use crate::card::{blank, line, line_to, rounded, size_of, SIDE, TOTAL_HEIGHT};
use crate::stamps::{named, width, write, Picture, Weight};
use crate::Theme;
use epaint::Color32;
use marks::{Clock, Progress};
use settings::ThemeName;

/// Where everything in the clock is, and around it what only fades into the game.
const CLOCK: (f32, f32) = (234.0, 58.0);
const FADE: f32 = 14.0;
/// How long the line in it is.
const LINE: f32 = 124.0;

/// The card with the experience, for a game that is this high.
pub fn draw_progress(progress: &Progress, game_height: i32, theme: ThemeName) -> Picture {
    let (t, s) = (named(theme), size_of(game_height));
    let (mut picture, [left, top, right, bottom], strip) = blank(TOTAL_HEIGHT, s, t);
    let (from, to) = (left + (SIDE + 2.0) * s, right - (SIDE + 2.0) * s);

    line(&mut picture, Weight::Regular, 14.0 * s, (from, top + 18.0 * s), &progress.level, t.dim);
    line_to(&mut picture, 14.0 * s, (to, top + 18.0 * s), &progress.share, t.dim);
    let ink = if progress.is_loss { t.bad } else { t.text };
    line(&mut picture, Weight::Semibold, 28.0 * s, (from, top + 45.0 * s), &progress.headline, ink);
    line_to(&mut picture, 14.0 * s, (to, top + 45.0 * s), &progress.beside, t.dim);

    // The level as the game shows it, and brighter what is new in it.
    let (above, below) = ((top + 68.0 * s).round(), (top + 74.0 * s).round());
    let mut bar = |from_share: f64, to_share: f64, ink: Color32| {
        let at = |share: f64| from + (to - from) * share.clamp(0.0, 1.0) as f32;
        let (begin, end) = (at(from_share).round(), at(to_share).round());
        if end > begin {
            rounded(&mut picture, [begin, above, end, below], ((end - begin) / 2.0).min(3.0 * s), 0.0, ink);
        }
    };
    let [old, now] = progress.bar;
    bar(0.0, 1.0, t.inset);
    bar(0.0, now, t.accent);
    bar(0.0, old, t.accent.lerp_to_gamma(t.background, 0.45));

    for ((what, much), middle) in progress.rows.iter().zip([92.0, 115.0]) {
        line(&mut picture, Weight::Regular, 14.0 * s, (from, top + middle * s), what, t.dim);
        line_to(&mut picture, 14.0 * s, (to, top + middle * s), much, t.text);
    }
    let middle = (strip + bottom) / 2.0;
    let end = line(&mut picture, Weight::Regular, 13.0 * s, (from, middle), &progress.state, t.dim);
    let x = if progress.state.is_empty() { from } else { end + 10.0 * s };
    line(&mut picture, Weight::Regular, 13.0 * s, (x, middle), &progress.died, t.bad);
    line_to(&mut picture, 13.0 * s, (to, middle), &progress.note, t.faint);
    picture
}

/// The clock of the map, for a game that is this high. It has no frame, so it looks like a part of the game and not like a
/// window over it. It always has the same size, and every digit its place.
pub fn draw_clock(clock: &Clock, game_height: i32, theme: ThemeName) -> Picture {
    let (t, s) = (named(theme), size_of(game_height));
    let mut picture = shade((CLOCK.0 * s).round() as i32, (CLOCK.1 * s).round() as i32, (FADE * s).round() as i32, t);
    let (middle, top) = (picture.width as f32 / 2.0, picture.margin as f32);

    let begin =
        digits(&mut picture, &clock.time, 27.0 * s, (middle, (top + 25.0 * s).round()), if clock.is_running { t.text } else { t.dim });
    if clock.is_paused {
        let bars = |x: f32, y: f32| y.abs() < 0.85 && (0.25..0.7).contains(&x.abs());
        picture.shape((begin - 13.0 * s, top + 16.0 * s), 6.5 * s, 1.0, t.accent, bars);
    }

    // It is full when the map has taken as long as they usually do.
    let (above, half) = ((top + 34.0 * s).round() as i32, LINE * s / 2.0);
    let done = if clock.is_running { t.accent } else { t.accent.lerp_to_gamma(t.background, 0.4) };
    for x in (middle - half) as i32..(middle + half) as i32 {
        let at = (x as f32 + 0.5 - (middle - half)) / (2.0 * half);
        let ink = if clock.share.is_some_and(|share| at < share) { done } else { t.line };
        for y in above..above + (2.0 * s).round() as i32 {
            picture.blend(x, y, ink, smooth(at.min(1.0 - at) / 0.18));
        }
    }

    let size = 13.0 * s;
    let begin = middle - width(Weight::Regular, &clock.note, size) / 2.0;
    line(&mut picture, Weight::Regular, size, (begin, top + 47.0 * s), &clock.note, t.dim);
    picture
}

/// From 0 to 1 without a corner.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A dark place that gets lost in the game on all its sides. The words stand where it is darkest.
fn shade(width: i32, height: i32, margin: i32, t: &Theme) -> Picture {
    let mut picture = Picture::with_margin(width, height, margin);
    let (wide, high) = (picture.width as f32 / 2.0, picture.height as f32 / 2.0);
    for y in 0..picture.height {
        let down = 1.0 - (y as f32 + 0.5 - high).abs() / high;
        for x in 0..picture.width {
            let across = 1.0 - (x as f32 + 0.5 - wide).abs() / wide;
            picture.blend(x, y, t.chrome, 0.86 * smooth(across / 0.45) * smooth(down / 0.5));
        }
    }
    picture
}

/// Writes a time around this middle and returns where it begins. Every digit takes as much room as the widest one, so that
/// nothing moves with the seconds.
fn digits(picture: &mut Picture, text: &str, size: f32, (middle, baseline): (f32, f32), ink: Color32) -> f32 {
    let of = |sign: char| width(Weight::Semibold, sign.encode_utf8(&mut [0; 4]), size);
    let widest = ('0'..='9').map(of).fold(0.0, f32::max);
    let room = |sign: char| if sign.is_ascii_digit() { widest } else { of(sign) };
    let begin = middle - text.chars().map(room).sum::<f32>() / 2.0;
    let mut x = begin;
    for sign in text.chars() {
        write(picture, Weight::Semibold, sign.encode_utf8(&mut [0; 4]), size, (x + (room(sign) - of(sign)) / 2.0, baseline), ink);
        x += room(sign);
    }
    begin
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(headline: &str, bar: [f64; 2]) -> Progress {
        Progress {
            level: "Level 96, up from 95".into(),
            share: "100.0%".into(),
            headline: headline.into(),
            is_loss: false,
            beside: "in 188 maps".into(),
            bar,
            rows: [("One map", "10.0%".into()), ("Next level", "≈ 1888 maps, 188 h".into())],
            state: "888 M an hour".into(),
            died: "88 deaths".into(),
            note: "looked 8 h 58 min ago".into(),
        }
    }

    /// Windows adds the colours to the background, so none may be larger than the alpha.
    fn is_right(picture: &Picture) -> bool {
        picture.pixels.iter().all(|p| (0..3).all(|i| (p >> (i * 8)) & 0xff <= p >> 24))
    }

    #[test]
    fn the_card_of_the_experience_is_as_large_in_every_state() {
        for (height, wide, high) in [(1440, 320, 162), (2160, 480, 243), (1080, 288, 146)] {
            for (headline, bar) in [("+888.8%", [0.0, 0.0]), ("−6.3%", [1.0, 1.0]), ("The last level", [0.0, 0.004])] {
                let picture = draw_progress(&progress(headline, bar), height, ThemeName::Ember);
                let edge = picture.margin;
                assert_eq!((picture.width - 2 * edge, picture.height - 2 * edge), (wide, high), "{headline} at {height}");
                assert!(is_right(&picture));
            }
        }
    }

    #[test]
    fn nothing_in_the_clock_moves_with_the_seconds() {
        let look = |time: &str| draw_clock(&clock(time, None, true), 1440, ThemeName::Ember);
        let (one, other) = (look("1:11:11"), look("8:18:88"));
        assert!(is_right(&one) && is_right(&other));
        assert_eq!((one.width - 2 * one.margin, one.height - 2 * one.margin), (234, 58));
        assert!(differ(&one, &other, 0..one.width, 0..one.margin + 28));
        assert!(!differ(&one, &other, 0..one.width, one.margin + 28..one.height));
        // The middle one of the seven signs is a digit between two colons, which stay where they are.
        let middle = one.width / 2;
        assert!(!differ(&one, &other, 0..middle - 60, 0..one.height) && !differ(&one, &other, middle + 60..one.width, 0..one.height));
    }

    #[test]
    fn the_line_in_the_clock_grows_with_the_time() {
        let look = |share: Option<f32>, is_running: bool| draw_clock(&clock("3:42", share, is_running), 1440, ThemeName::Ember);
        let none = look(None, true);
        let middle = none.width / 2;
        let line = none.margin + 34..none.margin + 36;
        let half = look(Some(0.5), true);
        assert!(differ(&none, &half, 0..middle, line.clone()) && !differ(&none, &half, middle..none.width, line));
        // Two bars stand before the time while it does not run.
        let paused = look(None, false);
        assert!(is_right(&paused) && differ(&none, &paused, middle - 45..middle - 32, 0..none.margin + 28));
    }

    #[test]
    fn whatever_the_clock_says_stands_where_it_is_dark() {
        let note = width(Weight::Regular, "map 188  ·  usually 1:18:88", 13.0);
        assert!(note < (CLOCK.0 + 2.0 * FADE) * 0.6, "{note}");
    }

    fn clock(time: &str, share: Option<f32>, is_running: bool) -> Clock {
        Clock { time: time.into(), note: "map 188  ·  usually 18:88".into(), share, is_running, is_paused: !is_running }
    }

    fn differ(one: &Picture, other: &Picture, columns: std::ops::Range<i32>, rows: std::ops::Range<i32>) -> bool {
        rows.flat_map(|y| columns.clone().map(move |x| (y * one.width + x) as usize)).any(|i| one.pixels[i] != other.pixels[i])
    }
}
