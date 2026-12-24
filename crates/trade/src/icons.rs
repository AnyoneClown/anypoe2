//! Pictures of currencies and tablets from the server of the game.

use super::{items, Icon};
use item::table;
use net::receive;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

/// The names and pictures of everything that is exchanged.
const STATIC: &str = "https://www.pathofexile.com/api/trade2/data/static";
const IMAGES: &str = "https://web.poecdn.com";
/// The currencies prices are usually asked in. They are loaded in any case, and the others when the player has them.
const WITH_ICONS: [&str; 11] = ["exalted", "divine", "chaos", "regal", "alch", "vaal", "annul", "chance", "aug", "transmute", "mirror"];

/// Where the pictures of everything that is exchanged are. The list is long, so it is read only once.
pub(super) type Paths = Mutex<HashMap<String, String>>;

pub(super) fn load_icons(agent: &ureq::Agent, paths: &Paths, goods: &[&str], is_known: &dyn Fn(&str) -> bool) -> (Vec<Icon>, bool) {
    let get = |url: &str| agent.get(url).call().ok().filter(|r| r.status().is_success());
    let missing: Vec<&str> = WITH_ICONS.iter().chain(goods).copied().filter(|name| !is_known(name)).collect();
    let mut paths = paths.lock().unwrap_or_else(|e| e.into_inner());
    if !missing.is_empty() && paths.is_empty() {
        let list = get(STATIC).and_then(|r| serde_json::from_str::<Value>(&receive(r).ok()?).ok());
        *paths = list.map(|json| icon_paths(&json)).unwrap_or_default();
    }
    let mut complete = missing.is_empty() || !paths.is_empty();
    let currencies: Vec<_> = missing.iter().filter_map(|name| Some((name.to_string(), paths.get(*name)?.clone()))).collect();
    drop(paths);
    let tablets = table::pictures().map(|(name, path)| (name.to_string(), path.to_string()));
    let mut icons = Vec::new();
    for (name, path) in currencies.into_iter().chain(tablets).filter(|(name, _)| !is_known(name)) {
        match load_picture(agent, &format!("{IMAGES}{path}")) {
            Ok(Some(png)) => icons.push(Icon { name, png }),
            Ok(None) => {}
            Err(_) => complete = false,
        }
    }
    (icons, complete)
}

/// `None` when the server does not have this picture any more, so there is no point in asking again.
fn load_picture(agent: &ureq::Agent, url: &str) -> Result<Option<Vec<u8>>, ureq::Error> {
    let mut response = agent.get(url).call()?;
    match response.status().as_u16() {
        200..300 => response.body_mut().with_config().limit(256 * 1024).read_to_vec().map(Some),
        404 | 410 => Ok(None),
        status => Err(ureq::Error::StatusCode(status)),
    }
}

/// The addresses of the pictures on their server.
fn icon_paths(json: &Value) -> HashMap<String, String> {
    let entries = items(&json["result"]).flat_map(|group| items(&group["entries"]));
    let path = |entry: &Value| {
        Some((entry["id"].as_str()?.to_string(), entry["image"].as_str().filter(|path| path.starts_with('/'))?.to_string()))
    };
    entries.filter_map(path).collect()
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
        let paths = icon_paths(&json);
        assert_eq!(paths.len(), 2, "only from the server of the game");
        assert_eq!(paths["chaos"], "/gen/image/abc/CurrencyRerollRare.png");
        assert_eq!(paths["wisdom"], "/gen/image/def/CurrencyIdentification.png");
    }
}
