//! What the market has to be asked before an item can be priced.

use super::engine::{Context, Engine, PriceResult};
use super::query::{steps, QuerySpec};
use item::{Item, Measure};
use net::Kind;
use serde_json::Value;
use settings::Settings;
use std::time::Instant;
use trade::{Call, Listing, Market, Rates, SearchResult, TradeError};

#[derive(Clone, Debug)]
pub enum Question {
    Search {
        query: Value,
        spec: Box<QuerySpec>,
        one_per_seller: bool,
        context: Context,
    },
    /// The next listings a search has found.
    Page {
        search_id: String,
        ids: Vec<String>,
        /// The number of this search in the engine.
        number: u64,
    },
}

/// What the market says to a [`Question`].
pub enum Answer {
    Search(SearchResult),
    Page(Vec<Listing>),
}

impl Question {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Search { .. } => Kind::Search,
            Self::Page { .. } => Kind::Fetch,
        }
    }

    /// The request that answers it. `Err`: no address may send it now, and when to try again.
    pub fn ask(&self, market: &mut impl Market) -> Result<Call<Answer>, Instant> {
        match self {
            Self::Search { query, context, .. } => {
                let call = market.search(&context.league, query)?;
                Ok(Box::new(move || call().map(Answer::Search)))
            }
            Self::Page { search_id, ids, .. } => {
                let call = market.fetch(search_id, ids)?;
                Ok(Box::new(move || call().map(Answer::Page)))
            }
        }
    }
}

/// All searches an item may need, one after another.
pub struct Plan(Vec<QuerySpec>);

impl Plan {
    pub fn new(item: &Item, custom: Option<&[(Measure, i32)]>, settings: &Settings) -> Self {
        Self(steps(item, custom, settings))
    }

    /// Whether one of these searches may answer the question of another item too.
    pub fn may_answer(&self, question: &Question) -> bool {
        matches!(question, Question::Search { spec, .. } if self.0.iter().any(|step| step.covers(spec)))
    }
}

/// Asks one question after another until the price is known: for those who have nothing else to do in the
/// meantime. After an error the same call continues from there.
pub fn price_now(
    engine: &mut Engine,
    market: &mut impl Market,
    item: &Item,
    custom: Option<&[(Measure, i32)]>,
    settings: &Settings,
    rates: &Rates,
) -> Result<PriceResult, TradeError> {
    loop {
        let question = match engine.price(item, custom, settings, Some(rates)) {
            Ok(result) => return Ok(result),
            Err(unfinished) => unfinished.question.expect("the rates are known"),
        };
        match question.ask(market).map_err(TradeError::Limited)?() {
            Ok(answer) => engine.learn(question, answer),
            Err(error) if engine.is_harmless(&question, &error) => {}
            Err(error) => return Err(error),
        }
    }
}
