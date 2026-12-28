//! Looks at what the player has for sale, when they ask for it: a search for each kind, and then page after page of
//! what it has found. One request at a time is enough: nobody waits for it with a key pressed.

use crate::shop::{Check, Found};
use crate::{LockedState, State};
use net::retry::pause;
use net::Kind;
use settings::Settings;
use std::time::Instant;
use trade::{Call, Market, Offer, SearchResult, TradeError};

/// Everything that can be for sale and priced. Trade shows only the first listings of each search.
const KINDS: [&str; 2] = ["map.waystone", "map.tablet"];
/// Trade gives no more of them at once.
const PAGE: usize = 10;
/// Pauses after failed requests, in seconds. After the last one the check fails.
const PAUSES: [u64; 2] = [5, 30];

#[derive(Default)]
pub(super) struct ShopCheck {
    steps: Option<Steps>,
    /// The number of the last request. An answer to another one belongs to a check that is over.
    number: u64,
    pub(super) retry_at: Option<Instant>,
}

/// A check that has begun.
struct Steps {
    account: String,
    league: String,
    /// How many of the kinds have been searched for.
    searched: usize,
    /// The last search, and which listings have not been read yet.
    search: String,
    left: Vec<String>,
    offers: Vec<Offer>,
    more: u64,
    /// The wares that no search has found, and whether trade has been asked about each of them.
    missing: Vec<String>,
    asked_for_missing: bool,
    is_waiting: bool,
    failures: usize,
}

pub(crate) enum Page {
    Found(SearchResult),
    Offers(Vec<Offer>),
}

/// A question about the shop.
pub(super) enum Request {
    Search { league: String, account: String, kind: &'static str },
    Page { search: String, ids: Vec<String> },
}

impl Request {
    /// `Err`: until when no address may send it.
    pub(super) fn ask(self, market: &mut impl Market) -> Result<Call<Page>, Instant> {
        match self {
            Self::Search { league, account, kind } => {
                let call = market.search(&league, &trade::offers_of(&account, kind))?;
                Ok(Box::new(|| call().map(Page::Found)))
            }
            Self::Page { search, ids } => {
                let call = market.offers(&search, &ids)?;
                Ok(Box::new(|| call().map(Page::Offers)))
            }
        }
    }

    fn kind(&self) -> Kind {
        if matches!(self, Self::Search { .. }) {
            Kind::Search
        } else {
            Kind::Fetch
        }
    }
}

impl ShopCheck {
    /// What has to be asked next, and the number of the question. `spare`: whether a search may be spent on it.
    pub(super) fn next(&mut self, state: &mut LockedState, now: Instant, spare: bool) -> Option<(u64, Request)> {
        self.forget_another(&state.settings);
        if state.shop.check == Check::Wanted {
            let (account, league) = (state.settings.account.trim().to_string(), state.settings.league.clone());
            if !state.shop.is_of(&account, &league) {
                state.shop.close();
                (state.shop.account, state.shop.league) = (account.clone(), league.clone());
            }
            state.shop.check = Check::Running;
            self.number += 1; // whatever is still on its way was meant for an earlier check
            self.retry_at = None;
            self.steps = Some(Steps {
                account,
                league,
                searched: 0,
                search: String::new(),
                left: Vec::new(),
                offers: Vec::new(),
                more: 0,
                missing: Vec::new(),
                asked_for_missing: false,
                is_waiting: false,
                failures: 0,
            });
        }
        let steps = self.steps.as_mut().filter(|steps| !steps.is_waiting)?;
        if self.retry_at.is_some_and(|at| at > now) {
            return None;
        }
        let request = steps.next()?;
        if request.kind() == Kind::Search && !spare {
            return None;
        }
        steps.is_waiting = true;
        self.retry_at = None;
        self.number += 1;
        Some((self.number, request))
    }

    /// The player has chosen another account or league, and nobody wants to know the rest of the check any more.
    fn forget_another(&mut self, settings: &Settings) {
        let is_of = |steps: &Steps| (steps.account.as_str(), &steps.league) == (settings.account.trim(), &settings.league);
        if self.steps.as_ref().is_some_and(|steps| !is_of(steps)) {
            *self = Self { number: self.number, ..Self::default() };
        }
    }

    /// No address may send the last request now.
    pub(super) fn put_off(&mut self, until: Instant) {
        self.retry_at = Some(until);
        self.steps.iter_mut().for_each(|steps| steps.is_waiting = false);
    }

    /// Whether there is a search to send as soon as one is free.
    pub(super) fn wants_search(&self) -> bool {
        self.steps.as_ref().is_some_and(|steps| !steps.is_waiting && steps.left.is_empty() && steps.searched < KINDS.len())
    }

    /// Returns the finished check.
    pub(super) fn hear(
        &mut self,
        state: &mut State,
        number: u64,
        answer: Result<Page, TradeError>,
        now: Instant,
        time: i64,
    ) -> Option<Found> {
        self.forget_another(&state.settings);
        let steps = self.steps.as_mut().filter(|_| self.number == number)?;
        steps.is_waiting = false;
        let failed = match answer {
            Ok(Page::Found(found)) => {
                (steps.failures, steps.searched) = (0, steps.searched + 1);
                steps.more += found.total.saturating_sub(found.ids.len() as u64);
                (steps.search, steps.left) = (found.id, found.ids);
                None
            }
            Ok(Page::Offers(offers)) => {
                steps.failures = 0;
                steps.left.drain(..steps.left.len().min(PAGE));
                steps.offers.extend(offers);
                None
            }
            Err(TradeError::Limited(until)) => {
                self.retry_at = Some(until);
                None
            }
            Err(TradeError::Temporary(why)) => match PAUSES.get(steps.failures) {
                Some(_) => {
                    self.retry_at = Some(now + pause(&PAUSES, steps.failures));
                    steps.failures += 1;
                    None
                }
                None => Some(why),
            },
            // Then nobody knows whether these are gone. They stay as they were, and so does everything that was found.
            Err(TradeError::Rejected(_)) if steps.asked_for_missing => {
                let unknown: Vec<String> = steps.left.drain(..steps.left.len().min(PAGE)).collect();
                steps.missing.retain(|id| !unknown.contains(id));
                None
            }
            // Sending it again would only make it worse.
            Err(TradeError::Rejected(why) | TradeError::Refused(why)) => Some(why),
        };
        if let Some(why) = failed {
            state.shop.check = Check::Failed(why);
            self.steps = None;
            return None;
        }
        if !steps.is_over(state) {
            return None;
        }
        let steps = self.steps.take()?;
        let is_there = |id: &String| steps.offers.iter().any(|offer| offer.id == *id);
        let gone = steps.missing.iter().filter(|id| !is_there(id)).cloned().collect();
        Some(Found { offers: steps.offers, more: steps.more, gone, at: time })
    }
}

impl Steps {
    fn next(&self) -> Option<Request> {
        if !self.left.is_empty() {
            let ids = self.left.iter().take(PAGE).cloned().collect();
            return Some(Request::Page { search: self.search.clone(), ids });
        }
        let kind = KINDS.get(self.searched)?;
        Some(Request::Search { league: self.league.clone(), account: self.account.clone(), kind })
    }

    /// Whether everything is known. A ware that is missing may be one of the listings a search has not shown, and
    /// sometimes a search shows less than there is without telling. So trade is asked about it by its id.
    fn is_over(&mut self, state: &State) -> bool {
        if !self.left.is_empty() || self.searched < KINDS.len() {
            return false;
        }
        if !self.asked_for_missing {
            self.asked_for_missing = true;
            let is_there = |id: &String| self.offers.iter().any(|offer| offer.id == *id);
            self.missing = state.shop.wares.iter().map(|ware| ware.offer.id.clone()).filter(|id| !is_there(id)).collect();
            self.left = self.missing.clone();
        }
        self.left.is_empty()
    }
}
