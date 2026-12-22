//! Reads the listings trade has found.

use super::{items, Listing};
use crate::item::{first_int, table, Limits, Measure, PROPS};
use serde_json::Value;

pub fn parse_listings(json: &Value) -> Vec<Listing> {
    items(&json["result"])
        .filter(|row| row["gone"] != true)
        .filter_map(|row| {
            let (listing, item) = (&row["listing"], &row["item"]);
            let price = &listing["price"]; // null when the listing is gone or has no price
            Some(Listing {
                seller: listing["account"]["name"].as_str().unwrap_or("?").to_string(),
                amount: price["amount"].as_f64()?,
                currency: price["currency"].as_str()?.to_string(),
                indexed: listing["indexed"].as_str().and_then(parse_iso),
                instant: !listing["fee"].is_null(),
                corrupted: item["corrupted"] == true,
                values: values_of(item),
            })
        })
        .collect()
}

/// What the item is compared by. Only tablets are told by their type: waystones have no other
/// properties to mix up with these.
fn values_of(item: &Value) -> Limits {
    if item["baseType"].as_str().and_then(table::type_named).is_some() {
        values_of_tablet(item)
    } else {
        values_of_waystone(item)
    }
}

fn values_of_waystone(item: &Value) -> Limits {
    let value = |prop: &Value| {
        let i = PROPS.iter().position(|p| prop["type"].as_i64() == Some(p.listing_type))?;
        Some((Measure::Property(i), prop["values"][0][0].as_str().and_then(first_int).unwrap_or(0)))
    };
    items(&item["properties"]).filter_map(value).collect()
}

fn values_of_tablet(item: &Value) -> Limits {
    let mut values = Limits::new();
    let text = |modifier: &Value| without_links(modifier["description"].as_str().unwrap_or_default());
    if let Some(uses) = items(&item["implicitMods"]).find_map(|m| text(m).lines().find_map(table::uses_in)) {
        values.push((Measure::Uses, uses));
    }
    for modifier in items(&item["explicitMods"]) {
        // `stat.explicit.stat_1210760818`
        let id = modifier["hash"].as_str().and_then(|hash| hash.rsplit_once('_')?.1.parse().ok()).unwrap_or(0);
        if let Some((stat, value)) = table::read_listed(id, &text(modifier)) {
            Measure::Modifier(stat).add_to(&mut values, value);
        }
    }
    values
}

/// `[ContainsBreach|Breaches] in Map have 4% reduced [Pack] Size` → `Breaches in Map have 4% reduced Pack Size`
fn without_links(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, link)) = rest.split_once('[') {
        let Some((link, after)) = link.split_once(']') else { break };
        result += before;
        result += link.rsplit_once('|').map_or(link, |(_, shown)| shown);
        rest = after;
    }
    result + rest
}

/// `2026-12-22T01:10:29Z` → Unix time.
fn parse_iso(s: &str) -> Option<i64> {
    let n = |range: std::ops::Range<usize>| s.get(range)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    // Days since 1970-01-01 (the days_from_civil algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn real_listings_are_parsed() {
        // A real trade2/fetch response with the seller names replaced.
        let json: Value = serde_json::from_str(include_str!("../../tests/listings.json")).unwrap();
        let listings = parse_listings(&json);
        assert_eq!(listings.len(), 10);
        // No Item Rarity, Pack Size 22, no Monster Rarity, Effectiveness 13, Drop Chance 60
        let values = |listing: &Listing| [0, 1, 2, 3, 4].map(|i| listing.value(Measure::Property(i)).unwrap_or(0));
        assert_eq!(values(&listings[0]), [0, 22, 0, 13, 60]);
        assert_eq!(values(&listings[1]), [27, 16, 36, 0, 100]);
        assert_eq!((listings[0].amount, listings[0].currency.as_str()), (3.0, "exalted"));
        assert_eq!(listings[0].indexed, Some(1_797_901_829));
        assert!(listings.iter().all(|l| l.instant));
    }

    #[test]
    fn real_listings_of_tablets_are_parsed() {
        // The same for a unique tablet and for rare ones.
        let json: Value = serde_json::from_str(include_str!("../../tests/tablet_listings.json")).unwrap();
        let listings = parse_listings(&json);
        let values = |n: usize| -> Vec<(&str, i32)> { listings[n].values.iter().map(|(m, value)| (m.label(), *value)).collect() };
        assert_eq!(listings.len(), 8);
        let besieged = [("Uses left", 5), ("Hive Waves", 2), ("Breach Pack Size", -4), ("Breach Time", 120), ("Breach Rare Monsters", 3)];
        assert_eq!(values(0), besieged);
        assert!(listings.iter().all(|l| l.value(Measure::Uses).is_some_and(|uses| (1..=10).contains(&uses))));
    }

    #[test]
    fn links_in_texts_are_removed() {
        assert_eq!(without_links("Unstable [ContainsBreach|Breaches] spawn 3 [Rare] Monsters"), "Unstable Breaches spawn 3 Rare Monsters");
        assert_eq!(without_links("a [broken link"), "a [broken link");
    }

    #[test]
    fn removed_and_unpriced_listings_are_skipped() {
        let sold = json!({"gone": true, "listing": {"price": {"amount": 1, "currency": "exalted"}, "account": {"name": "a"}}, "item": {}});
        let json = json!({"result": [null, {"listing": {"price": null, "account": {"name": "a"}}, "item": {}}, sold]});
        assert!(parse_listings(&json).is_empty());
    }
}
