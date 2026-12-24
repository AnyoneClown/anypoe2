//! What tells about the maps over the game: the card with the experience, and the clock.

use crate::card::{blank, line, line_to, plate, rounded, size_of, SIDE, TOTAL_HEIGHT};
use crate::stamps::{named, width, write, Picture, Weight};
use epaint::Color32;
use marks::{Clock, Progress};
use settings::ThemeName;

const CLOCK: (f32, f32) = (148.0, 52.0);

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

/// The clock of the map, for a game that is this high. It always has the same size, and every digit its place.
pub fn draw_clock(clock: &Clock, game_height: i32, theme: ThemeName) -> Picture {
    let (t, s) = (named(theme), size_of(game_height));
    let (mut picture, [left, top, ..]) = plate((CLOCK.0 * s).round() as i32, (CLOCK.1 * s).round() as i32, s, t);
    let (size, x) = (22.0 * s, left + SIDE * s);
    let ink = if clock.is_running { t.text } else { t.faint };
    digits(&mut picture, &clock.time, size, (x, (top + 24.0 * s).round()), ink);
    line(&mut picture, Weight::Regular, 12.0 * s, (x, top + 38.0 * s), &clock.note, t.faint);
    picture
}

/// Every digit takes as much room as the widest one, so that nothing moves with the seconds.
fn digits(picture: &mut Picture, text: &str, size: f32, (mut x, baseline): (f32, f32), ink: Color32) {
    let of = |sign: char| width(Weight::Semibold, sign.encode_utf8(&mut [0; 4]), size);
    let widest = ('0'..='9').map(of).fold(0.0, f32::max);
    for sign in text.chars() {
        let room = if sign.is_ascii_digit() { widest } else { of(sign) };
        write(picture, Weight::Semibold, sign.encode_utf8(&mut [0; 4]), size, (x + (room - of(sign)) / 2.0, baseline), ink);
        x += room;
    }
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
        let look = |time: &str| {
            let clock = Clock { time: time.into(), note: "map 188, usually 18:88".into(), is_running: true };
            draw_clock(&clock, 1440, ThemeName::Ember)
        };
        let (one, other) = (look("1:11:11"), look("8:18:88"));
        assert!(is_right(&one) && is_right(&other));
        assert_eq!((one.width - 2 * one.margin, one.height - 2 * one.margin), (148, 52));
        // The colons and everything below them are at the same places.
        let differ = |from: i32, to: i32, rows: std::ops::Range<i32>| {
            rows.flat_map(|y| (from..to).map(move |x| (y * one.width + x) as usize)).any(|i| one.pixels[i] != other.pixels[i])
        };
        assert!(differ(0, one.width, 0..one.margin + 28));
        assert!(!differ(0, one.width, one.margin + 28..one.height));
        assert!(!differ(one.margin + 125, one.width, 0..one.height), "it ends before the edge");
    }
}
