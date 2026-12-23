//! Pictures of currencies and tablets from the server of the game.

use super::{items, Icon};
use crate::item::table;
use crate::net::receive;
use serde_json::Value;

/// The names and pictures of everything that is exchanged.
const STATIC: &str = "https://www.pathofexile.com/api/trade2/data/static";
const IMAGES: &str = "https://web.poecdn.com";
/// The currencies prices are usually asked in.
const WITH_ICONS: [&str; 11] = ["exalted", "divine", "chaos", "regal", "alch", "vaal", "annul", "chance", "aug", "transmute", "mirror"];

pub(super) fn load_icons(agent: &ureq::Agent, is_known: &dyn Fn(&str) -> bool) -> (Vec<Icon>, bool) {
    let get = |url: &str| agent.get(url).call().ok().filter(|r| r.status().is_success());
    let (mut currencies, mut complete) = (Vec::new(), true);
    if !WITH_ICONS.into_iter().all(is_known) {
        let list = get(STATIC).and_then(|r| serde_json::from_str::<Value>(&receive(r).ok()?).ok());
        currencies = list.map(|json| icon_paths(&json)).unwrap_or_default();
        complete = !currencies.is_empty();
    }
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
fn icon_paths(json: &Value) -> Vec<(String, String)> {
    let entries = items(&json["result"]).flat_map(|group| items(&group["entries"]));
    let path = |entry: &Value| {
        let id = entry["id"].as_str().filter(|id| WITH_ICONS.contains(id))?;
        Some((id.to_string(), entry["image"].as_str().filter(|path| path.starts_with('/'))?.to_string()))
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
        assert_eq!(icon_paths(&json), [("chaos".to_string(), "/gen/image/abc/CurrencyRerollRare.png".to_string())]);
    }
}
