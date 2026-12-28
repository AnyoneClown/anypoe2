//! What a listing tells about its item, in the order of the trade site: the player looks at it before buying or pricing.

use super::super::text::without_links;
use super::{array, digits, whole};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What stands out in a line, and why.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ink {
    #[default]
    Plain,
    /// Its modifiers have made this number better.
    Better,
    Fractured,
    Desecrated,
    /// From a rune, or an enchantment.
    Added,
    /// Nobody can change the item any more.
    Bad,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub text: String,
    /// How good the modifier is: `P1` is the best prefix. Empty where trade does not tell.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tier: String,
    #[serde(default)]
    pub ink: Ink,
}

/// The item of a listing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// The name of a rare or a unique item, and the type.
    pub names: Vec<String>,
    /// As trade writes it: `Rare`.
    pub rarity: String,
    /// The numbers, the level, the modifiers of every kind. None of them is empty.
    pub sections: Vec<Vec<Told>>,
}

/// The numbers trade works out itself for an item that has all of its quality. The key, the label and what tells whether a
/// modifier has made it better.
const WORKED_OUT: [(&str, &str); 7] = [
    ("dps", "Total DPS"),
    ("pdps", "Physical DPS"),
    ("edps", "Elemental DPS"),
    ("ar", "Armour"),
    ("ev", "Evasion Rating"),
    ("es", "Energy Shield"),
    ("ward", "Runic Ward"),
];
/// Those of its properties that the numbers above stand for, by their numbers on trade.
const REPLACED: [u64; 6] = [9, 10, 16, 17, 18, 54];

impl Look {
    pub(in super::super) fn of(item: &Value) -> Self {
        let text = |key: &str| item[key].as_str().filter(|text| !text.is_empty()).map(String::from);
        let sections = [
            numbers(item),
            level(item),
            modifiers(item, "enchantMods", Ink::Added),
            modifiers(item, "runeMods", Ink::Added),
            array(&item["grantedSkills"]).filter_map(property).collect(),
            modifiers(item, "implicitMods", Ink::Plain),
            [
                modifiers(item, "fracturedMods", Ink::Fractured),
                modifiers(item, "explicitMods", Ink::Plain),
                modifiers(item, "mutatedMods", Ink::Plain),
                modifiers(item, "craftedMods", Ink::Plain),
                modifiers(item, "desecratedMods", Ink::Desecrated),
                unrevealed(item),
            ]
            .concat(),
            modifiers(item, "pseudoMods", Ink::Plain),
            tags(item),
        ];
        Self {
            names: text("name").into_iter().chain(text("typeLine").or(text("baseType"))).collect(),
            rarity: text("rarity").unwrap_or_default(),
            sections: sections.into_iter().filter(|section| !section.is_empty()).collect(),
        }
    }
}

fn told(text: String, ink: Ink) -> Told {
    Told { text, tier: String::new(), ink }
}

/// `Critical Hit Chance: 5.00%`
fn property(property: &Value) -> Option<Told> {
    let name = without_links(property["name"].as_str()?);
    let value = &property["values"][0];
    let ink = if value[1] == 1 { Ink::Better } else { Ink::Plain };
    Some(match value[0].as_str() {
        Some(value) => told(format!("{name}: {}", without_links(value)), ink),
        None => told(name, ink),
    })
}

fn numbers(item: &Value) -> Vec<Told> {
    let extended = &item["extended"];
    let worked_out = |(key, label): &(&str, &str)| {
        let value = whole((extended[key].as_f64()? * 100.0).round() as i32);
        let is_better = extended[format!("{key}_aug")] == true;
        (value > 0).then(|| told(format!("{label}: {}", digits(value)), if is_better { Ink::Better } else { Ink::Plain }))
    };
    let mut all: Vec<Told> = WORKED_OUT.iter().filter_map(worked_out).collect();
    // An answer without them still has the numbers of the item itself.
    let is_replaced = |property: &&Value| !all.is_empty() && property["type"].as_u64().is_some_and(|kind| REPLACED.contains(&kind));
    let rest: Vec<Told> = array(&item["properties"]).filter(|property| !is_replaced(property)).filter_map(property).collect();
    // What it is comes first, as in the game.
    let kind = rest.iter().take_while(|told| !told.text.contains(": ")).count();
    all.splice(0..0, rest[..kind].iter().cloned());
    all.extend(rest[kind..].iter().cloned());
    all
}

fn level(item: &Value) -> Vec<Told> {
    let level = item["ilvl"].as_u64().filter(|level| *level > 0).map(|level| format!("Item Level: {level}"));
    let needed: Vec<String> = array(&item["requirements"])
        .filter_map(|needed| {
            let (name, value) = (without_links(needed["name"].as_str()?), needed["values"][0][0].as_str()?);
            Some(if name == "Level" { format!("{name} {value}") } else { format!("{value} {name}") })
        })
        .collect();
    let needed = (!needed.is_empty()).then(|| format!("Requires {}", needed.join(", ")));
    level.into_iter().chain(needed).map(|text| told(text, Ink::Plain)).collect()
}

/// Trade tells them with what it knows about each, or only in words.
fn modifiers(item: &Value, key: &str, ink: Ink) -> Vec<Told> {
    let modifier = |modifier: &Value| {
        let text = modifier["description"].as_str().or(modifier.as_str())?;
        let tiers: Vec<&str> = array(&modifier["mods"]).filter_map(|of| of["tier"].as_str()).filter(|tier| !tier.is_empty()).collect();
        let ink = match () {
            _ if modifier["flags"]["fractured"] == true => Ink::Fractured,
            _ if modifier["flags"]["desecrated"] == true => Ink::Desecrated,
            _ => ink,
        };
        Some(Told { text: without_links(text).replace('\n', " "), tier: tiers.join(" + "), ink })
    };
    array(&item[key]).filter_map(modifier).collect()
}

/// Those that nobody has seen yet. Trade tells them as `Prefix01` and `Suffix02`.
fn unrevealed(item: &Value) -> Vec<Told> {
    let kind = |modifier: &Value| {
        let name = modifier["description"].as_str().or(modifier.as_str())?;
        let kind = if name.starts_with("Prefix") { "Unrevealed Prefix" } else { "Unrevealed Suffix" };
        Some(told(kind.into(), Ink::Desecrated))
    };
    array(&item["veiledMods"]).filter_map(kind).collect()
}

fn tags(item: &Value) -> Vec<Told> {
    let is = |key: &str| item[key] == true;
    let corrupted = if is("doubleCorrupted") { Some("Twice Corrupted") } else { is("corrupted").then_some("Corrupted") };
    let tier = item["unidentifiedTier"].as_u64().filter(|tier| *tier > 0);
    let unidentified = tier.map_or("Unidentified".to_string(), |tier| format!("Unidentified (Tier {tier})"));
    let unidentified = (item["identified"] == false).then_some(unidentified);
    let others = [is("duplicated").then_some("Mirrored"), is("sanctified").then_some("Sanctified")];
    let bad = unidentified.into_iter().chain(corrupted.map(String::from)).map(|text| told(text, Ink::Bad));
    bad.chain(others.into_iter().flatten().map(|text| told(text.into(), Ink::Better))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_nobody_has_seen_yet_is_told_too() {
        let item = json!({
            "rarity": "Rare", "typeLine": "Divine Crown", "ilvl": 80, "identified": false, "unidentifiedTier": 4,
            "properties": [{"name": "[RunicWard|Runic Ward]", "values": [["108", 1]], "type": 54}],
            "extended": {"ward": 130}, "veiledMods": ["Suffix01"], "pseudoMods": ["+40% total Resistance"],
        });
        let sections = Look::of(&item).sections;
        let texts: Vec<&str> = sections.iter().flatten().map(|told| told.text.as_str()).collect();
        let all = ["Runic Ward: 130", "Item Level: 80", "Unrevealed Suffix", "+40% total Resistance", "Unidentified (Tier 4)"];
        assert_eq!(texts, all);
    }

    #[test]
    fn a_listing_tells_everything_about_its_item() {
        let modifier = |text: &str, tier: &str, flag: &str| json!({"description": text, "flags": {flag: true}, "mods": [{"tier": tier}]});
        let item = json!({
            "name": "Vengeance Core", "typeLine": "Trarthan Cannon", "rarity": "Rare", "ilvl": 82, "corrupted": true, "duplicated": true,
            "properties": [
                {"name": "[Crossbow]", "values": [], "type": 109},
                {"name": "[Quality]", "values": [["+20%", 1]], "type": 6},
                {"name": "[Physical] Damage", "values": [["95-219", 1]], "type": 9},
                {"name": "Attacks per Second", "values": [["1.40", 0]], "type": 13},
            ],
            "requirements": [{"name": "Level", "values": [["65", 0]]}, {"name": "[Strength|Str]", "values": [["74", 1]]}],
            "extended": {"dps": 516.6, "pdps": 219.8, "edps": 296.8, "pdps_aug": true},
            "enchantMods": ["+6% to [CriticalDamageBonus|Critical Damage Bonus]"],
            "explicitMods": [modifier("Adds 111 to 169 [Fire|Fire] Damage", "P2", "fractured"), modifier("+47 to [Accuracy|Accuracy] Rating", "S1", "x")],
        });
        let look = Look::of(&item);
        assert_eq!((look.names.join(", "), look.rarity.as_str()), ("Vengeance Core, Trarthan Cannon".into(), "Rare"));
        let texts: Vec<Vec<&str>> = look.sections.iter().map(|all| all.iter().map(|told| told.text.as_str()).collect()).collect();
        assert_eq!(
            texts[0],
            ["Crossbow", "Total DPS: 516", "Physical DPS: 219", "Elemental DPS: 296", "Quality: +20%", "Attacks per Second: 1.40"]
        );
        assert_eq!(texts[1], ["Item Level: 82", "Requires Level 65, 74 Str"]);
        assert_eq!((texts[2][0], texts[4].as_slice()), ("+6% to Critical Damage Bonus", &["Corrupted", "Mirrored"][..]));
        let fire = &look.sections[3][0];
        assert_eq!((fire.text.as_str(), fire.tier.as_str(), fire.ink), ("Adds 111 to 169 Fire Damage", "P2", Ink::Fractured));
        assert_eq!((look.sections[0][2].ink, look.sections[0][1].ink), (Ink::Better, Ink::Plain));
        // Whatever is missing leaves nothing empty behind.
        let bare =
            Look::of(&json!({"typeLine": "Ruby Ring", "properties": [{"name": "[Physical] Damage", "values": [["5-9", 0]], "type": 9}]}));
        assert_eq!((bare.names.len(), bare.sections.len(), bare.sections[0][0].text.as_str()), (1, 1, "Physical Damage: 5-9"));
    }
}
