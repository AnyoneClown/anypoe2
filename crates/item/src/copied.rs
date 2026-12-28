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
    // Trade may tell what an item has got in another way in a list of its own, and in the game it stands with the others.
    let explicit = ["fracturedMods", "explicitMods", "desecratedMods"];
    for (keys, usual) in [(&["implicitMods"][..], "Implicit"), (&explicit, "Prefix")] {
        // Trade tells every line of a modifier on its own, and other modifiers may stand between them. The game writes them
        // under one header.
        let mut modifiers: Vec<(&str, String)> = Vec::new();
        for modifier in keys.iter().flat_map(|key| all(key)) {
            let Some(text) = modifier["description"].as_str().map(without_links) else { continue };
            let of = &modifier["mods"][0];
            let name = of["name"].as_str().unwrap_or_default();
            if let Some((_, lines)) = modifiers.iter_mut().find(|(known, _)| !name.is_empty() && *known == name) {
                *lines += &format!("\n{text}");
                continue;
            }
            let is_suffix = usual == "Prefix" && of["tier"].as_str().is_some_and(|tier| tier.starts_with('S'));
            let kind = if is_suffix { "Suffix" } else { usual };
            modifiers.push((name, format!("{{ {kind} Modifier \"{name}\" }}\n{text}")));
        }
        sections.push(modifiers.into_iter().map(|(_, lines)| lines).collect::<Vec<_>>().join("\n"));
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
    use serde_json::json;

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
        assert_eq!(first.mods, Some(4));
        assert_eq!(parse(&copied(&tablets[0]).unwrap()).unwrap().rarity, Rarity::Unique);
    }

    #[test]
    fn a_modifier_with_two_lines_is_counted_once() {
        let stones = rows(include_str!("../../trade/tests/listings.json"));
        let compass = stones.iter().find(|json| json["name"] == "Anguish Compass").unwrap();
        let text = copied(compass).unwrap();
        let item = parse(&text).unwrap();
        assert_eq!((item.mods, item.mod_lines.len(), item.target().eight_mods), (Some(6), 8, false));
        // Trade tells the second line of this one after three others.
        let both = "\"of the Unwavering\" }\nMonsters have 72% increased Ailment Threshold\nMonsters have 67% increased Stun Threshold\n";
        assert!(text.contains(both), "{text}");
    }

    /// Made up: nobody has seen such an answer about a waystone yet. What is worn is read from these lists too.
    #[test]
    fn a_modifier_in_a_list_of_its_own_is_there_too() {
        let modifier = |text: &str, name: &str, tier: &str| json!({"description": text, "mods": [{"name": name, "tier": tier}]});
        let explicit: Vec<Value> = (0..7).map(|n| modifier(&format!("Line {n}"), &format!("Name {n}"), "P1")).collect();
        let mut stone =
            json!({"rarity": "Rare", "name": "X", "typeLine": "Waystone (Tier 15)", "explicitMods": explicit, "corrupted": true});
        let before = copied(&stone).unwrap();
        for (key, kind) in [("desecratedMods", "Suffix"), ("fracturedMods", "Prefix")] {
            stone[key] = json!([modifier("Players are [Curse|Cursed] with Enfeeble", "of the Abyss", &kind[..1])]);
            let text = copied(&stone).unwrap();
            assert!(text.contains(&format!("{{ {kind} Modifier \"of the Abyss\" }}\nPlayers are Cursed with Enfeeble\n")), "{text}");
            let item = parse(&text).unwrap();
            assert_eq!((item.mods, item.mod_lines.len(), item.target().eight_mods), (Some(8), 8, true));
            stone[key] = json!([]);
        }
        assert_eq!(copied(&stone).unwrap(), before);
    }

    #[test]
    fn an_item_without_a_type_is_not_one() {
        assert_eq!(copied(&Value::Null), None);
    }
}
