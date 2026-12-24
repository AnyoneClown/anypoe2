//! An item found on trade as the text the game would copy for it. So whatever is for sale is read, priced and kept in
//! the same way as what the player copies.

use super::text::without_links;
use serde_json::Value;

/// `None` when it has no type.
pub fn copied(item: &Value) -> Option<String> {
    let text = |key: &str| item[key].as_str().filter(|text| !text.is_empty());
    let all = |key: &str| item[key].as_array().into_iter().flatten();
    let (rarity, line) = (text("rarity").unwrap_or("Normal"), text("typeLine").or(text("baseType"))?);
    // Trade leaves the class out, and nobody needs it.
    let plate: Vec<&str> = text("name").into_iter().chain([line]).collect();
    let mut sections = vec![format!("Rarity: {rarity}\n{}", plate.join("\n"))];

    let property = |property: &Value| {
        let value = property["values"][0][0].as_str()?;
        Some(format!("{}: {value}", without_links(property["name"].as_str()?)))
    };
    sections.push(all("properties").filter_map(property).collect::<Vec<_>>().join("\n"));
    sections.push(item["ilvl"].as_u64().map(|level| format!("Item Level: {level}")).unwrap_or_default());
    for (key, usual) in [("implicitMods", "Implicit"), ("explicitMods", "Prefix")] {
        let modifier = |modifier: &Value| {
            let text = without_links(modifier["description"].as_str()?);
            let of = &modifier["mods"][0];
            let is_suffix = usual == "Prefix" && of["tier"].as_str().is_some_and(|tier| tier.starts_with('S'));
            let kind = if is_suffix { "Suffix" } else { usual };
            Some(format!("{{ {kind} Modifier \"{}\" }}\n{text}", of["name"].as_str().unwrap_or_default()))
        };
        sections.push(all(key).filter_map(modifier).collect::<Vec<_>>().join("\n"));
    }
    if item["identified"] == false {
        sections.push("Unidentified".into());
    }
    if item["corrupted"] == true {
        sections.push("Corrupted".into());
    }
    sections.retain(|section| !section.is_empty());
    Some(sections.join("\n--------\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{listed, parse, Rarity};

    fn rows(json: &str) -> Vec<Value> {
        let json: Value = serde_json::from_str(json).unwrap();
        json["result"].as_array().unwrap().iter().map(|row| row["item"].clone()).collect()
    }

    #[test]
    fn what_is_for_sale_is_read_like_what_is_copied() {
        let stones = rows(include_str!("../../trade/tests/listings.json"));
        let tablets = rows(include_str!("../../trade/tests/tablet_listings.json"));
        for json in stones.iter().chain(&tablets) {
            let text = copied(json).unwrap();
            let item = parse(&text).unwrap_or_else(|| panic!("{text}"));
            let mut values = listed(json);
            // An item that is compared by nothing but its zeros has none of them on trade.
            let mut own = item.measures();
            own.retain(|(measure, value)| *value != 0 || !measure.is_property());
            values.sort_unstable();
            own.sort_unstable();
            assert_eq!(own, values, "{text}");
            assert_eq!(item.corrupted, json["corrupted"] == true);
        }
        let first = parse(&copied(&stones[0]).unwrap()).unwrap();
        assert_eq!((first.name.as_str(), first.rarity, first.waystone().unwrap().tier), ("Terror Edge", Rarity::Rare, 15));
        assert_eq!(first.mods, Some(5));
        assert_eq!(parse(&copied(&tablets[0]).unwrap()).unwrap().rarity, Rarity::Unique);
    }

    #[test]
    fn an_item_without_a_type_is_not_one() {
        assert_eq!(copied(&Value::Null), None);
    }
}
