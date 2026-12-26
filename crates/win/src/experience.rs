//! Reads the experience from the words that the game shows over its bar.
//!
//! One press is one picture, only of the place where these words are, and it is forgotten as soon as it has been read. The
//! game gets no key for it.

use super::letters::{set_again, Separators};
use super::ocr::{largest_side, recognize, Gray};
use journal::experience::{self, Experience, Reading as Vote};
use marks::{Area, Point};
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Graphics::Gdi::*;

/// All of these are parts of the height of the game, because everything in it grows with that.
const BAR: f32 = 0.022;
const BAR_REACHES: f32 = 0.65;
/// The words are this close to the lower edge, or closer.
const WORDS: f32 = 0.065;
/// The game shows them a little to the right of the middle, but nobody knows whether it always does.
const LEFT: f32 = -0.3;
const RIGHT: f32 = 0.75;
const AROUND_CURSOR: f32 = 0.5;
/// The capital letters are this high, or a little less.
const LETTER: f32 = 0.009;

/// Reading takes less than a second. After this long the computer has something else to do, and the player too.
const PATIENCE: Duration = Duration::from_secs(6);

/// How high they are made before they are read, in pixels. None of these is good for every number.
const HEIGHTS: [f32; 4] = [20.0, 30.0, 40.0, 55.0];
/// The middle of every letter is at least as bright as this.
const BRIGHT: i32 = 200;
/// How the picture is made ready: what is darker than this is not a letter, and how the separators of the numbers are set
/// again. What is behind the words shines through with a brightness of up to 70, but only where it is white, and the thin
/// parts of the letters are not much brighter. So it is not known which of these is the best one.
const WAYS: [(i32, Option<Separators>); 6] =
    [(70, None), (45, Some(Separators::Gone)), (70, Some(Separators::Apart)), (45, Some(Separators::Apart)), (90, None), (45, None)];

fn part(game: Area, share: f32) -> i32 {
    (game.height as f32 * share).round() as i32
}

/// The bar lies along the lower edge, between the flasks and the skills.
pub(super) fn is_on_bar(game: Area, (x, y): Point) -> bool {
    let (middle, bottom) = (game.left + game.width / 2, game.top + game.height);
    (x - middle).abs() <= part(game, BAR_REACHES) && (bottom - part(game, BAR)..bottom).contains(&y)
}

/// Where the answer goes, so that it covers neither the bar nor the words over it.
pub(super) fn above_words(game: Area, (x, _): Point) -> Point {
    (x, game.top + game.height - part(game, 0.12))
}

fn words_area(game: Area, (x, _): Point) -> Area {
    let (middle, around) = (game.left + game.width / 2, part(game, AROUND_CURSOR));
    let left = (middle + part(game, LEFT)).min(x - around).max(game.left);
    let right = (middle + part(game, RIGHT)).max(x + around).min(game.left + game.width);
    let height = part(game, WORDS);
    Area { left, top: game.top + game.height - height, width: right - left, height }
}

/// How bright the place of the words is.
pub(super) struct Picture {
    gray: Gray,
    game_height: usize,
    /// The panel hides a part of this place, and maybe some of the words.
    pub is_covered: bool,
}

/// Takes the picture. What the panel says is no part of it: there may be numbers of the experience too.
pub(super) fn look(game: Area, cursor: Point, panel: Option<Area>) -> Option<Picture> {
    let area = words_area(game, cursor);
    let (width, height) = (usize::try_from(area.width).ok()?, usize::try_from(area.height).ok()?);
    let pixels = copy_screen(area)?.into_iter().map(brightness).collect();
    let mut gray = Gray { width, height, pixels };
    let hidden = panel.map(|panel| Area { left: panel.left - area.left, top: panel.top - area.top, ..panel });
    let is_covered = hidden.is_some_and(|hidden| blacken(&mut gray, hidden));
    Some(Picture { gray, game_height: game.height as usize, is_covered })
}

/// Takes this part out of the picture. Tells whether there is such a part.
fn blacken(picture: &mut Gray, part: Area) -> bool {
    let within = |from: i32, length: i32, size: usize| {
        let at = |value: i32| value.clamp(0, size as i32) as usize;
        at(from)..at(from + length)
    };
    let (columns, rows) = (within(part.left, part.width, picture.width), within(part.top, part.height, picture.height));
    if columns.is_empty() || rows.is_empty() {
        return false;
    }
    for row in rows {
        picture.pixels[row * picture.width..][columns.clone()].fill(0);
    }
    true
}

/// That of the brightest of the three colours.
fn brightness(pixel: u32) -> u8 {
    (0..3).map(|color| (pixel >> (color * 8)) as u8).max().unwrap_or_default()
}

fn copy_screen(area: Area) -> Option<Vec<u32>> {
    let mut pixels = vec![0u32; (area.width * area.height) as usize];
    unsafe {
        let screen = GetDC(null_mut());
        let copy = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, area.width, area.height);
        let previous = SelectObject(copy, bitmap);
        let is_copied = BitBlt(copy, 0, 0, area.width, area.height, screen, area.left, area.top, SRCCOPY) != 0;
        SelectObject(copy, previous);
        let mut info = bitmap_info(area.width, area.height);
        let lines = GetDIBits(copy, bitmap, 0, area.height as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        DeleteObject(bitmap);
        DeleteDC(copy);
        ReleaseDC(null_mut(), screen);
        (is_copied && lines == area.height).then_some(pixels)
    }
}

fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // the first line is the top one
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..unsafe { zeroed() }
        },
        bmiColors: [unsafe { zeroed() }],
    }
}

pub(super) enum Reading {
    Done(Experience),
    /// The numbers are not there, or they do not agree with each other.
    Unclear,
    /// This Windows has no text recognition.
    Impossible,
}

/// Reads the picture in several ways, until they agree: a mistake is hardly the same twice. It takes a while, so it needs a
/// thread of its own.
pub(super) fn read(Picture { gray: picture, game_height, is_covered }: &Picture) -> Reading {
    let Some(largest) = largest_side() else { return Reading::Impossible };
    let until = Instant::now() + PATIENCE;
    let letter = (*game_height as f32 * LETTER).max(1.0);
    let mut votes = Vec::new();
    for times in enlargements(letter, largest / picture.width.max(1)) {
        for (dark, separators) in WAYS {
            let mut ready = enlarged(&ink(picture, dark), times);
            if let Some(separators) = separators {
                ready = set_again(&ready, (letter * times as f32) as usize, separators);
            }
            votes.extend(recognize(&ready, until).and_then(|words| experience::read(&words)));
            if let Some(experience) = elected(&votes, false).filter(|best| is_whole(&votes, *best, *is_covered)) {
                return Reading::Done(experience);
            }
        }
    }
    elected(&votes, true).filter(|best| is_whole(&votes, *best, *is_covered)).map_or(Reading::Unclear, Reading::Done)
}

/// Beside the panel there may be only a piece of the words. When the number after this one was read too, nothing of it is
/// missing.
fn is_whole(votes: &[Vote], experience: Experience, is_covered: bool) -> bool {
    !is_covered || votes.iter().any(|vote| vote.experience == experience && vote.is_sure)
}

/// How many times larger the picture is made. Never twice the same, or a mistake would confirm itself.
fn enlargements(letter: f32, most: usize) -> Vec<usize> {
    let mut all: Vec<_> = HEIGHTS.iter().map(|height| ((height / letter).round() as usize).clamp(1, most.max(1))).collect();
    all.dedup();
    all
}

/// What most of them say. Before the last one it has to be clear already.
fn elected(votes: &[Vote], is_end: bool) -> Option<Experience> {
    let count = |experience| votes.iter().filter(|vote| vote.experience == experience).count();
    let best = votes.iter().map(|vote| vote.experience).max_by_key(|experience| count(*experience))?;
    let second = votes.iter().map(|vote| vote.experience).filter(|other| *other != best).map(count).max().unwrap_or_default();
    let is_sure = count(best) > 1 || votes.iter().any(|vote| vote.experience == best && vote.is_sure);
    let is_clear = if is_end { count(best) > second && is_sure } else { count(best) >= second + 2 };
    is_clear.then_some(best)
}

/// Only the letters are left, white on black.
fn ink(picture: &Gray, dark: i32) -> Gray {
    let ink = |pixel: &u8| ((*pixel as i32 - dark) * 255 / (BRIGHT - dark)).clamp(0, 255) as u8;
    Gray { pixels: picture.pixels.iter().map(ink).collect(), ..*picture }
}

/// The same picture so many times larger, with smooth edges.
fn enlarged(picture: &Gray, times: usize) -> Gray {
    let Gray { width, height, pixels } = picture;
    // Where the middle of a new pixel is among the old ones: the one before it, and how far it is from there.
    let place = |at: usize, length: usize| {
        let at = ((2 * at + 1) as f32 / (2 * times) as f32 - 0.5).clamp(0.0, (length - 1) as f32);
        (at as usize, (at as usize + 1).min(length - 1), at.fract())
    };
    let columns: Vec<_> = (0..width * times).map(|x| place(x, *width)).collect();
    let mut larger = Vec::with_capacity(pixels.len() * times * times);
    for y in 0..height * times {
        let (above, below, down) = place(y, *height);
        let (above, below) = (&pixels[above * width..][..*width], &pixels[below * width..][..*width]);
        larger.extend(columns.iter().map(|&(left, right, along)| {
            let between = |row: &[u8]| row[left] as f32 * (1.0 - along) + row[right] as f32 * along;
            (between(above) * (1.0 - down) + between(below) * down).round() as u8
        }));
    }
    Gray { width: width * times, height: height * times, pixels: larger }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wide;

    const GAME: Area = Area { left: 100, top: 50, width: 2560, height: 1440 };

    #[test]
    fn only_the_bar_is_the_bar() {
        for (point, wanted) in [
            ((1380, 1477), true),
            ((1236, 1489), true),
            ((1380, 1490), false),
            ((1380, 1440), false),
            ((140, 1480), false),
            ((2600, 1480), false),
        ] {
            assert_eq!(is_on_bar(GAME, point), wanted, "{point:?}");
        }
    }

    #[test]
    fn the_picture_is_only_that_of_the_words_and_the_answer_is_not_over_them() {
        let area = words_area(GAME, (1236, 1480));
        assert_eq!((area.top, area.top + area.height), (1490 - 94, 1490));
        assert!(area.left <= 1380 - 432 && area.left + area.width >= 1380 + 1080 && area.left + area.width <= 2660);
        // The words may be beside the cursor.
        assert!(words_area(GAME, (600, 1480)).left == 100 && words_area(GAME, (1000, 1480)).left == 280);
        assert_eq!(above_words(GAME, (1236, 1480)), (1236, 1490 - 173));
    }

    #[test]
    fn what_the_panel_says_is_not_read() {
        let left = |part: Area| {
            let mut picture = Gray { width: 5, height: 3, pixels: vec![9; 15] };
            let is_covered = blacken(&mut picture, part);
            (is_covered, picture.pixels.chunks(5).map(|row| row.iter().filter(|pixel| **pixel == 9).count()).collect::<Vec<_>>())
        };
        // It reaches from far above down to the lower edge, and hides two columns.
        assert_eq!(left(Area { left: 2, top: -900, width: 2, height: 903 }), (true, vec![3, 3, 3]));
        assert_eq!(left(Area { left: -4, top: 1, width: 5, height: 1 }), (true, vec![5, 4, 5]));
        assert_eq!(left(Area { left: -10, top: -10, width: 90, height: 90 }), (true, vec![0, 0, 0]));
        // Beside this place, on each side and above it.
        for (left_edge, top) in [(-3, 0), (5, 0), (0, -3)] {
            assert_eq!(left(Area { left: left_edge, top, width: 3, height: 3 }), (false, vec![5, 5, 5]));
        }
    }

    #[test]
    fn only_the_letters_are_left() {
        // What shines through, the edge of a letter, a word and a number.
        let pixels = [0x3c4532, 0x8c8264, 0xc8bb91, 0xd2d2d2].map(brightness).to_vec();
        assert_eq!(ink(&Gray { width: 4, height: 1, pixels }, 80).pixels, [0, 127, 255, 255]);
        let flat = Gray { width: 3, height: 2, pixels: vec![77; 6] };
        let larger = enlarged(&flat, 3);
        assert_eq!((larger.width, larger.height, larger.pixels), (9, 6, vec![77; 54]));
        let edge = enlarged(&Gray { width: 2, height: 1, pixels: vec![0, 200] }, 2);
        assert_eq!(edge.pixels, [0, 50, 150, 200, 0, 50, 150, 200]);
    }

    #[test]
    fn nothing_is_read_twice_in_the_same_size() {
        let sizes = |height: f32, width: usize| enlargements(height * LETTER, 10_000 / width);
        assert_eq!((sizes(1080.0, 1134), sizes(1440.0, 1512), sizes(2160.0, 2268)), (vec![2, 3, 4, 6], vec![2, 3, 4], vec![1, 2, 3]));
        // Windows reads no picture that is wider.
        assert_eq!((sizes(1080.0, 1770), sizes(2160.0, 3840), sizes(2160.0, 20_000)), (vec![2, 3, 4, 5], vec![1, 2], vec![1]));
    }

    #[test]
    fn a_mistake_is_outvoted() {
        let vote = |points, is_sure| Vote { experience: Experience::new(points).unwrap(), is_sure };
        let elected = |votes: &[Vote], is_end| elected(votes, is_end).map(Experience::points);
        assert_eq!((elected(&[], true), elected(&[vote(700, false)], true)), (None, None));
        assert_eq!((elected(&[vote(700, true)], false), elected(&[vote(700, true)], true)), (None, Some(700)));
        assert_eq!(elected(&[vote(700, false), vote(700, false)], false), Some(700));
        let mixed = [vote(790, true), vote(700, false), vote(700, true)];
        assert_eq!((elected(&mixed, false), elected(&mixed, true)), (None, Some(700)));
        assert_eq!(elected(&[vote(790, true), vote(700, true)], true), None);
    }

    #[test]
    fn beside_the_panel_the_number_after_it_has_to_be_read_too() {
        let vote = |points, is_sure| Vote { experience: Experience::new(points).unwrap(), is_sure };
        let (votes, read) = ([vote(700, false), vote(700, false), vote(790, true)], Experience::new(700).unwrap());
        assert_eq!((is_whole(&votes, read, false), is_whole(&votes, read, true)), (true, false));
        assert!(is_whole(&[vote(700, false), vote(700, true)], read, true));
    }

    /// The words of the game over some noise, as large as they are in a game of this height. They are drawn four times as
    /// large at first, because Windows moves the lines of small letters to whole pixels, and a game does not.
    fn drawn(lines: &[String], font: &str, game_height: usize) -> Picture {
        let (width, height) = (game_height * 21 / 20, game_height * 65 / 1000);
        let (wide_width, letter) = (4 * width, game_height as f32 * 0.0092 * 4.0);
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let info = bitmap_info(wide_width as i32, 4 * height as i32);
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let previous = SelectObject(dc, bitmap);
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), wide_width * 4 * height);
            for (at, pixel) in pixels.iter_mut().enumerate() {
                *pixel = [0x1a1510, 0x33302a, 0x453c32, 0x201a16][(at / 28 + at / wide_width / 20) % 4];
            }
            let face = wide(font);
            let font = CreateFontW(-letter as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
            let before = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0x91bbc8);
            for (number, text) in lines.iter().enumerate() {
                let text = wide(text);
                let top = height as f32 * 0.5 + number as f32 * letter * 1.2;
                TextOutW(dc, (wide_width * 2 / 5) as i32, top as i32, text.as_ptr(), text.len() as i32 - 1);
            }
            GdiFlush();
            let average = |at: usize| {
                let first = at / width * 4 * wide_width + at % width * 4;
                let all = (0..16).map(|inner| brightness(pixels[first + inner / 4 * wide_width + inner % 4]) as u32);
                (all.sum::<u32>() / 16) as u8
            };
            let pixels = (0..width * height).map(average).collect();
            SelectObject(dc, before);
            SelectObject(dc, previous);
            DeleteObject(font);
            DeleteObject(bitmap);
            DeleteDC(dc);
            Picture { gray: Gray { width, height, pixels }, game_height, is_covered: false }
        }
    }

    /// `cargo test -p win -- --ignored --nocapture drawn_words`
    #[test]
    #[ignore = "needs the text recognition of Windows"]
    fn drawn_words_beside_the_panel_are_read_and_a_piece_of_them_is_not() {
        let lines =
            ["Level 95 (35%)", "Current Exp: 2,958,905,417 / Next Level: 3,111,280,300", "Exp Per Hour: 73,120,400"].map(String::from);
        let (width, height) = (1440 * 21 / 20, 1440 * 65 / 1000);
        // The words begin at two fifths of the picture and take about a fifth of it.
        let read_beside = |left: usize| {
            let mut picture = drawn(&lines, "Palatino Linotype", 1440);
            let panel = Area { left: left as i32, top: -1000, width: 552, height: 1000 + height };
            picture.is_covered = blacken(&mut picture.gray, panel);
            let found = match read(&picture) {
                Reading::Done(experience) => Some(experience.points()),
                _ => None,
            };
            println!("the panel from {left} to {} of {width}: {found:?}", left + 552);
            found
        };
        let all: Vec<_> = (0..width).step_by(48).map(read_beside).collect();
        assert!(all.iter().flatten().all(|points| *points == 2_958_905_417), "{all:?}");
        assert!(all[0].is_some() && all.last().unwrap().is_some() && all.contains(&None), "{all:?}");
    }

    /// `cargo test -p win -- --ignored --nocapture drawn_words`
    #[test]
    #[ignore = "needs the text recognition of Windows"]
    fn drawn_words_are_read() {
        const WANTED: u64 = 2_958_905_417;
        assert!(largest_side().is_some(), "this Windows cannot read");
        let fonts = ["Palatino Linotype", "Georgia", "Times New Roman", "Segoe UI", "Constantia", "Book Antiqua"];
        let read_with = |font: &str| {
            let mut results = Vec::new();
            for (separator, height) in [",", ".", "\u{a0}"].iter().flat_map(|sign| [1080, 1440, 2160].map(|height| (sign, height))) {
                let lines = ["Level 95 (35%)", "Current Exp: 2,958,905,417 / Next Level: 3,111,280,300", "Exp Per Hour: 73,120,400"];
                let picture = drawn(&lines.map(|line| line.replace(',', separator)), font, height);
                let start = std::time::Instant::now();
                let found = match read(&picture) {
                    Reading::Done(experience) => Some(experience.points()),
                    _ => None,
                };
                println!("{font} {height} {separator:?}: {found:?} in {:?}", start.elapsed());
                results.push((height, found));
            }
            results
        };
        let results: Vec<(usize, Option<u64>)> = std::thread::scope(|scope| {
            let threads = fonts.map(|font| scope.spawn(move || read_with(font)));
            threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
        });
        for height in [1080, 1440, 2160] {
            let all: Vec<_> = results.iter().filter(|(its, _)| *its == height).collect();
            println!("{height}: {} of {}", all.iter().filter(|(_, found)| found.is_some()).count(), all.len());
        }
        // It may fail to read, and the player presses again. But a part in a thousand of the level is the most it may be wrong.
        assert!(!results.iter().any(|(_, found)| found.is_some_and(|points| points.abs_diff(WANTED) > 235_000)), "{results:?}");
    }
}
