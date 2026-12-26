//! Finds out which item lay under the cursor at which press.

use app::Entry;
use item::{Class, Rarity};
use std::time::{Duration, Instant};

/// The game answers within a frame or two, so presses this far apart are certainly answered separately.
pub(crate) const APART: Duration = Duration::from_millis(250);

/// An item from the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known {
    /// The number of its entry.
    pub id: u64,
    /// It tells in which tab of the stash the item is kept.
    pub class: Class,
    /// Hardly any other item reads the same, so it tells which tab of the stash is open.
    pub is_distinct: bool,
    /// It has a price already, so it is for sale.
    pub is_listed: bool,
    /// What it is, if it is exchanged: the place in the table of all that.
    pub good: Option<usize>,
}

impl Known {
    pub fn of(entry: &Entry) -> Self {
        let item = &entry.item;
        let is_distinct = matches!(item.rarity, Rarity::Magic | Rarity::Rare) && !item.unidentified;
        let good = item.good().map(|good| good.place);
        Self { id: entry.id, class: item.class(), is_distinct, is_listed: item.note.is_some(), good }
    }
}

/// What a copied item turned out to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Known(Known),
    Other,
    /// The clipboard could not be read.
    Unread,
}

/// A change of the clipboard after a press.
#[derive(Clone, Copy, Debug)]
pub struct Answer {
    /// The number Windows gives to every change.
    pub number: u32,
    pub item: Item,
    pub at: Instant,
}

/// Finds out what was copied at which place.
///
/// The game may skip a press, and two quick answers may be read as one. Then it is not known which
/// press got which answer, and a price in a wrong cell would be worse than none. This concerns only
/// the presses that followed each other quickly.
pub(crate) fn matched<P: Copy>(presses: &[(P, Instant)], answers: &[Answer]) -> Vec<(P, Item)> {
    let mut found = Vec::new();
    let mut left = answers;
    let mut series = presses.chunk_by(|a, b| b.1.duration_since(a.1) < APART).peekable();
    while let Some(presses) = series.next() {
        let end = series.peek().map(|next| next[0].1);
        let count = left.iter().take_while(|a| end.is_none_or(|end| a.at < end)).count();
        let (answers, later) = left.split_at(count);
        left = later;
        let repeated = answers.windows(2).any(|pair| pair[0].number == pair[1].number);
        if !repeated && presses.len() == answers.len() {
            found.extend(presses.iter().zip(answers).map(|((place, _), answer)| (*place, answer.item)));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::waystone;

    #[test]
    fn answers_find_their_presses() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let answer = |number, item, ms| Answer { number, item, at: at(ms) };
        let (seven, eight) = (Item::Known(waystone(7)), Item::Known(waystone(8)));
        let quick = [("a", at(0)), ("b", at(100)), ("c", at(200))];
        let answers = [answer(1, seven, 20), answer(2, Item::Other, 120), answer(3, eight, 220)];
        assert_eq!(matched(&quick, &answers), [("a", seven), ("b", Item::Other), ("c", eight)]);
        // One press was skipped, or two answers were read as one.
        assert_eq!(matched(&quick, &[answers[0], answers[2]]), []);
        assert_eq!(matched(&quick[..2], &[answer(5, seven, 120), answer(5, seven, 121)]), []);
        assert_eq!(matched::<&str>(&[], &[]), []);

        // A skipped press spoils only its own series.
        let slow = [("a", at(0)), ("b", at(300)), ("c", at(700)), ("d", at(750))];
        assert_eq!(matched(&slow, &[answer(1, seven, 320), answer(2, eight, 720)]), [("b", seven)]);
        // Late answers do not go to the wrong press.
        assert_eq!(matched(&slow[..2], &[answer(1, seven, 310), answer(2, eight, 320)]), []);
    }
}
