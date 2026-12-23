//! Requests to the trade site and to the public currency exchange history.

use super::icons::load_icons;
use super::{items, parse_listings, unix_now, Listing, LoadIcons, Market, Rates, SearchResult, TradeError};
use crate::net::{encode, judge, reason, receive, Check, Connection, Kind, Network, Response, Routes, Server};
use serde_json::Value;
use std::time::Instant;

const SITE: &str = "https://www.pathofexile.com";
const LEAGUES: &str = "https://www.pathofexile.com/api/trade2/data/leagues";
const CURRENCY_EXCHANGE: &str = "https://web.poecdn.com/api/currency-exchange/poe2";
/// How many past hours of the currency exchange to look through for a missing rate.
const RATE_HOURS: i64 = 6;

#[derive(Default)]
pub struct TradeClient {
    routes: Routes,
}

impl Market for TradeClient {
    fn leagues(&mut self) -> Result<Vec<String>, TradeError> {
        let body = self.routes.read(Server::Trade, &|route| route.agent.get(LEAGUES).call())?;
        Ok(items(&parse_json(&body)?["result"])
            .filter(|l| l["realm"] == "poe2")
            .filter_map(|l| l["id"].as_str().map(str::to_string))
            .collect())
    }

    fn connect(&mut self, connection: &Connection) {
        self.routes.connect(connection);
    }

    fn check_all(&mut self) {
        self.routes.check_all();
    }

    fn next_check(&self) -> Option<Instant> {
        self.routes.next_check()
    }

    fn checks(&mut self) -> Vec<Check> {
        // The list of leagues is small, comes from trade itself and has no limit.
        self.routes.checks(|agent| passes_check(agent.get(LEAGUES).call().map_err(|e| TradeError::Temporary(reason(&e)))?))
    }

    fn icons(&self) -> Option<LoadIcons> {
        let agent = self.routes.any_agent()?;
        Some(Box::new(move |is_known| load_icons(&agent, is_known)))
    }

    fn network(&mut self) -> Network {
        self.routes.network()
    }

    fn search(&mut self, league: &str, query: &Value) -> Result<SearchResult, TradeError> {
        let url = format!("{SITE}/api/trade2/search/poe2/{}", encode(league));
        let body = query.to_string();
        let answer = self.routes.send(Kind::Search, &|route| {
            route.agent.post(&url).header("Content-Type", "application/json").header("Accept", "application/json").send(&body)
        })?;
        let json = parse_json(&answer)?;
        Ok(SearchResult {
            id: json["id"].as_str().unwrap_or_default().to_string(),
            ids: items(&json["result"]).filter_map(|v| v.as_str().map(str::to_string)).collect(),
            total: json["total"].as_u64().unwrap_or(0),
        })
    }

    fn fetch(&mut self, search_id: &str, ids: &[String]) -> Result<Vec<Listing>, TradeError> {
        let url = format!("{SITE}/api/trade2/fetch/{}?query={}", ids.join(","), encode(search_id));
        let answer = self.routes.send(Kind::Fetch, &|route| route.agent.get(&url).header("Accept", "application/json").call())?;
        Ok(parse_listings(&parse_json(&answer)?))
    }

    fn rates(&mut self, league: &str) -> Result<Rates, TradeError> {
        let hour = unix_now() / 3600 * 3600;
        let mut found: Option<Rates> = None;
        let mut error = TradeError::Temporary("no currency rates".into());
        for back in 1..=RATE_HOURS {
            let url = format!("{CURRENCY_EXCHANGE}/{}", hour - back * 3600);
            let body = self.routes.read(Server::Other, &|route| route.agent.get(&url).call());
            // Without a working connection the older hours will not load either.
            let offline = matches!(body, Err(TradeError::Temporary(_) | TradeError::Limited(_)));
            let parsed = body.and_then(|body| Rates::parse(&body, league).map_err(|_| unreadable()));
            match (parsed, &mut found) {
                (Ok(rates), None) => found = Some(rates),
                (Ok(older), Some(rates)) => rates.fill_from(&older),
                (Err(e), _) => error = e,
            }
            if offline || found.as_ref().is_some_and(Rates::is_complete) {
                break;
            }
        }
        found.ok_or(error)
    }
}

/// The page with exactly this search. It costs no request, because the site runs the query itself.
pub fn search_page_url(league: &str, query: &Value) -> String {
    format!("{SITE}/trade2/search/poe2/{}?q={}", encode(league), encode(&query.to_string()))
}

fn unreadable() -> TradeError {
    TradeError::Temporary("the server sent an unreadable response".into())
}

/// Whether the answer to a check means that the address can be used.
fn passes_check(response: Response) -> Result<(), TradeError> {
    let status = response.status().as_u16();
    if matches!(status, 429 | 500..) {
        return Ok(()); // the trouble is on the side of trade, and the address has reached it
    }
    let body = receive(response).map_err(|e| TradeError::Temporary(reason(&e)))?;
    parse_json(&judge(status, body)?).map(drop)
}

fn parse_json(text: &str) -> Result<Value, TradeError> {
    serde_json::from_str(text).map_err(|_| unreadable())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_about_the_address_and_not_about_trade() {
        let answer = |status: u16, body: &'static str| {
            let response = ureq::http::Response::builder().status(status).body(ureq::Body::builder().data(body));
            passes_check(response.unwrap())
        };
        assert_eq!((answer(200, "{}"), answer(503, "Down for maintenance"), answer(429, "")), (Ok(()), Ok(()), Ok(())));
        assert!(matches!(answer(403, "Just a moment..."), Err(TradeError::Refused(_))));
        assert!(matches!(answer(200, "<html>Sign in to the hotel network"), Err(TradeError::Temporary(_))));
    }
}
