//! What was exchanged in the game, hour by hour: the price of everything the exchange knows.

use super::rates::ANCHORS;
use super::Rates;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// How much of one thing changed hands, and how much of each of the main currencies was given for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Traded {
    given: [f64; ANCHORS.len()],
    got: [f64; ANCHORS.len()],
}

impl Traded {
    /// For tests and examples: how many were exchanged for Exalted, Divine and Chaos Orbs, and how many orbs that brought.
    pub fn fixed(given: [f64; ANCHORS.len()], got: [f64; ANCHORS.len()]) -> Self {
        Self { given, got }
    }

    pub(super) fn add(&mut self, anchor: usize, given: f64, got: f64) {
        self.given[anchor] += given;
        self.got[anchor] += got;
    }

    fn merge(&mut self, other: &Self) {
        for anchor in 0..ANCHORS.len() {
            self.add(anchor, other.given[anchor], other.got[anchor]);
        }
    }

    /// How many have been exchanged.
    pub fn amount(&self) -> f64 {
        self.given.iter().sum()
    }

    /// Every currency it was exchanged for: its name on trade, how much of it one costs, and how many have been
    /// exchanged for it.
    pub fn pairs(&self) -> impl Iterator<Item = (&'static str, f64, f64)> + '_ {
        let pair = |anchor: usize| (ANCHORS[anchor], self.got[anchor] / self.given[anchor], self.given[anchor]);
        (0..ANCHORS.len()).filter(|anchor| self.given[*anchor] > 0.0 && self.got[*anchor] > 0.0).map(pair)
    }

    /// What one is worth in Exalted Orbs, in the pair where the most was paid: it is the most exact one.
    pub fn price(&self, rates: &Rates) -> Option<f64> {
        let known = self.pairs().filter_map(|(currency, price, amount)| Some((price * rates.get(currency)?, amount)));
        known.max_by(|a, b| (a.0 * a.1).total_cmp(&(b.0 * b.1))).map(|(price, _)| price)
    }
}

/// Everything that was exchanged in one league, by the places in the table of `item::good`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Goods(pub(super) HashMap<usize, Traded>);

impl Goods {
    /// For tests and examples: so many of it were exchanged for so many Exalted Orbs.
    pub fn fixed(values: &[(usize, f64, f64)]) -> Self {
        let traded = |given, got| {
            let mut traded = Traded::default();
            traded.add(0, given, got);
            traded
        };
        Self(values.iter().map(|(place, given, got)| (*place, traded(*given, *got))).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, place: usize) -> Option<&Traded> {
        self.0.get(&place)
    }

    /// Adds what was exchanged in another hour.
    pub fn merge(&mut self, other: &Self) {
        for (place, traded) in &other.0 {
            self.0.entry(*place).or_default().merge(traded);
        }
    }
}
