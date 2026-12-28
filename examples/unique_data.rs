//! Writes `crates/item/src/gear/uniques.txt`: the unique items with their types, their pictures and their names in every
//! language of the client. Run it again when a new league adds some:
//!
//! `cargo run --example unique_data -- <Exiled-Exchange-2>/renderer/public/data <items> <uniques.json>`
//!
//! `items` is a folder with https://www.pathofexile.com/api/trade2/data/items under the name `en.json`. The names that are
//! too new for Exiled Exchange 2 come from the same list on the sites in other languages, such as
//! https://ru.pathofexile.com, if it is there under the name that the folder of Exiled Exchange 2 has: `ru.json`.
//! `uniques.json` is `uniques.min.json` of RePoE, https://repoe-fork.github.io/poe2.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::path::Path;

/// English comes first: trade knows only that.
const LANGUAGES: [&str; 10] = ["en", "ru", "ko", "cmn-Hant", "de", "es", "fr", "ja", "pt", "th"];
/// Exiled Exchange 2 still has the older names of these, and trade knows only the newer ones.
const RENAMED: [(&str, &str); 3] =
    [("Brynabas", "Byrnabas"), ("Splinter of Loratta", "Splinter of Lorrata"), ("The Immortan", "The Road Warrior")];
/// It is on trade without being an item.
const NOTHING: &str = "INCOMPLETE";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn json(path: &Path) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn lines(path: &Path) -> Vec<Value> {
    read(path).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// The names and the types of the unique items in a list of trade, in its order. Tablets have a table of their own.
fn on_trade(list: &Value) -> Vec<(String, String)> {
    let groups = list["result"].as_array().unwrap().iter().filter(|group| group["id"] != "map");
    let entries = groups.flat_map(|group| group["entries"].as_array().unwrap()).filter(|entry| entry["flags"]["unique"] == true);
    entries.filter_map(|entry| Some((entry["name"].as_str()?.into(), entry["type"].as_str()?.into()))).collect()
}

/// Every name once, if it is wanted.
fn names_in(all: &[(String, String)], is_wanted: impl Fn(&str) -> bool) -> Vec<String> {
    let mut seen = BTreeSet::from([NOTHING]);
    all.iter().map(|(name, _)| name.as_str()).filter(|name| is_wanted(name) && seen.insert(name)).map(String::from).collect()
}

/// The numbers trade has for this modifier.
fn numbers(stats: &[Value], text: &str) -> BTreeSet<String> {
    let variants = stats.iter().flat_map(|stat| stat["stats"].as_array().map_or(vec![stat], |all| all.iter().collect()));
    let ids = variants
        .filter(|stat| stat["ref"].as_str().is_some_and(|known| known.eq_ignore_ascii_case(text)))
        .flat_map(|stat| stat["trade"]["ids"].as_object().into_iter().flatten());
    let ids = ids.flat_map(|(_, ids)| ids.as_array().into_iter().flatten().filter_map(Value::as_str));
    ids.filter_map(|id| id.rsplit_once('_')).map(|(_, number)| number.to_string()).collect()
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [data, items, pictures] = arguments.as_slice() else { panic!("two folders and a file are needed") };
    let (data, items) = (Path::new(data), Path::new(items));

    let trade = on_trade(&json(&items.join("en.json")));
    let mut types: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, kind) in trade.iter().filter(|(name, _)| name != NOTHING) {
        let all = types.entry(name).or_default();
        if !all.contains(&kind.as_str()) {
            all.push(kind);
        }
    }

    // What Exiled Exchange 2 knows: the English name, and the one in each language.
    let known = LANGUAGES.map(|language| -> HashMap<String, String> {
        let all = lines(&data.join(language).join("items.ndjson")).into_iter().filter(|item| item["namespace"] == "UNIQUE");
        let newer = |name: &str| RENAMED.iter().find(|(old, _)| *old == name).map_or(name, |(_, new)| new).to_string();
        all.filter_map(|item| Some((newer(item["refName"].as_str()?), item["name"].as_str()?.to_string()))).collect()
    });
    let mut names: Vec<HashMap<String, String>> = known.to_vec();
    for (language, names) in LANGUAGES.iter().zip(&mut names).skip(1) {
        let path = items.join(format!("{language}.json"));
        if !path.exists() {
            continue;
        }
        // The list has the same order in every language, so the names that are left over belong together.
        let own = on_trade(&json(&path));
        let is_there = |name: &str| own.iter().any(|(other, _)| other == name);
        let is_missing = |name: &str| names.get(name).is_none_or(|other| other == name && !is_there(name));
        let missing = names_in(&trade, is_missing);
        let known: BTreeSet<&str> = names.values().map(String::as_str).collect();
        let others = names_in(&own, |name| !known.contains(name));
        if others.len() == missing.len() {
            println!("{language}: {} new names", others.len());
            names.extend(missing.into_iter().zip(others));
        } else {
            println!("{language}: nobody can tell which of {} is which of {}", missing.join(", "), others.join(", "));
        }
    }

    let mut fixed: HashMap<String, BTreeSet<String>> = HashMap::new();
    let stats = lines(&data.join("en").join("stats.ndjson"));
    for item in lines(&data.join("en").join("items.ndjson")) {
        if let (Some(name), Some(texts)) = (item["refName"].as_str(), item["unique"]["fixedStats"].as_array()) {
            fixed.entry(name.into()).or_default().extend(texts.iter().flat_map(|text| numbers(&stats, text.as_str().unwrap())));
        }
    }
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for item in json(Path::new(pictures)).as_object().unwrap().values() {
        let file = item["visual_identity"]["dds_file"].as_str().and_then(|path| path.strip_prefix("Art/2DItems/")?.strip_suffix(".dds"));
        let (Some(name), Some(file)) = (item["name"].as_str(), file) else { continue };
        // Of several pictures always the same one, whatever the order of the file is.
        let first = files.entry(name.into()).or_insert_with(|| file.into());
        if file < first.as_str() {
            *first = file.into();
        }
    }

    let mut out = String::from(
        "# Written by examples/unique_data.rs from the data of Exiled Exchange 2 (MIT, see NOTICE.txt), RePoE and trade.\n\
         # The types, the picture if there is one, the numbers on trade of what every one of them has or = if that is all of it, and\n\
         # the name in every language if it is known.\n",
    );
    for (name, types) in &types {
        let picture = files.get(*name).map_or("", String::as_str);
        let numbers = fixed.get(*name).map_or("=".to_string(), |all| all.iter().cloned().collect::<Vec<_>>().join(" "));
        let others = names[1..].iter().map(|names| names.get(*name).filter(|other| other != name).map_or("", String::as_str));
        writeln!(out, "{}\t{picture}\t{numbers}\t{name}\t{}", types.join("|"), others.collect::<Vec<_>>().join("\t")).unwrap();
    }
    std::fs::write("crates/item/src/gear/uniques.txt", &out).unwrap();
    println!("{} unique items, {} KB", types.len(), out.len() / 1024);
}
