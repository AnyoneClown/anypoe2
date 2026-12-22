//! Requests to the trade site and to the public currency exchange history.

use crate::connection::{reason, Check, Connection, Kind, Network, Response, Routes, Server};
use crate::parser::{first_int, Values, PROPS, PROP_COUNT};
use crate::rates::Rates;
use serde_json::Value;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const SITE: &str = "https://www.pathofexile.com";
const LEAGUES: &str = "https://www.pathofexile.com/api/trade2/data/leagues";
/// The names and pictures of everything that is exchanged.
const STATIC: &str = "https://www.pathofexile.com/api/trade2/data/static";
const IMAGES: &str = "https://web.poecdn.com";
/// The currencies prices are usually asked in.
const WITH_ICONS: [&str; 11] = ["exalted", "divine", "chaos", "regal", "alch", "vaal", "annul", "chance", "aug", "transmute", "mirror"];
const CURRENCY_EXCHANGE: &str = "https://web.poecdn.com/api/currency-exchange/poe2";
/// How many past hours of the currency exchange to look through for a missing rate.
const RATE_HOURS: i64 = 6;

#[derive(Debug, Clone, PartialEq)]
pub enum TradeError {
    /// Nothing was sent: the rate limit allows the next request only at this moment.
    Limited(Instant),
    /// Worth trying again later: no connection, a timeout, a server error.
    Temporary(String),
    /// Trade did not accept this particular request, so repeating it is pointless.
    Rejected(String),
    /// Trade refuses access altogether. GGG counts refused requests, so nothing else may be sent.
    Refused(String),
}

/// A trade listing reduced to what the comparison needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub seller: String,
    pub amount: f64,
    pub currency: String,
    /// Unix time when the listing appeared.
    pub indexed: Option<i64>,
    /// Can be bought right away, without the seller.
    pub instant: bool,
    pub corrupted: bool,
    pub values: Values,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub id: String,
    pub ids: Vec<String>,
    pub total: u64,
}

/// The picture of a currency.
pub struct Icon {
    pub currency: String,
    pub png: Vec<u8>,
}

/// Loads the pictures and tells whether these are all of them. Takes a while, so it is run in a
/// thread of its own.
pub type LoadIcons = Box<dyn FnOnce() -> (Vec<Icon>, bool) + Send>;

/// Where listings and rates come from: the real site, or a made-up one in tests.
pub trait Market {
    /// All leagues of the game; the current challenge league comes first.
    fn leagues(&mut self) -> Result<Vec<String>, TradeError>;
    fn search(&mut self, league: &str, query: &Value) -> Result<SearchResult, TradeError>;
    /// At most 10 listings per call.
    fn fetch(&mut self, search_id: &str, ids: &[String]) -> Result<Vec<Listing>, TradeError>;
    /// Rates from the last finished hour; what was not exchanged then comes from older hours.
    /// Fails only when not a single hour could be read.
    fn rates(&mut self, league: &str) -> Result<Rates, TradeError>;
    /// Sends the requests from these addresses from now on.
    fn connect(&mut self, _: &Connection) {}
    /// Checks all proxies again, whatever is known about them.
    fn check_all(&mut self) {}
    /// When the next check is due.
    fn next_check(&self) -> Option<Instant> {
        None
    }
    /// The checks that are due. They take time and may run in any thread.
    fn checks(&mut self) -> Vec<Check> {
        Vec::new()
    }
    /// `None` while there is no working connection.
    fn icons(&self) -> Option<LoadIcons> {
        None
    }
    /// The state of every address and how much of its search limit is used up, by all programs together.
    fn network(&mut self) -> Network {
        Network::default()
    }
}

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
        Some(Box::new(move || load_icons(&agent)))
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

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn unreadable() -> TradeError {
    TradeError::Temporary("the server sent an unreadable response".into())
}

fn load_icons(agent: &ureq::Agent) -> (Vec<Icon>, bool) {
    let get = |url: &str| agent.get(url).call().ok().filter(|r| r.status().is_success());
    let list = get(STATIC).and_then(|r| parse_json(&receive(r).ok()?).ok());
    let paths = list.map(|json| icon_paths(&json)).unwrap_or_default();
    let all = paths.len();
    let load = |(currency, path): (String, String)| {
        let mut response = get(&format!("{IMAGES}{path}"))?;
        let png = response.body_mut().with_config().limit(256 * 1024).read_to_vec().ok()?;
        Some(Icon { currency, png })
    };
    let icons: Vec<Icon> = paths.into_iter().filter_map(load).collect();
    let complete = all > 0 && icons.len() == all;
    (icons, complete)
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

/// The addresses of the pictures on their server.
fn icon_paths(json: &Value) -> Vec<(String, String)> {
    let entries = items(&json["result"]).flat_map(|group| items(&group["entries"]));
    let path = |entry: &Value| {
        let id = entry["id"].as_str().filter(|id| WITH_ICONS.contains(id))?;
        Some((id.to_string(), entry["image"].as_str().filter(|path| path.starts_with('/'))?.to_string()))
    };
    entries.filter_map(path).collect()
}

/// The whole body of an answer, whatever it says.
pub fn receive(mut response: Response) -> Result<String, ureq::Error> {
    response.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string()
}

/// What an answer means.
pub fn judge(status: u16, body: String) -> Result<String, TradeError> {
    if (200..300).contains(&status) {
        Ok(body)
    } else {
        Err(error_of(status, &body))
    }
}

fn error_of(status: u16, body: &str) -> TradeError {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let detail = json["error"]["message"].as_str().map(|m| format!(": {m}")).unwrap_or_default();
    let message = format!("trade answered {status}{detail}");
    match status {
        401 | 403 => TradeError::Refused(format!("{message}. Open the trade site in a browser to see why")),
        408 | 425 | 429 | 500.. => TradeError::Temporary(message),
        _ => TradeError::Rejected(message),
    }
}

fn parse_json(text: &str) -> Result<Value, TradeError> {
    serde_json::from_str(text).map_err(|_| unreadable())
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

pub fn encode(s: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => encoded.push(b as char),
            _ => drop(write!(encoded, "%{b:02X}")),
        }
    }
    encoded
}

pub fn parse_listings(json: &Value) -> Vec<Listing> {
    items(&json["result"])
        .filter(|row| row["gone"] != true)
        .filter_map(|row| {
            let (listing, item) = (&row["listing"], &row["item"]);
            let price = &listing["price"]; // null when the listing is gone or has no price
            let mut values = [0; PROP_COUNT];
            for prop in items(&item["properties"]) {
                if let Some(i) = PROPS.iter().position(|p| prop["type"].as_i64() == Some(p.listing_type)) {
                    values[i] = prop["values"][0][0].as_str().and_then(first_int).unwrap_or(0);
                }
            }
            Some(Listing {
                seller: listing["account"]["name"].as_str().unwrap_or("?").to_string(),
                amount: price["amount"].as_f64()?,
                currency: price["currency"].as_str()?.to_string(),
                indexed: listing["indexed"].as_str().and_then(parse_iso),
                instant: !listing["fee"].is_null(),
                corrupted: item["corrupted"] == true,
                values,
            })
        })
        .collect()
}

/// `2026-12-22T01:10:29Z` → Unix time.
fn parse_iso(s: &str) -> Option<i64> {
    let n = |range: std::ops::Range<usize>| s.get(range)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    // Days since 1970-01-01 (the days_from_civil algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pictures_of_currencies_are_found() {
        let json = json!({"result": [
            {"id": "Currency", "entries": [
                {"id": "chaos", "text": "Chaos Orb", "image": "/gen/image/abc/CurrencyRerollRare.png"},
                {"id": "sep", "text": ""},
                {"id": "wisdom", "text": "Scroll of Wisdom", "image": "/gen/image/def/CurrencyIdentification.png"},
                {"id": "divine", "text": "Divine Orb", "image": "https://elsewhere.example.com/x.png"},
            ]},
            {"id": "Misc", "entries": []},
        ]});
        assert_eq!(icon_paths(&json), [("chaos".to_string(), "/gen/image/abc/CurrencyRerollRare.png".to_string())]);
    }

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

    #[test]
    fn real_listings_are_parsed() {
        // A real trade2/fetch response with the seller names replaced.
        let json: Value = serde_json::from_str(include_str!("../tests/listings.json")).unwrap();
        let listings = parse_listings(&json);
        assert_eq!(listings.len(), 10);
        // No Item Rarity, Pack Size 22, no Monster Rarity, Effectiveness 13, Drop Chance 60
        assert_eq!(listings[0].values, [0, 22, 0, 13, 60]);
        assert_eq!(listings[1].values, [27, 16, 36, 0, 100]);
        assert_eq!((listings[0].amount, listings[0].currency.as_str()), (3.0, "exalted"));
        assert_eq!(listings[0].indexed, Some(1_797_901_829));
        assert!(listings.iter().all(|l| l.instant));
    }

    #[test]
    fn removed_and_unpriced_listings_are_skipped() {
        let sold = json!({"gone": true, "listing": {"price": {"amount": 1, "currency": "exalted"}, "account": {"name": "a"}}, "item": {}});
        let json = json!({"result": [null, {"listing": {"price": null, "account": {"name": "a"}}, "item": {}}, sold]});
        assert!(parse_listings(&json).is_empty());
    }

    #[test]
    fn league_names_are_encoded() {
        assert_eq!(encode("Conquerors of Wraeclast"), "Conquerors%20of%20Wraeclast");
        assert_eq!(encode("{\"\u{e9}\"}"), "%7B%22%C3%A9%22%7D");
    }

    #[test]
    fn errors_are_told_apart() {
        assert!(matches!(error_of(503, "<html>"), TradeError::Temporary(_)));
        assert!(matches!(error_of(429, ""), TradeError::Temporary(_)));
        assert!(matches!(error_of(403, "<html>"), TradeError::Refused(_)));
        assert_eq!(
            error_of(400, r#"{"error":{"code":2,"message":"Invalid query"}}"#),
            TradeError::Rejected("trade answered 400: Invalid query".into())
        );
    }
}
