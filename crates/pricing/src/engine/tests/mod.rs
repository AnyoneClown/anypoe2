//! A market with known listings answers the engine.

mod chosen;
mod closest;
mod pieces;
mod questions;
mod reuse;
mod too_many;

use super::*;
use crate::testing::{listing, mins, properties, rates, stone, tablet, World, IDLE_MODS, MODS};
use crate::{price_now, Confidence, Plan};
use item::{Values, PROPS};
use settings::PriceTarget;

fn sellers(name: &str, count: usize, ex: f64, values: Values) -> Vec<Listing> {
    (0..count).map(|i| Listing { values: properties(values), ..listing(&format!("{name}{i}"), ex, "exalted") }).collect()
}

/// The engine and the market it asks.
struct Trader {
    engine: Engine,
    market: World,
}

impl Trader {
    fn price(&mut self, item: &Item, custom: Option<&[(Measure, i32)]>, settings: &Settings) -> Result<PriceResult, TradeError> {
        price_now(&mut self.engine, &mut self.market, item, custom, settings, &rates())
    }
}

fn engine(listings: Vec<Listing>) -> Trader {
    Trader { engine: Engine::default(), market: World { listings, ..Default::default() } }
}

fn price(engine: &mut Trader, values: Values) -> PriceResult {
    engine.price(&stone(values), None, &Settings::default()).unwrap()
}
