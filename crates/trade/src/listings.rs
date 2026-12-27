//! Reads the listings trade has found.

use super::{items, Listing, Presence};
use item::{listed, look_of};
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
                values: listed(item),
                look: look_of(item).map(Box::new),
                presence: presence(&listing["account"]["online"]),
                in_demand: listing["in_demand"] == true,
                of_tab: item["note"].is_null(),
                gem_sockets: gem_sockets(item),
            })
        })
        .collect()
}

/// Of a granted skill trade tells them with the gem in the item.
fn gem_sockets(item: &Value) -> u8 {
    let count = |item: &Value| item["gemSockets"].as_array().map(Vec::len).filter(|count| *count > 0);
    let inside = || items(&item["socketedItems"]).filter_map(count).min();
    count(item).or_else(inside).unwrap_or(0) as u8
}

fn presence(online: &Value) -> Presence {
    match online {
        Value::Null => Presence::Offline,
        online if online["status"] == "afk" => Presence::Away,
        _ => Presence::Online,
    }
}

/// `2026-12-22T01:10:29Z` → Unix time.
pub(super) fn parse_iso(s: &str) -> Option<i64> {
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
    use item::Measure;
    use serde_json::json;

    #[test]
    fn real_listings_are_parsed() {
        // A real trade2/fetch response with the seller names replaced.
        let json: Value = serde_json::from_str(include_str!("../tests/listings.json")).unwrap();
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
        let json: Value = serde_json::from_str(include_str!("../tests/tablet_listings.json")).unwrap();
        let listings = parse_listings(&json);
        let values = |n: usize| -> Vec<(&str, i32)> { listings[n].values.iter().map(|(m, value)| (m.label(), *value)).collect() };
        assert_eq!(listings.len(), 8);
        let besieged = [("Uses left", 5), ("Hive Waves", 2), ("Breach Pack Size", -4), ("Breach Time", 120), ("Breach Rare Monsters", 3)];
        assert_eq!(values(0), besieged);
        assert!(listings.iter().all(|l| l.value(Measure::Uses).is_some_and(|uses| (1..=10).contains(&uses))));
    }

    #[test]
    fn removed_and_unpriced_listings_are_skipped() {
        let sold = json!({"gone": true, "listing": {"price": {"amount": 1, "currency": "exalted"}, "account": {"name": "a"}}, "item": {}});
        let json = json!({"result": [null, {"listing": {"price": null, "account": {"name": "a"}}, "item": {}}, sold]});
        assert!(parse_listings(&json).is_empty());
    }
}
