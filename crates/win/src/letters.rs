//! Makes a picture easier to read: finds the lines of text in it, and sets them again with more space in the numbers.
//!
//! The recognition of Windows is made for words. It often leaves out a number as long as `2,958,905,417`, and hardly ever
//! one whose groups of digits stand apart, or whose separators are gone.

use super::ocr::Gray;

/// What is darker than this is only the edge of a letter, and there two of them may touch.
const INK: u8 = 90;
/// Fewer signs than this are not the words that are looked for, but the key of a skill or the number of a flask.
const FEWEST: usize = 8;

/// How the separators of a number are set again.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Separators {
    Apart,
    Gone,
}

/// A place in a picture: from the first to the last, which does not belong to it any more.
#[derive(Clone, Copy)]
struct Place {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Place {
    fn height(&self) -> usize {
        self.bottom - self.top
    }

    fn with(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// The same lines of text below each other, and nothing else. `largest` is the height of the largest letters.
pub(super) fn set_again(picture: &Gray, largest: usize, separators: Separators) -> Gray {
    let rows: Vec<Gray> = lines(picture, largest).iter().map(|line| set_line(picture, line, separators)).collect();
    let width = rows.iter().map(|row| row.width).max().unwrap_or_default();
    let mut pixels = Vec::new();
    for line in rows.iter().flat_map(|row| row.pixels.chunks(row.width)) {
        pixels.extend_from_slice(line);
        pixels.resize(pixels.len() + width - line.len(), 0);
    }
    Gray { width, height: pixels.len() / width.max(1), pixels }
}

/// Signs that stand beside each other, from the left to the right.
fn lines(picture: &Gray, largest: usize) -> Vec<Vec<Place>> {
    let mut signs = signs(picture, largest);
    signs.sort_by_key(|sign| (sign.left, sign.top));
    let mut lines: Vec<(Place, Vec<Place>)> = Vec::new();
    for sign in signs {
        let middle = (sign.top + sign.bottom) / 2;
        let fits = |line: &Place| {
            let slack = largest / 4;
            (line.top..line.bottom + slack).contains(&middle) && sign.left <= line.right + largest * 3 / 2
        };
        match lines.iter_mut().find(|(whole, _)| fits(whole)) {
            Some((whole, line)) => {
                *whole = whole.with(sign);
                line.push(sign);
            }
            None => lines.push((sign, vec![sign])),
        }
    }
    lines.retain(|(_, line)| line.len() >= FEWEST);
    lines.sort_by_key(|(whole, _)| whole.top);
    lines.into_iter().map(|(_, line)| line).collect()
}

/// Everything bright that hangs together and is not too large for a letter.
fn signs(picture: &Gray, largest: usize) -> Vec<Place> {
    let Gray { width, height, pixels } = picture;
    let mut is_seen: Vec<bool> = pixels.iter().map(|pixel| *pixel <= INK).collect();
    let (mut signs, mut open) = (Vec::new(), Vec::new());
    for start in 0..pixels.len() {
        if std::mem::replace(&mut is_seen[start], true) {
            continue;
        }
        open.push(start);
        let mut sign = Place { left: *width, top: *height, right: 0, bottom: 0 };
        while let Some(at) = open.pop() {
            let (x, y) = (at % width, at / width);
            sign = sign.with(Place { left: x, top: y, right: x + 1, bottom: y + 1 });
            for y in y.saturating_sub(1)..(y + 2).min(*height) {
                for x in x.saturating_sub(1)..(x + 2).min(*width) {
                    if !std::mem::replace(&mut is_seen[y * width + x], true) {
                        open.push(y * width + x);
                    }
                }
            }
        }
        if sign.height() <= largest * 3 / 2 && sign.right - sign.left <= largest * 4 {
            signs.push(sign);
        }
    }
    signs
}

fn set_line(picture: &Gray, signs: &[Place], separators: Separators) -> Gray {
    let whole = signs.iter().copied().reduce(Place::with).unwrap_or(signs[0]);
    let mut heights: Vec<usize> = signs.iter().map(Place::height).collect();
    heights.sort_unstable();
    let letter = heights[heights.len() * 3 / 4];
    // Which columns of the picture come after each other. `None` is empty.
    let mut columns: Vec<Option<usize>> = vec![None; letter];
    let mut end = whole.left;
    for (at, sign) in signs.iter().enumerate() {
        let is_low = sign.height() * 2 < letter && sign.top + sign.height() / 2 > whole.top + whole.height() / 2;
        let after = signs.get(at + 1).map_or(usize::MAX, |next| next.left.saturating_sub(sign.right));
        let is_within = at > 0 && sign.left < end + letter / 2 && after < letter / 2;
        let is_separator = is_low && is_within && sign.left >= end;
        let is_gone = is_separator && separators == Separators::Gone;
        columns.extend((end..sign.left).map(Some));
        if !is_gone {
            columns.extend((sign.left.max(end)..sign.right.max(end)).map(Some));
        }
        if is_separator && separators == Separators::Apart {
            columns.extend((0..letter / 2).map(|_| None));
        }
        end = end.max(sign.right);
    }
    columns.extend((0..letter).map(|_| None));

    let mut pixels = vec![0; letter / 2 * columns.len()];
    for y in whole.top..whole.bottom {
        pixels.extend(columns.iter().map(|x| x.map_or(0, |x| picture.pixels[y * picture.width + x])));
    }
    pixels.resize(pixels.len() + letter / 2 * columns.len(), 0);
    Gray { width: columns.len(), height: pixels.len() / columns.len(), pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter stands for a sign: `#` is a tall one, `,` a low one. A digit of the picture is 6 wide and 10 high.
    fn picture(rows: &[&str]) -> Gray {
        let width = 8 * rows.iter().map(|row| row.len()).max().unwrap() + 4;
        let height = 16 * rows.len() + 4;
        let mut pixels = vec![0; width * height];
        for (row, text) in rows.iter().enumerate() {
            for (column, sign) in text.chars().enumerate() {
                let (wide, from, to) = match sign {
                    '#' => (6, 2, 12),
                    ',' => (2, 10, 14), // in the middle of its place

                    'M' => (6, 0, 16),
                    _ => continue,
                };
                for y in from..to {
                    let start = (16 * row + y) * width + 8 * column + 5 - wide / 2;
                    pixels[start..start + wide].fill(255);
                }
            }
        }
        Gray { width, height, pixels }
    }

    /// How wide every sign and every gap of the first line is, without those at its ends.
    fn widths(picture: &Gray) -> Vec<usize> {
        let line = picture.height / 2;
        let is_ink = |x: usize| (0..picture.height).any(|y| picture.pixels[y * picture.width + x] > INK);
        let columns: Vec<bool> = (0..picture.width).map(is_ink).collect();
        assert!(line > 0);
        let runs: Vec<usize> = columns.chunk_by(|a, b| a == b).map(<[bool]>::len).collect();
        runs[1..runs.len() - 1].to_vec()
    }

    #[test]
    fn a_number_is_set_again_without_its_separators_or_with_more_space_after_them() {
        let number = picture(&["#,###,###"]);
        assert_eq!(widths(&number), [6, 4, 2, 4, 6, 2, 6, 2, 6, 4, 2, 4, 6, 2, 6, 2, 6]);
        let apart = set_again(&number, 10, Separators::Apart);
        assert_eq!(widths(&apart), [6, 4, 2, 9, 6, 2, 6, 2, 6, 4, 2, 9, 6, 2, 6, 2, 6]);
        let gone = set_again(&number, 10, Separators::Gone);
        assert_eq!(widths(&gone), [6, 8, 6, 2, 6, 2, 6, 8, 6, 2, 6, 2, 6]);
    }

    #[test]
    fn only_the_lines_of_text_are_left() {
        // A key of a skill, something tall and bright beside the text, and two lines.
        let mut words = picture(&["########    ##", "", "#########  ##"]);
        for y in 0..words.height {
            let end = (y + 1) * words.width;
            words.pixels[end - 1] = 255;
        }
        let set = set_again(&words, 10, Separators::Apart);
        let is_ink = |y: usize| set.pixels[y * set.width..][..set.width].iter().any(|pixel| *pixel > INK);
        let rows: Vec<bool> = (0..set.height).map(is_ink).collect();
        assert_eq!(rows.chunk_by(|a, b| a == b).filter(|run| run[0]).count(), 2);
        // Twelve signs with two letters of space around them, and nothing of the edge.
        assert!(set.width < 8 * 13 + 2 * 10, "{}", set.width);
        let nothing = set_again(&picture(&["##  "]), 10, Separators::Gone);
        assert_eq!((nothing.width, nothing.height, nothing.pixels.len()), (0, 0, 0));
    }
}
