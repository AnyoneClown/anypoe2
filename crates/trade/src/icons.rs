//! Pictures of currencies and tablets from the server of the game, and those of the types of rare items from RePoE: the
//! server of the game has them too, but tells the address only together with a listing.

use super::{items, Icon};
use item::table;
use net::{encode, receive};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The names and pictures of everything that is exchanged.
const STATIC: &str = "https://www.pathofexile.com/api/trade2/data/static";
const IMAGES: &str = "https://web.poecdn.com";
/// The files of the game, under their own names: `Rings/Basetypes/GoldRing`.
const FILES: &str = "https://repoe-fork.github.io/poe2/Art/2DItems/";
/// The currencies prices are usually asked in. They are loaded in any case, and the others when the player has them.
const WITH_ICONS: [&str; 11] = ["exalted", "divine", "chaos", "regal", "alch", "vaal", "annul", "chance", "aug", "transmute", "mirror"];

/// How long the list of trade is left alone after it did not load. Refused requests are counted, and every new picture of a
/// rare item leads here, although it comes from elsewhere.
const LIST_PAUSE: Duration = Duration::from_secs(600);

/// Where the pictures of everything that is exchanged are.
#[derive(Default)]
pub(super) struct List {
    paths: HashMap<String, String>,
    failed_at: Option<Instant>,
}

pub(super) type Paths = Mutex<List>;

impl List {
    /// It is long, so it is read only once.
    fn read(&mut self, now: Instant, load: impl FnOnce() -> Option<Value>) {
        if self.paths.is_empty() && self.failed_at.is_none_or(|at| at + LIST_PAUSE <= now) {
            self.paths = load().map(|json| icon_paths(&json)).unwrap_or_default();
            self.failed_at = self.paths.is_empty().then_some(now);
        }
    }
}

pub(super) fn load_icons(agent: &ureq::Agent, paths: &Paths, goods: &[&str], is_known: &dyn Fn(&str) -> bool) -> (Vec<Icon>, bool) {
    let get = |url: &str| agent.get(url).call().ok().filter(|r| r.status().is_success());
    let missing = WITH_ICONS.iter().chain(goods).copied().filter(|name| !is_known(name));
    let (files, missing): (Vec<&str>, Vec<&str>) = missing.partition(|name| name.contains('/'));
    let mut list = paths.lock().unwrap_or_else(|e| e.into_inner());
    if !missing.is_empty() {
        list.read(Instant::now(), || get(STATIC).and_then(|r| serde_json::from_str(&receive(r).ok()?).ok()));
    }
    let mut complete = missing.is_empty() || !list.paths.is_empty();
    let currencies: Vec<_> = missing.iter().filter_map(|name| Some((name.to_string(), list.paths.get(*name)?.clone()))).collect();
    drop(list);
    let tablets = table::pictures().map(|(name, path)| (name.to_string(), path.to_string()));
    let of_game = currencies.into_iter().chain(tablets).filter(|(name, _)| !is_known(name));
    let files = files.into_iter().map(|name| (name.to_string(), file_url(name)));
    let mut icons = Vec::new();
    // The player is looking at the rare item right now.
    for (name, url) in files.chain(of_game.map(|(name, path)| (name, format!("{IMAGES}{path}")))) {
        match load_picture(agent, &url) {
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

/// Where the picture with this name is among the files of the game. Some names have a blank in them, and a link cannot.
fn file_url(name: &str) -> String {
    let path: Vec<String> = name.split('/').map(encode).collect();
    format!("{FILES}{}.png", path.join("/"))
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
    fn a_picture_with_a_blank_in_its_name_can_be_asked_for() {
        let text = "Item Class: Body Armours\nRarity: Unique\nThe Auspex\nExquisite Vest\n--------\nItem Level: 80\n";
        let picture = item::parse(text).unwrap().gear().unwrap().picture.unwrap();
        assert_eq!(picture, "Armours/BodyArmours/Uniques/The Auspex");
        let url = file_url(picture);
        assert_eq!(url, format!("{FILES}Armours/BodyArmours/Uniques/The%20Auspex.png"));
        assert!(url.parse::<ureq::http::Uri>().is_ok());
        assert_eq!(file_url("Rings/Basetypes/GoldRing"), format!("{FILES}Rings/Basetypes/GoldRing.png"));
    }

    #[test]
    fn a_list_that_trade_refuses_is_left_alone_for_a_while() {
        let (mut list, start) = (List::default(), Instant::now());
        let json = json!({"result": [{"id": "Currency", "entries": [{"id": "chaos", "image": "/gen/image/abc/Chaos.png"}]}]});
        let mut asked_at = Vec::new();
        // Somebody looks at one rare item after another, each with a picture that is not here yet.
        for minute in 0..40 {
            let answer = (minute >= 15).then(|| json.clone());
            list.read(start + Duration::from_secs(60 * minute), || {
                asked_at.push(minute);
                answer
            });
        }
        assert_eq!((asked_at, list.paths.len()), (vec![0, 10, 20], 1), "and it is not asked for again when it is known");
    }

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
