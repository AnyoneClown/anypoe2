//! Requests to the trade site and to the public currency exchange history.

use super::icons::{load_icons, Paths};
use super::offers::{parse_offers, Offer};
use super::{items, parse_listings, unix_now, Call, Goods, Listing, LoadIcons, Market, Rates, SearchResult, TradeError};
use net::{encode, judge, reason, receive, Check, Connection, Kind, Network, Response, Routes, Server};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SITE: &str = "https://www.pathofexile.com";
const LEAGUES: &str = "https://www.pathofexile.com/api/trade2/data/leagues";
const CURRENCY_EXCHANGE: &str = "https://web.poecdn.com/api/currency-exchange/poe2";
/// How many past hours of the currency exchange to look through for a missing rate.
const RATE_HOURS: i64 = 6;

/// While a search or a page of listings hangs, nothing else may be sent from its address. So nobody waits for them as
/// long as for something large, but long enough for the first days of a league, when trade is slow.
const LONGEST_ANSWER: Duration = Duration::from_secs(15);

/// An hour of the exchange is several megabytes, and it does not change any more, so none is loaded twice: the rates
/// and the goods come from the same ones. A day of them is kept.
const HOURS_KEPT: usize = 24;
/// An hour that began longer ago than this, in seconds, has been published, even if nothing was exchanged in it.
const PUBLISHED: i64 = 2 * 3600;

/// What was exchanged in a league during the hour that began at this time.
type Hour = (String, i64, Rates, Arc<Goods>);

#[derive(Default)]
pub struct TradeClient {
    routes: Routes,
    hours: Arc<Mutex<Vec<Hour>>>,
    pictures: Arc<Paths>,
}

impl Market for TradeClient {
    fn leagues(&mut self) -> Call<Vec<String>> {
        let routes = self.routes.clone();
        Box::new(move || {
            let body = routes.read(Server::Trade, &|address| address.agent.get(LEAGUES).call())?;
            Ok(items(&parse_json(&body)?["result"])
                .filter(|l| l["realm"] == "poe2")
                .filter_map(|l| l["id"].as_str().map(str::to_string))
                .collect())
        })
    }

    fn search(&mut self, league: &str, query: &Value) -> Result<Call<SearchResult>, Instant> {
        let place = self.routes.reserve(Kind::Search)?;
        let url = format!("{SITE}/api/trade2/search/poe2/{}", encode(league));
        let body = query.to_string();
        Ok(Box::new(move || {
            let answer = place.send(|address| {
                let request = address.agent.post(&url).config().timeout_global(Some(LONGEST_ANSWER)).build();
                request.header("Content-Type", "application/json").header("Accept", "application/json").send(&body)
            })?;
            let json = parse_json(&answer)?;
            Ok(SearchResult {
                id: json["id"].as_str().unwrap_or_default().to_string(),
                ids: items(&json["result"]).filter_map(|v| v.as_str().map(str::to_string)).collect(),
                total: json["total"].as_u64().unwrap_or(0),
            })
        }))
    }

    fn fetch(&mut self, search_id: &str, ids: &[String]) -> Result<Call<Vec<Listing>>, Instant> {
        self.page(search_id, ids, parse_listings)
    }

    fn offers(&mut self, search_id: &str, ids: &[String]) -> Result<Call<Vec<Offer>>, Instant> {
        self.page(search_id, ids, parse_offers)
    }

    fn rates(&mut self, league: &str) -> Call<Rates> {
        let (routes, hours, league) = (self.routes.clone(), self.hours.clone(), league.to_string());
        Box::new(move || load_rates(&|hour| load_hour(&routes, &hours, &league, hour)))
    }

    fn goods(&mut self, league: &str, hour: i64) -> Call<Goods> {
        let (routes, hours, league) = (self.routes.clone(), self.hours.clone(), league.to_string());
        Box::new(move || Ok(Goods::clone(&load_hour(&routes, &hours, &league, hour)?.1)))
    }

    fn free_searches(&self) -> usize {
        self.routes.free_searches()
    }

    fn room_at(&self, seconds: u32, searches: usize) -> Option<Instant> {
        self.routes.room_at(seconds, searches)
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

    fn icons(&self, goods: Vec<&'static str>) -> Option<LoadIcons> {
        let (agent, paths) = (self.routes.any_agent()?, self.pictures.clone());
        Some(Box::new(move |is_known| load_icons(&agent, &paths, &goods, is_known)))
    }

    fn network(&mut self) -> Network {
        self.routes.network()
    }
}

impl TradeClient {
    /// A page of what a search has found.
    fn page<T: 'static>(&self, search_id: &str, ids: &[String], read: fn(&Value) -> T) -> Result<Call<T>, Instant> {
        let place = self.routes.reserve(Kind::Fetch)?;
        let url = format!("{SITE}/api/trade2/fetch/{}?query={}", ids.join(","), encode(search_id));
        Ok(Box::new(move || {
            let answer = place.send(|address| {
                let request = address.agent.get(&url).config().timeout_global(Some(LONGEST_ANSWER)).build();
                request.header("Accept", "application/json").call()
            })?;
            Ok(read(&parse_json(&answer)?))
        }))
    }
}

fn load_hour(routes: &Routes, hours: &Mutex<Vec<Hour>>, league: &str, hour: i64) -> Result<(Rates, Arc<Goods>), TradeError> {
    let hours = || hours.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((.., rates, goods)) = hours().iter().find(|known| (known.0.as_str(), known.1) == (league, hour)) {
        return Ok((*rates, goods.clone()));
    }
    let url = format!("{CURRENCY_EXCHANGE}/{hour}");
    let body = routes.read(Server::Other, &|address| address.agent.get(&url).call())?;
    // The others may be all right, so this is not a failure of the connection.
    let (rates, goods) =
        Rates::parse(&body, league).map_err(|_| TradeError::Rejected("the exchange has sent an unreadable hour".into()))?;
    let goods = Arc::new(goods);
    keep_hour(&mut hours(), (league.into(), hour, rates, goods.clone()), unix_now());
    Ok((rates, goods))
}

fn keep_hour(hours: &mut Vec<Hour>, hour: Hour, now: i64) {
    let (_, began, _, goods) = &hour;
    if goods.is_empty() && now - began <= PUBLISHED {
        return;
    }
    if hours.len() >= HOURS_KEPT {
        hours.remove(0);
    }
    hours.push(hour);
}

fn load_rates(load: &dyn Fn(i64) -> Result<(Rates, Arc<Goods>), TradeError>) -> Result<Rates, TradeError> {
    let hour = unix_now() / 3600 * 3600;
    let mut found: Option<Rates> = None;
    let mut error = TradeError::Temporary("no currency rates".into());
    for back in 1..=RATE_HOURS {
        let loaded = load(hour - back * 3600).map(|(rates, _)| rates);
        // Without a working connection the older hours will not load either.
        let offline = matches!(loaded, Err(TradeError::Temporary(_) | TradeError::Limited(_)));
        match (loaded, &mut found) {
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

/// The page with exactly this search. It costs no request, because the site runs the query itself.
pub fn search_page_url(league: &str, query: &Value) -> String {
    format!("{SITE}/trade2/search/poe2/{}?q={}", encode(league), encode(&query.to_string()))
}

/// The page where everything is exchanged in the game.
pub fn exchange_url(league: &str) -> String {
    format!("{SITE}/trade2/exchange/poe2/{}", encode(league))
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

    /// In a quiet league most hours are empty, and each of them is several megabytes.
    #[test]
    fn an_empty_hour_is_loaded_again_only_while_it_may_not_be_published() {
        let (mut hours, now) = (Vec::new(), 100 * 3600 + 1);
        for began in [99, 98, 97] {
            keep_hour(&mut hours, ("L".into(), began * 3600, Rates::default(), Arc::default()), now);
        }
        assert_eq!(hours.iter().map(|hour| hour.1 / 3600).collect::<Vec<_>>(), [98, 97]);
        let goods = Arc::new(Goods::fixed(&[(0, 1.0, 1.0)]));
        for began in 99..99 + HOURS_KEPT as i64 {
            keep_hour(&mut hours, ("L".into(), began * 3600, Rates::default(), goods.clone()), now);
        }
        assert_eq!((hours.len(), hours[0].1 / 3600), (HOURS_KEPT, 99));
    }
}
