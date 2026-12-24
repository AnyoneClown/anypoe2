//! What one player has for sale.

use super::items;
use super::listings::parse_iso;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Something for sale, with the price its owner asks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    /// What trade calls it. An item keeps it when its price changes.
    pub id: String,
    /// The item as the game would copy it.
    pub text: String,
    pub amount: f64,
    pub currency: String,
    /// Unix time when it was listed.
    pub listed_at: Option<i64>,
}

/// Finds everything of this kind that the player sells, whether they are in the game or not.
pub fn offers_of(account: &str, category: &str) -> Value {
    json!({
        "query": {
            "status": {"option": "any"},
            "stats": [{"type": "and", "filters": []}],
            "filters": {
                "type_filters": {"filters": {"category": {"option": category}}},
                "trade_filters": {"filters": {"account": {"input": account}}},
            },
        },
        "sort": {"price": "desc"},
    })
}

pub(super) fn parse_offers(json: &Value) -> Vec<Offer> {
    let offer = |row: &Value| {
        let (listing, price) = (&row["listing"], &row["listing"]["price"]);
        Some(Offer {
            id: row["id"].as_str()?.into(),
            text: item::copied(&row["item"])?,
            amount: price["amount"].as_f64()?,
            currency: price["currency"].as_str()?.into(),
            listed_at: listing["indexed"].as_str().and_then(parse_iso),
        })
    };
    items(&json["result"]).filter(|row| row["gone"] != true).filter_map(offer).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_are_read_with_their_items() {
        let json: Value = serde_json::from_str(include_str!("../tests/listings.json")).unwrap();
        let offers = parse_offers(&json);
        assert_eq!(offers.len(), 10);
        assert_eq!((offers[0].amount, offers[0].currency.as_str(), offers[0].listed_at), (3.0, "exalted", Some(1_797_901_829)));
        assert_eq!(item::parse(&offers[0].text).unwrap().name, "Terror Edge");
        assert!(offers.iter().all(|offer| offer.id.len() == 64));
    }

    #[test]
    fn what_is_gone_or_has_no_price_is_not_for_sale() {
        let item = json!({"typeLine": "Waystone (Tier 15)", "rarity": "Normal"});
        let price = json!({"amount": 1, "currency": "exalted"});
        let gone = json!({"id": "a", "gone": true, "listing": {"price": price}, "item": item});
        let unpriced = json!({"id": "b", "listing": {"price": null}, "item": item});
        assert!(parse_offers(&json!({"result": [null, gone, unpriced]})).is_empty());
    }
}
