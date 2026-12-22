//! Запити до trade-сайту та публічної історії обміну валют.

use crate::parser::{first_int, Values, PROPS, PROP_COUNT};
use crate::ratelimit::RateGate;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const SITE: &str = "https://www.pathofexile.com";
const CURRENCY_EXCHANGE: &str = "https://web.poecdn.com/api/currency-exchange/poe2";

#[derive(Debug, Clone, PartialEq)]
pub enum TradeError {
    /// Камінь прибрали зі списку, поки ми чекали.
    Cancelled,
    /// Разова проблема: немає зв'язку, тайм-аут, помилка сервера.
    Temporary(String),
    /// Trade відхилив запит. Повторювати його для решти каменів не можна:
    /// GGG рахує помилкові запити й обмежує за них доступ.
    Rejected(String),
}

/// Один лот із trade, зведений до того, що потрібно для порівняння.
#[derive(Clone, Debug)]
pub struct Listing {
    pub seller: String,
    pub amount: f64,
    pub currency: String,
    /// Unix-час, коли лот з'явився.
    pub indexed: Option<i64>,
    pub values: Values,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub id: String,
    pub ids: Vec<String>,
    pub total: u64,
}

/// Що робити, поки доводиться чекати ліміт.
pub trait Waiter {
    /// `Some(скільки ще чекати)` або `None`, коли чекати вже не треба.
    fn waiting(&self, left: Option<Duration>);
    fn cancelled(&self) -> bool;
}

pub struct TradeClient {
    agent: ureq::Agent,
    started: Instant,
    search_gate: RateGate,
    fetch_gate: RateGate,
}

impl Default for TradeClient {
    fn default() -> Self {
        // Schannel і системне сховище сертифікатів Windows.
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent("WaystonePricer/0.1")
            .tls_config(tls)
            .build();
        Self { agent: config.into(), started: Instant::now(), search_gate: RateGate::default(), fetch_gate: RateGate::default() }
    }
}

type Response = ureq::http::Response<ureq::Body>;

impl TradeClient {
    pub fn leagues(&self) -> Result<Vec<String>, TradeError> {
        let body = read(self.agent.get(format!("{SITE}/api/trade2/data/leagues")).call())?;
        Ok(items(&parse_json(&body)?["result"])
            .filter(|l| l["realm"] == "poe2")
            .filter_map(|l| l["id"].as_str().map(str::to_string))
            .collect())
    }

    pub fn search(&mut self, league: &str, query: &Value, waiter: &dyn Waiter) -> Result<SearchResult, TradeError> {
        let url = format!("{SITE}/api/trade2/search/poe2/{}", encode(league));
        let body = query.to_string();
        let agent = self.agent.clone();
        let text = send(&mut self.search_gate, self.started, waiter, || {
            agent.post(&url).header("Content-Type", "application/json").header("Accept", "application/json").send(&body)
        })?;
        let json = parse_json(&text)?;
        Ok(SearchResult {
            id: json["id"].as_str().unwrap_or_default().to_string(),
            ids: items(&json["result"]).filter_map(|v| v.as_str().map(str::to_string)).collect(),
            total: json["total"].as_u64().unwrap_or(0),
        })
    }

    /// Не більше 10 лотів за один виклик.
    pub fn fetch(&mut self, search_id: &str, ids: &[String], waiter: &dyn Waiter) -> Result<Vec<Listing>, TradeError> {
        let url = format!("{SITE}/api/trade2/fetch/{}?query={}", ids.join(","), encode(search_id));
        let agent = self.agent.clone();
        let text = send(&mut self.fetch_gate, self.started, waiter, || agent.get(&url).header("Accept", "application/json").call())?;
        Ok(parse_listings(&parse_json(&text)?))
    }

    /// Курси за останню завершену годину, у якій були обміни.
    pub fn rates(&self, league: &str) -> Result<Rates, TradeError> {
        let hour = unix_now() / 3600 * 3600;
        for back in 1..=6 {
            let body = read(self.agent.get(format!("{CURRENCY_EXCHANGE}/{}", hour - back * 3600)).call())?;
            if let Some(rates) = Rates::parse(&parse_json(&body)?, league) {
                return Ok(rates);
            }
        }
        Err(TradeError::Temporary(format!("немає курсів валют для ліги {league}")))
    }
}

pub fn search_page_url(league: &str, search_id: &str) -> String {
    format!("{SITE}/trade2/search/poe2/{}/{search_id}", encode(league))
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn send(
    gate: &mut RateGate,
    started: Instant,
    waiter: &dyn Waiter,
    request: impl Fn() -> Result<Response, ureq::Error>,
) -> Result<String, TradeError> {
    let now = || started.elapsed().as_secs_f64();
    let mut retried = false;
    loop {
        loop {
            if waiter.cancelled() {
                waiter.waiting(None);
                return Err(TradeError::Cancelled);
            }
            let left = gate.next_allowed(now()) - now();
            if left <= 0.0 {
                break;
            }
            waiter.waiting(Some(Duration::from_secs_f64(left)));
            std::thread::sleep(Duration::from_secs_f64(left.min(0.25)));
        }
        waiter.waiting(None);

        gate.on_sent(now());
        let response = match request() {
            Ok(r) => r,
            Err(e) => return Err(TradeError::Temporary(format!("немає зв'язку з trade: {e}"))),
        };
        let limited = response.status().as_u16() == 429;
        let retry_after = limited.then(|| header(&response, "retry-after").parse().unwrap_or(60));
        let names = header(&response, "x-rate-limit-rules").to_lowercase();
        let joined = |suffix: &str| {
            let all: Vec<&str> = names.split(',').map(|n| header(&response, &format!("x-rate-limit-{}{suffix}", n.trim()))).collect();
            all.join(",")
        };
        gate.on_response(now(), &joined(""), &joined("-state"), retry_after);

        if limited && !retried {
            retried = true;
            continue;
        }
        return read(Ok(response));
    }
}

fn header<'a>(response: &'a Response, name: &str) -> &'a str {
    response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}

fn read(result: Result<Response, ureq::Error>) -> Result<String, TradeError> {
    let mut response = result.map_err(|e| TradeError::Temporary(format!("немає зв'язку: {e}")))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| TradeError::Temporary(format!("обірвалася відповідь: {e}")))?;
    if (200..300).contains(&status) {
        return Ok(body);
    }
    let json: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let detail = json["error"]["message"].as_str().map(|m| format!(": {m}")).unwrap_or_default();
    let message = format!("trade відповів {status}{detail}");
    Err(if status < 500 { TradeError::Rejected(message) } else { TradeError::Temporary(message) })
}

fn parse_json(text: &str) -> Result<Value, TradeError> {
    serde_json::from_str(text).map_err(|_| TradeError::Temporary("незрозуміла відповідь сервера".into()))
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn parse_listings(json: &Value) -> Vec<Listing> {
    items(&json["result"])
        .filter_map(|row| {
            let price = &row["listing"]["price"]; // null, якщо лот уже знято або він без ціни
            let mut values = [0; PROP_COUNT];
            for prop in items(&row["item"]["properties"]) {
                if let Some(i) = PROPS.iter().position(|p| prop["type"].as_i64() == Some(p.listing_type)) {
                    values[i] = prop["values"][0][0].as_str().and_then(first_int).unwrap_or(0);
                }
            }
            Some(Listing {
                seller: row["listing"]["account"]["name"].as_str().unwrap_or("?").to_string(),
                amount: price["amount"].as_f64()?,
                currency: price["currency"].as_str()?.to_string(),
                indexed: row["listing"]["indexed"].as_str().and_then(parse_iso),
                values,
            })
        })
        .collect()
}

/// `2026-12-22T01:10:29Z` → unix-час.
fn parse_iso(s: &str) -> Option<i64> {
    let n = |range: std::ops::Range<usize>| s.get(range)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    // Дні від 1970-01-01 (алгоритм days_from_civil).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

/// Курси валют у exalted, пораховані з реальних обсягів обміну.
#[derive(Clone, Debug)]
pub struct Rates(HashMap<String, f64>);

/// Назва валюти в trade → її id в обміні (без спільного префікса).
const CURRENCIES: [(&str, &str); 21] = [
    ("exalted", "AddModToRare"),
    // divine і chaos мають бути першими: через них рахується решта.
    ("divine", "ModValues"),
    ("chaos", "RerollRare"),
    ("greater-exalted-orb", "AddModToRare2"),
    ("perfect-exalted-orb", "AddModToRare3"),
    ("greater-chaos-orb", "RerollRare2"),
    ("perfect-chaos-orb", "RerollRare3"),
    ("regal", "UpgradeMagicToRare"),
    ("greater-regal-orb", "UpgradeMagicToRare2"),
    ("perfect-regal-orb", "UpgradeMagicToRare3"),
    ("alch", "UpgradeToRare"),
    ("vaal", "Corrupt"),
    ("annul", "RemoveMod"),
    ("chance", "UpgradeRandomly"),
    ("aug", "AddModToMagic"),
    ("greater-orb-of-augmentation", "AddModToMagic2"),
    ("perfect-orb-of-augmentation", "AddModToMagic3"),
    ("transmute", "UpgradeToMagic"),
    ("greater-orb-of-transmutation", "UpgradeToMagic2"),
    ("perfect-orb-of-transmutation", "UpgradeToMagic3"),
    ("mirror", "Duplicate"),
];

impl Rates {
    pub fn fixed(values: &[(&str, f64)]) -> Self {
        let mut map = HashMap::from([("exalted".to_string(), 1.0)]);
        map.extend(values.iter().map(|(k, v)| (k.to_string(), *v)));
        Self(map)
    }

    /// Скільки exalted коштує одиниця валюти; `None`, якщо курс невідомий.
    pub fn get(&self, currency: &str) -> Option<f64> {
        self.0.get(currency).copied()
    }

    /// `None`, якщо цієї години не міняли divine або chaos.
    pub fn parse(json: &Value, league: &str) -> Option<Self> {
        let id = |short: &str| format!("Metadata/Items/Currency/Currency{short}");
        let known: HashSet<String> = CURRENCIES.iter().map(|c| id(c.1)).collect();
        // (a, b) → скільки a обміняли в парі з b
        let mut volume: HashMap<(&str, &str), f64> = HashMap::new();
        for market in items(&json["markets"]).filter(|m| m["league"] == league) {
            let (Some(a), Some(b)) = (market["market_pair"][0].as_str(), market["market_pair"][1].as_str()) else { continue };
            if known.contains(a) && known.contains(b) {
                volume.insert((a, b), market["volume_traded"][a].as_f64().unwrap_or(0.0));
                volume.insert((b, a), market["volume_traded"][b].as_f64().unwrap_or(0.0));
            }
        }

        let mut rates = Self::fixed(&[]);
        for (tag, short) in &CURRENCIES[1..] {
            // Беремо пару з найбільшим обсягом: вона найточніша.
            let best = CURRENCIES[..3]
                .iter()
                .filter(|anchor| anchor.0 != *tag)
                .filter_map(|(anchor, anchor_short)| {
                    let (x, y) = (id(short), id(anchor_short));
                    let given = *volume.get(&(x.as_str(), y.as_str()))?;
                    let got = volume.get(&(y.as_str(), x.as_str()))? * rates.get(anchor)?;
                    (given > 0.0 && got > 0.0).then_some((got, got / given))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, rate)) = best {
                rates.0.insert(tag.to_string(), rate);
            }
        }
        (rates.get("divine").is_some() && rates.get("chaos").is_some()).then_some(rates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn real_listings_are_parsed() {
        // Справжня відповідь trade2/fetch; імена продавців замінено.
        let json: Value = serde_json::from_str(include_str!("../tests/listings.json")).unwrap();
        let listings = parse_listings(&json);
        assert_eq!(listings.len(), 10);
        // Item Rarity немає, Pack Size 22, Monster Rarity немає, Effectiveness 13, Drop Chance 60
        assert_eq!(listings[0].values, [0, 22, 0, 13, 60]);
        assert_eq!(listings[1].values, [27, 16, 36, 0, 100]);
        assert_eq!((listings[0].amount, listings[0].currency.as_str()), (3.0, "exalted"));
        assert_eq!(listings[0].indexed, Some(1_797_901_829));
    }

    #[test]
    fn removed_and_unpriced_listings_are_skipped() {
        let json = json!({"result": [null, {"listing": {"price": null, "account": {"name": "a"}}, "item": {}}]});
        assert!(parse_listings(&json).is_empty());
    }

    #[test]
    fn rates_come_from_traded_volume() {
        let p = "Metadata/Items/Currency/Currency";
        let market = |a: &str, va: f64, b: &str, vb: f64| {
            let (a, b) = (format!("{p}{a}"), format!("{p}{b}"));
            json!({"league": "L", "market_pair": [a, b], "volume_traded": {a.clone(): va, b.clone(): vb}})
        };
        let json = json!({"markets": [
            market("ModValues", 10.0, "AddModToRare", 3000.0),
            market("RerollRare", 100.0, "AddModToRare", 1100.0),
            market("RerollRare", 2700.0, "ModValues", 100.0),
            market("RerollRare3", 10.0, "ModValues", 30.0),
        ]});
        let rates = Rates::parse(&json, "L").unwrap();
        assert_eq!(rates.get("divine"), Some(300.0));
        // Для chaos більший обсяг іде через divine: 100 div * 300 / 2700.
        assert!((rates.get("chaos").unwrap() - 11.11).abs() < 0.01);
        assert_eq!(rates.get("perfect-chaos-orb"), Some(900.0));
        assert_eq!(rates.get("mirror"), None);
        assert!(Rates::parse(&json, "інша ліга").is_none());
    }

    #[test]
    fn league_names_are_encoded() {
        assert_eq!(encode("Conquerors of Wraeclast"), "Conquerors%20of%20Wraeclast");
    }
}
