//! What was asked for with the hotkey, and what the game has answered. This is only bookkeeping: nothing
//! here presses a key, reads the clipboard or looks at a window, so every order of events can be tested.

use crate::answers::{matched, Answer, Item, APART};
use std::time::{Duration, Instant};

/// The game answers Ctrl+C within a frame or two. After this long it is not going to.
const NO_ANSWER: Duration = Duration::from_millis(500);
/// The last press is answered and an earlier one is not. That may be a late answer to the earlier press, and the
/// one to the last press is on its way then. If it does not come, the earlier press was on an empty cell.
const SETTLED: Duration = APART;

pub type Point = (i32, i32);

/// The presses that have not been told apart yet, and the changes of the clipboard since the first one.
#[derive(Default)]
pub struct Copying {
    presses: Vec<(Point, Instant)>,
    answers: Vec<Answer>,
}

/// What has come of the last press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Item(Item),
    /// The game has answered, but nobody knows which press.
    Unclear,
    Nothing,
}

#[derive(Debug, PartialEq)]
pub struct Copied {
    /// What lay under the cursor at the earlier presses, as far as this is certain.
    pub earlier: Vec<(Point, Item)>,
    pub last: (Point, Outcome),
}

impl Copying {
    pub fn press(&mut self, point: Point, now: Instant) {
        self.presses.push((point, now));
    }

    /// Changes of the clipboard are of interest only while this is so.
    pub fn is_waiting(&self) -> bool {
        self.answers.len() < self.presses.len()
    }

    pub fn answer(&mut self, answer: Answer) {
        self.answers.push(answer);
    }

    /// How long another answer may take. After that, or at once if this is zero, call [`Self::finish`].
    pub fn patience(&self) -> Duration {
        if !self.is_waiting() {
            return Duration::ZERO;
        }
        // Only the presses that followed each other quickly have to be told apart.
        let quick = self.presses.chunk_by(|a, b| b.1.duration_since(a.1) < APART).last().unwrap_or_default();
        let since = quick.first().map(|(_, at)| *at);
        let answered = self.answers.iter().filter(|a| Some(a.at) >= since).count();
        if answered == quick.len() {
            SETTLED
        } else {
            NO_ANSWER
        }
    }

    /// `None` if nothing was pressed.
    pub fn finish(&mut self) -> Option<Copied> {
        let (presses, answers) = (std::mem::take(&mut self.presses), std::mem::take(&mut self.answers));
        let (place, at) = *presses.last()?;
        let numbered: Vec<_> = presses.iter().enumerate().map(|(number, (_, at))| (number, *at)).collect();
        let mut earlier = matched(&numbered, &answers);
        let last = earlier.pop_if(|(number, _)| *number + 1 == presses.len()).map(|(_, item)| Outcome::Item(item));
        let is_answered = answers.iter().any(|a| a.at >= at);
        let outcome = last.unwrap_or(if is_answered { Outcome::Unclear } else { Outcome::Nothing });
        Some(Copied { earlier: earlier.into_iter().map(|(number, item)| (presses[number].0, item)).collect(), last: (place, outcome) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays presses and answers in the order of their time, in milliseconds, and tells at what time what
    /// was finished. This is what the timer and the messages of the input thread do.
    fn play(presses: &[u64], answers: &[u64]) -> Vec<(u64, Copied)> {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut events: Vec<(u64, bool)> = presses.iter().map(|ms| (*ms, true)).chain(answers.iter().map(|ms| (*ms, false))).collect();
        events.sort();
        let (mut copying, mut timer, mut done, mut number) = (Copying::default(), None, Vec::new(), 0);
        for (ms, is_press) in events.into_iter().chain([(u64::MAX, false)]) {
            if let Some(end) = timer.filter(|end| *end <= ms) {
                done.extend(copying.finish().map(|copied| (end, copied)));
                timer = None;
            }
            if ms == u64::MAX {
                break;
            }
            if is_press {
                copying.press((ms as i32, 0), at(ms));
            } else if copying.is_waiting() {
                number += 1;
                copying.answer(Answer { number, item: Item::Other, at: at(ms) });
            } else {
                continue;
            }
            match copying.patience() {
                Duration::ZERO => {
                    done.extend(copying.finish().map(|copied| (ms, copied)));
                    timer = None;
                }
                more => timer = Some(ms + more.as_millis() as u64),
            }
        }
        done
    }

    fn copied(earlier: &[i32], last: i32, outcome: Outcome) -> Copied {
        Copied { earlier: earlier.iter().map(|x| ((*x, 0), Item::Other)).collect(), last: ((last, 0), outcome) }
    }

    const ITEM: Outcome = Outcome::Item(Item::Other);

    #[test]
    fn an_answer_is_taken_at_once() {
        assert_eq!(play(&[0], &[20]), [(20, copied(&[], 0, ITEM))]);
        assert_eq!(play(&[0, 100], &[20, 120]), [(20, copied(&[], 0, ITEM)), (120, copied(&[], 100, ITEM))]);
        // The second press came before the first answer.
        assert_eq!(play(&[0, 100], &[110, 130]), [(130, copied(&[0], 100, ITEM))]);
    }

    #[test]
    fn a_press_on_nothing_is_told_after_a_while() {
        assert_eq!(play(&[0], &[]), [(500, copied(&[], 0, Outcome::Nothing))]);
        // Too late: nobody knows what this is.
        assert_eq!(play(&[0], &[600]), [(500, copied(&[], 0, Outcome::Nothing))]);
    }

    #[test]
    fn a_press_on_nothing_does_not_hold_up_the_next_ones() {
        let done = play(&[0, 300, 600, 900], &[320, 620, 920]);
        assert_eq!(done, [(570, copied(&[], 300, ITEM)), (620, copied(&[], 600, ITEM)), (920, copied(&[], 900, ITEM))]);
    }

    #[test]
    fn a_late_answer_does_not_go_to_the_next_item() {
        // The game was busy when the first one was asked for.
        assert_eq!(play(&[0, 300], &[320, 450]), [(450, copied(&[], 300, Outcome::Unclear))]);
    }

    #[test]
    fn quick_presses_are_not_mixed_up() {
        // One of three was skipped, and nobody knows which one.
        let done = play(&[0, 100, 200], &[120, 220]);
        assert_eq!(done, [(720, copied(&[], 200, Outcome::Unclear))]);
        // The answers to both came late.
        assert_eq!(play(&[0, 300], &[310, 320]), [(320, copied(&[], 300, Outcome::Unclear))]);
    }
}
