//! One item of the list and what is known about its price.

use super::worker::{valid_until, Waits};
use item::{Item, Limits, Measure};
use pricing::{Conditions, PriceResult, CACHE_TIME};
use settings::Settings;
use std::time::{Duration, Instant};
use trade::{unix_now, Rates};

/// Nobody sees an answer and presses a key sooner than this.
const REACTION_TIME: Duration = Duration::from_millis(350);
/// How many seconds the clock may be put back without anybody thinking of it: Windows does it by itself.
const CLOCK_ERROR: i64 = 60;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// The player has not told yet what a similar item must have, so there is nothing to search for.
    Choosing,
    Pending,
    Working,
    Done,
    Failed(String),
}

pub struct Entry {
    pub id: u64,
    pub item: Item,
    /// What the game has copied: the item is read from it again at the next start.
    pub(super) text: String,
    pub status: Status,
    /// Stays visible while the item is being priced again.
    pub result: Option<PriceResult>,
    /// In Unix time.
    pub priced_at: Option<i64>,
    /// When the player got the answer they had waited for.
    pub(super) answered_at: Option<Instant>,
    /// Search limits chosen by hand.
    pub custom: Option<Limits>,
    /// Those of them whose modifiers have been left out of every search since then.
    pub(super) left_out: Limits,
    /// What the result was found with.
    conditions: Option<Conditions>,
    /// Those are no longer the conditions that are set. The interface asks for it in every frame,
    /// so it is worked out only when something it depends on changes; see `check_conditions`.
    outdated: bool,
    pub(super) attempts: usize,
    pub(super) waits: Waits,
    /// The player has not asked for this one in particular, so it leaves a few searches for the next item they copy.
    pub(super) can_wait: bool,
    /// What is known while the rest of the answer is on its way, and what it was found with.
    pub(super) so_far: Option<Box<(PriceResult, Conditions)>>,
}

impl Entry {
    pub(super) fn new(id: u64, item: Item, text: &str) -> Self {
        Self {
            status: if item.gear().is_some() { Status::Choosing } else { Status::Pending },
            id,
            item,
            text: text.into(),
            result: None,
            priced_at: None,
            answered_at: None,
            custom: None,
            left_out: Limits::new(),
            conditions: None,
            outdated: false,
            attempts: 0,
            waits: Waits::Nothing,
            can_wait: false,
            so_far: None,
        }
    }

    /// Only the player knows what matters on it, and they have not told yet.
    pub fn needs_choice(&self) -> bool {
        self.item.gear().is_some() && self.custom.is_none()
    }

    pub fn is_queued(&self) -> bool {
        matches!(self.status, Status::Pending | Status::Working)
    }

    /// The suggested price in Exalted Orbs.
    pub fn price_ex(&self) -> Option<f64> {
        Some(self.result.as_ref()?.estimate.price.as_ref()?.ex)
    }

    /// The price is known, or that there is none, or why. An older price counts while a new one is looked for.
    pub fn has_answer(&self) -> bool {
        self.price_ex().is_some() || !self.is_queued()
    }

    /// The answer has been there for long enough to be seen. A press that comes sooner was meant for the sign
    /// of waiting.
    pub(super) fn is_answer_seen(&self) -> bool {
        self.has_answer() && self.answered_at.is_none_or(|at| at.elapsed() >= REACTION_TIME)
    }

    pub(super) fn queue(&mut self) {
        self.status = if self.needs_choice() { Status::Choosing } else { Status::Pending };
        self.attempts = 0;
        self.waits = Waits::Nothing;
        self.can_wait = false;
        self.so_far = None;
    }

    /// The same together with many others, which the player does not look at one by one.
    pub(super) fn queue_again(&mut self) {
        self.queue();
        self.can_wait = true;
    }

    /// Writes a price down, and what it was found with.
    pub fn set_result(&mut self, result: PriceResult, conditions: Conditions, settings: &Settings) {
        self.note_answer();
        self.priced_at = Some(result.found_at);
        self.result = Some(result);
        self.conditions = Some(conditions);
        self.check_conditions(settings);
    }

    pub(super) fn conditions_now(&self, settings: &Settings) -> Conditions {
        Conditions::new(&self.item, self.custom.as_deref(), settings)
    }

    pub(super) fn finish(&mut self, result: PriceResult, settings: &Settings) {
        self.set_result(result, self.conditions_now(settings), settings);
        self.so_far = None;
        self.set_status(Status::Done);
    }

    /// The rest of the answer will take a while or never come. Half of it is better than none, but not than
    /// the previous price. The settings and the rates may be newer than those it was worked out with.
    pub(super) fn stop(&mut self, status: Status, settings: &Settings, rates: &Rates) {
        if let Some(half) = self.so_far.take().filter(|half| self.result.is_none() && half.0.estimate.price.is_some()) {
            let (mut result, found_with) = *half;
            result.estimate_again(rates, settings);
            self.set_result(result, found_with, settings);
        }
        self.set_status(status);
    }

    pub(super) fn set_status(&mut self, status: Status) {
        self.note_answer();
        self.status = status;
    }

    /// Something may be about to answer the player.
    fn note_answer(&mut self) {
        if !self.has_answer() {
            self.answered_at = Some(Instant::now());
        }
    }

    pub(super) fn forget_result(&mut self) {
        self.result = None;
        self.conditions = None;
        self.outdated = false;
    }

    /// Has to be called after every change of the settings, of the item or of its own limits.
    pub(super) fn check_conditions(&mut self, settings: &Settings) {
        // What is exchanged has no conditions.
        self.outdated =
            self.item.good().is_none() && self.conditions.as_ref().is_some_and(|found_with| *found_with != self.conditions_now(settings));
    }

    /// A modifier that has just been left out is not needed by the limits chosen by hand either,
    /// until it is taken back. It can also be turned on again for one tablet only.
    pub(super) fn follow_settings(&mut self, old: &Settings, new: &Settings) {
        let (back, left_out): (Limits, Limits) =
            std::mem::take(&mut self.left_out).into_iter().partition(|(m, _)| new.compares(&self.item, *m));
        self.left_out = left_out;
        if !back.is_empty() {
            self.custom.get_or_insert_default().extend(back);
        }
        let Some(custom) = &mut self.custom else { return };
        let item = &self.item;
        let is_left_out = |m: Measure| m.stat().is_some() && old.compares(item, m) && !new.compares(item, m);
        let (out, mut kept): (Limits, Limits) = std::mem::take(custom).into_iter().partition(|(m, _)| is_left_out(*m));
        kept.sort_unstable();
        // With nothing left of them, the automatic limits are better than none at all.
        self.custom = (out.is_empty() || !kept.is_empty()).then_some(kept);
        self.left_out.extend(out);
    }

    fn is_old(&self) -> bool {
        let (now, is_good) = (unix_now(), self.item.good().is_some());
        let until = |at: i64| if is_good { valid_until(at) } else { at + CACHE_TIME.as_secs() as i64 };
        // A price from the future was found before the clock was put right, and nobody knows how old it is.
        self.priced_at.is_none_or(|at| now >= until(at) || at > now + CLOCK_ERROR)
    }

    /// The price was found with conditions that are no longer set.
    pub fn is_outdated(&self) -> bool {
        self.outdated
    }

    /// The price was found for what is chosen by hand now, though the settings may be others than then.
    pub fn has_same_choice(&self, settings: &Settings) -> bool {
        self.conditions.as_ref().is_some_and(|found_with| found_with.is_same_search(&self.conditions_now(settings)))
    }

    /// A new search can tell something new about this item.
    pub fn needs_search(&self) -> bool {
        !self.is_queued() && self.status != Status::Choosing && (matches!(self.status, Status::Failed(_)) || self.is_old() || self.outdated)
    }
}

/// `3 waystones`, `1 tablet`, or `5 items` when there are both.
pub fn count<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> String {
    let nouns: Vec<&str> = entries.into_iter().map(|e| e.item.noun()).collect();
    let noun = nouns.first().copied().unwrap_or("item");
    plural(nouns.len(), if nouns.iter().all(|n| *n == noun) { noun } else { "item" })
}

pub fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_from_the_future_is_old() {
        let stack = "Item Class: Omen\nRarity: Currency\nOmen of Chance\n--------\nStack Size: 1/10\n";
        for text in [item::testing::text("A"), stack.to_string()] {
            let mut entry = Entry::new(1, item::parse(&text).unwrap(), &text);
            entry.status = Status::Done;
            for (seconds, is_old) in [(-30_000, true), (-300, false), (0, false), (30, false), (90, true), (30_000, true)] {
                entry.priced_at = Some(unix_now() + seconds);
                assert_eq!(entry.needs_search(), is_old, "{} priced in {seconds} seconds", entry.item.name);
            }
        }
    }
}
