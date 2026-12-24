//! Writes `crates/item/src/goods.txt`: everything that can be exchanged in the game, with its names in every language
//! of the client. The names come from the data of Exiled Exchange 2, and the ids the exchange uses from the base items
//! of RePoE, https://repoe-fork.github.io/poe2/base_items.min.json. Run it again when a new league adds something:
//!
//! `cargo run --example goods_data -- <Exiled-Exchange-2>/renderer/public/data <base_items.min.json>`

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// English comes first: its names are the ones trade uses.
const LANGUAGES: [&str; 10] = ["en", "ru", "ko", "cmn-Hant", "de", "es", "fr", "ja", "pt", "th"];
const PREFIX: &str = "Metadata/Items/";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (folder, bases) = arguments.next().zip(arguments.next()).expect("the folder and the file are missing");
    let bases: Value = serde_json::from_str(&read(Path::new(&bases))).unwrap();
    let mut ids: HashMap<&str, Vec<&str>> = HashMap::new();
    for (id, base) in bases.as_object().unwrap().iter().filter(|(_, base)| base["release_state"] != "unreleased") {
        if let (Some(name), Some(id)) = (base["name"].as_str(), id.strip_prefix(PREFIX)) {
            ids.entry(name).or_default().push(id);
        }
    }

    // What trade has a name of its own for can be exchanged. The order is that of the English names.
    let mut goods: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for (i, language) in LANGUAGES.iter().enumerate() {
        for line in read(&Path::new(&folder).join(language).join("items.ndjson")).lines() {
            let item: Value = serde_json::from_str(line).unwrap();
            let (Some(tag), Some(english), Some(name)) = (item["tradeTag"].as_str(), item["refName"].as_str(), item["name"].as_str())
            else {
                continue;
            };
            let (_, names) = goods.entry(english.into()).or_insert_with(|| (tag.into(), Vec::new()));
            if names.len() == i {
                names.push(name.into());
            }
        }
    }
    let mut out = String::from(
        "# Written by examples/goods_data.rs from the data of Exiled Exchange 2 (MIT, see NOTICE.txt) and RePoE.\n\
         # The name on trade, the ids in the exchange without Metadata/Items/, then the name in every language.\n",
    );
    let mut missing = Vec::new();
    for (english, (tag, names)) in &goods {
        assert_eq!(names.len(), LANGUAGES.len(), "{english} is missing in one of the languages");
        match ids.get(english.as_str()) {
            Some(ids) => out += &format!("{tag}\t{}\t{}\n", ids.join(" "), names.join("\t")),
            None => missing.push(english.as_str()),
        }
    }
    std::fs::write("crates/item/src/goods.txt", &out).unwrap();
    println!("{} goods, {} KB; without an id: {}", goods.len() - missing.len(), out.len() / 1024, missing.join(", "));
}
