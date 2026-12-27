//! Writes `crates/item/src/pieces.txt`: what is neither worn nor exchanged in the game, and so is sold only on the trade
//! site, with its picture and its names in every language of the client. The names come from the data of Exiled Exchange 2.
//! Run it after `goods_data`, when a new league adds something:
//!
//! `cargo run --example pieces_data -- <Exiled-Exchange-2>/renderer/public/data <items.json>`
//!
//! The second file is https://www.pathofexile.com/api/trade2/data/items, which tells what can be sold there at all.

use item::good;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const LANGUAGES: [&str; 10] = ["en", "ru", "ko", "cmn-Hant", "de", "es", "fr", "ja", "pt", "th"];
/// The groups of the trade site that have such things. Waystones and tablets are in the first one too.
const GROUPS: [&str; 3] = ["map", "wombgift", "currency"];

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `[25,14,{"f":"2DItems/Maps/TangamazuKey","scale":1}]` stands in the address of a picture, in the letters of Base64.
fn picture(address: &str) -> Option<String> {
    let letters = address.split("/gen/image/").nth(1)?.split('/').next()?;
    let value = |letter: u8| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".iter().position(|known| *known == letter);
    let mut bytes = Vec::new();
    let (mut bits, mut count) = (0_u32, 0);
    for value in letters.bytes().filter_map(value) {
        (bits, count) = (bits << 6 | value as u32, count + 6);
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    let about: Value = serde_json::from_slice(&bytes).ok()?;
    Some(about[2]["f"].as_str()?.strip_prefix("2DItems/")?.to_string())
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (folder, items) = arguments.next().zip(arguments.next()).expect("the folder and the file are missing");
    let items: Value = serde_json::from_str(&read(Path::new(&items))).unwrap();
    let groups = items["result"].as_array().unwrap().iter().filter(|group| GROUPS.iter().any(|known| group["id"] == *known));
    let types = groups.flat_map(|group| group["entries"].as_array().unwrap()).filter(|entry| entry["flags"]["unique"] != true);
    // What the players never see has a mark of the developers.
    let is_other = |name: &str| {
        let is_exchanged = good::all().iter().any(|known| known.name == name);
        is_exchanged || name.starts_with("Waystone") || name.ends_with(" Tablet") || name.starts_with("[DNT]")
    };
    let mut pieces: BTreeMap<&str, (String, Vec<BTreeSet<String>>)> =
        types.filter_map(|entry| entry["type"].as_str()).filter(|name| !is_other(name)).map(|name| (name, Default::default())).collect();
    for language in LANGUAGES {
        pieces.values_mut().for_each(|(_, names)| names.push(BTreeSet::new()));
        for line in read(&Path::new(&folder).join(language).join("items.ndjson")).lines() {
            let item: Value = serde_json::from_str(line).unwrap();
            let Some((known, names)) = item["refName"].as_str().and_then(|name| pieces.get_mut(name)) else { continue };
            names.last_mut().unwrap().extend(item["name"].as_str().map(String::from));
            if known.is_empty() {
                *known = item["icon"].as_str().and_then(picture).unwrap_or_default();
            }
        }
    }
    let mut out = String::from(
        "# Written by examples/pieces_data.rs from the data of Exiled Exchange 2 (MIT, see NOTICE.txt) and the types on trade.\n\
         # The English name, which is the one on trade, the picture, then the names in the other languages.\n",
    );
    for (english, (picture, names)) in &pieces {
        // Some have two names in a language, and some the English one in all of them.
        let others: BTreeSet<&str> = names.iter().flatten().map(String::as_str).filter(|name| name != english).collect();
        out += &format!("{english}\t{picture}\t{}\n", others.into_iter().collect::<Vec<_>>().join("\t"));
    }
    std::fs::write("crates/item/src/pieces.txt", &out).unwrap();
    println!("{} pieces, {} KB", pieces.len(), out.len() / 1024);
}
