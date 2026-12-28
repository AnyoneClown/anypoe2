//! Requests to the trade site and to the public currency exchange history.

use super::icons::{load_icons, Paths};
use super::offers::{parse_offers, Offer};
use super::{items, parse_listings, unix_now, Call, Goods, Listing, LoadIcons, Market, Rates, SearchResult, TradeError};
use net::{encode, judge, reason, receive, Check, Connection, Kind, Network, Response, Routes, Server};
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};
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
/// and the goods come from the same ones. The last day is kept: older hours are read once, for the history.
const HOURS_KEPT: usize = 24;
/// An hour that began longer ago than this, in seconds, has been published, even if nothing was exchanged in it.
const PUBLISHED: i64 = 2 * 3600;

/// What was exchanged in a league during the hour that began at this time.
type Hour = (String, i64, Rates, Arc<Goods>);
type LoadedHour = Result<(Rates, Arc<Goods>), TradeError>;
/// Where an hour that is being loaded will be.
type Place = Arc<Mutex<Option<LoadedHour>>>;

#[derive(Default)]
struct Hours {
    known: Vec<Hour>,
    /// Those that are being loaded now. Whoever loads one holds its lock, and leaves the answer there for the others.
    loading: Vec<(String, i64, Place)>,
}

#[derive(Default)]
pub struct TradeClient {
    routes: Routes,
    hours: Arc<Mutex<Hours>>,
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
            parse_search(&answer)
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

    fn past(&mut self, league: &str, hour: i64) -> Option<Call<(Rates, Goods)>> {
        let (routes, hours, league) = (self.routes.clone(), self.hours.clone(), league.to_string());
        Some(Box::new(move || {
            let (rates, goods) = load_hour(&routes, &hours, &league, hour)?;
            Ok((rates, Arc::unwrap_or_clone(goods)))
        }))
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
            Ok(read(&parse_page(&answer)?))
        }))
    }
}

fn load_hour(routes: &Routes, hours: &Mutex<Hours>, league: &str, hour: i64) -> LoadedHour {
    load_once(hours, league, hour, &|| {
        let url = format!("{CURRENCY_EXCHANGE}/{hour}");
        let body = routes.read(Server::Other, &|address| address.agent.get(&url).call())?;
        // The others may be all right, so this is not a failure of the connection.
        let (rates, goods) =
            Rates::parse(&body, league).map_err(|_| TradeError::Rejected("the exchange has sent an unreadable hour".into()))?;
        Ok((rates, Arc::new(goods)))
    })
}

/// The rates and the goods often need the same hour at the same time. Then one of them loads it, and the other waits.
fn load_once(hours: &Mutex<Hours>, league: &str, hour: i64, load: &dyn Fn() -> LoadedHour) -> LoadedHour {
    let answer = {
        let mut hours = lock(hours);
        if let Some((.., rates, goods)) = hours.known.iter().find(|known| (known.0.as_str(), known.1) == (league, hour)) {
            return Ok((*rates, goods.clone()));
        }
        let loading = hours.loading.iter().find(|loading| (loading.0.as_str(), loading.1) == (league, hour));
        loading.map(|loading| loading.2.clone()).unwrap_or_else(|| {
            let answer = Place::default();
            hours.loading.push((league.into(), hour, answer.clone()));
            answer
        })
    };
    let mut place = lock(&answer);
    // If there is none although somebody has held the lock, a mistake in this program has ended that.
    if let Some(loaded) = &*place {
        return loaded.clone();
    }
    let loaded = load();
    *place = Some(loaded.clone());
    let mut hours = lock(hours);
    hours.loading.retain(|loading| !Arc::ptr_eq(&loading.2, &answer));
    if let Ok((rates, goods)) = &loaded {
        keep_hour(&mut hours.known, (league.into(), hour, *rates, goods.clone()), unix_now());
    }
    loaded
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn keep_hour(hours: &mut Vec<Hour>, hour: Hour, now: i64) {
    let (_, began, _, goods) = &hour;
    if goods.is_empty() && now - began <= PUBLISHED {
        return;
    }
    let league = hour.0.clone();
    hours.push(hour);
    if hours.len() > HOURS_KEPT {
        // Those of another league are hardly ever needed again, and old ones neither.
        let oldest = (0..hours.len()).min_by_key(|i| (hours[*i].0 == league, hours[*i].1)).unwrap_or(0);
        hours.remove(oldest);
    }
}

fn load_rates(load: &dyn Fn(i64) -> LoadedHour) -> Result<Rates, TradeError> {
    let hour = unix_now() / 3600 * 3600;
    let mut found: Option<Rates> = None;
    let mut error = TradeError::Temporary("no currency rates".into());
    for back in 1..=RATE_HOURS {
        match (load(hour - back * 3600).map(|(rates, _)| rates), &mut found) {
            // Without a working connection the older hours will not load either. What is known until now would count as
            // all there is for an hour, so it is no answer: the next try is soon, and it goes on from here.
            (Err(e @ (TradeError::Temporary(_) | TradeError::Limited(_))), _) => return Err(e),
            (Ok(rates), None) => found = Some(rates),
            (Ok(older), Some(rates)) => rates.fill_from(&older),
            (Err(e), _) => error = e,
        }
        if found.as_ref().is_some_and(Rates::is_complete) {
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
    parse_json(&judge(Server::Trade, status, body)?).map(drop)
}

fn parse_json(text: &str) -> Result<Value, TradeError> {
    serde_json::from_str(text).map_err(|_| unreadable())
}

/// An answer without a list tells nothing. That must not look like a search that has found nothing.
fn parse_page(text: &str) -> Result<Value, TradeError> {
    parse_json(text).and_then(|json| if json["result"].is_array() { Ok(json) } else { Err(unreadable()) })
}

fn parse_search(text: &str) -> Result<SearchResult, TradeError> {
    let json = parse_page(text)?;
    Ok(SearchResult {
        id: json["id"].as_str().filter(|id| !id.is_empty()).ok_or_else(unreadable)?.to_string(),
        ids: items(&json["result"]).filter_map(|v| v.as_str().map(str::to_string)).collect(),
        total: json["total"].as_u64().unwrap_or(0),
    })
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

    #[test]
    fn an_answer_without_a_list_is_not_one_that_has_found_nothing() {
        let search = |text| parse_search(text).map(|found| (found.id, found.ids, found.total));
        assert_eq!(search(r#"{"id":"x","complexity":4,"result":[],"total":0}"#), Ok(("x".into(), Vec::new(), 0)));
        assert_eq!(search(r#"{"id":"x","result":["a","b"],"total":7}"#), Ok(("x".into(), vec!["a".into(), "b".into()], 7)));
        for text in ["{}", "[]", "null", r#"{"id":"x"}"#, r#"{"id":"x","result":null,"total":0}"#, r#"{"result":[],"total":0}"#] {
            assert_eq!(search(text), Err(unreadable()), "{text}");
        }
        // Trade sends nothing in the place of a listing that does not exist any more.
        assert!(parse_page(r#"{"result":[null]}"#).is_ok_and(|page| parse_offers(&page).is_empty()));
        assert_eq!(parse_page(r#"{"error":{"code":1,"message":"Resource not found"}}"#), Err(unreadable()));
    }

    #[test]
    fn rates_that_lack_a_currency_are_no_answer_while_the_connection_is_gone() {
        let offline = TradeError::Temporary("no answer in time".into());
        let known = |rates: &[(&str, f64)]| -> LoadedHour { Ok((Rates::fixed(rates), Arc::default())) };
        // What these hours answer, the newest first, and how many of them were asked for.
        let rates = |hours: Vec<LoadedHour>| {
            let asked = std::cell::Cell::new(0);
            let answer = load_rates(&|_| hours[asked.replace(asked.get() + 1)].clone());
            (answer.map(|rates| (rates.get("divine"), rates.get("chaos"))), asked.get())
        };
        let (divine, chaos) = (known(&[("divine", 300.0)]), known(&[("chaos", 10.0)]));
        // Whoever asks again soon gets the rest, and an hour that was read is not loaded twice.
        assert_eq!(rates(vec![divine.clone(), Err(offline.clone()), chaos.clone()]), (Err(offline.clone()), 2));
        assert_eq!(rates(vec![known(&[]), Err(offline.clone()), divine.clone()]), (Err(offline.clone()), 2));
        // One hour that cannot be read says nothing about the others.
        let unreadable = Err(TradeError::Rejected("unreadable".into()));
        assert_eq!(rates(vec![divine.clone(), unreadable, chaos, Err(offline)]), (Ok((Some(300.0), Some(10.0))), 3));
        // In a quiet league nobody may have exchanged one of them for hours.
        assert_eq!(rates(vec![divine; 6]), (Ok((Some(300.0), None)), 6));
    }

    /// How many hours are being loaded, and how many are kept.
    fn counts(hours: &Mutex<Hours>) -> (usize, usize) {
        let hours = lock(hours);
        (hours.loading.len(), hours.known.len())
    }

    #[test]
    fn an_hour_is_not_loaded_twice_at_the_same_time() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (hours, loads) = (Mutex::<Hours>::default(), AtomicUsize::new(0));
        // Even one that nobody keeps, or that has failed, is good for whoever has waited for it.
        for answer in [Ok((Rates::default(), Arc::default())), Err(unreadable())] {
            loads.store(0, Ordering::Relaxed);
            let hour = unix_now() / 3600 * 3600 - 3600;
            let load = || {
                loads.fetch_add(1, Ordering::Relaxed);
                // Until the other one waits too, or has not waited at all.
                while loads.load(Ordering::Relaxed) == 1 && Arc::strong_count(&lock(&hours).loading[0].2) < 3 {
                    std::thread::yield_now();
                }
                answer.clone()
            };
            let get = || load_once(&hours, "L", hour, &load).map(|(_, goods)| goods.is_empty());
            let answers = std::thread::scope(|scope| [(); 2].map(|_| scope.spawn(get)).map(|thread| thread.join().unwrap()));
            let expected = answer.clone().map(|_| true);
            assert_eq!((answers, loads.load(Ordering::Relaxed)), ([expected.clone(), expected], 1));
            assert_eq!(counts(&hours), (0, 0));
        }
    }

    #[test]
    fn a_mistake_while_an_hour_is_loaded_does_not_stop_the_next_one() {
        let hours = Mutex::<Hours>::default();
        let mistake = || load_once(&hours, "L", 0, &|| panic!("on purpose"));
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(mistake)).is_err());
        assert!(load_once(&hours, "L", 0, &|| Ok(Default::default())).is_ok());
        assert_eq!(counts(&hours), (0, 1));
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
        // An older one does not take the place of a newer one, and one of another league does.
        keep_hour(&mut hours, ("L".into(), 0, Rates::default(), goods.clone()), now);
        assert_eq!((hours.len(), hours[0].1 / 3600), (HOURS_KEPT, 99));
        keep_hour(&mut hours, ("M".into(), 0, Rates::default(), goods), now);
        assert_eq!((hours.len(), hours[0].1 / 3600, hours[HOURS_KEPT - 1].0.as_str()), (HOURS_KEPT, 100, "M"));
    }
}
