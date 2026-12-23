//! Currency rates in Exalted Orbs, calculated from what players really exchanged.
//!
//! The source is the public hourly history of the in-game currency exchange. One hour is about
//! 3 MB of JSON, so it is read straight into the few fields that matter instead of a `Value` tree.

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::borrow::Cow;

const ID_PREFIX: &str = "Metadata/Items/Currency/Currency";

/// Currency name on trade → its id in the exchange, without the common prefix.
/// The first three are anchors: the others are calculated through them, in this order.
const CURRENCIES: [(&str, &str); 21] = [
    ("exalted", "AddModToRare"),
    ("divine", "ModValues"),
    ("chaos", "RerollRare"),
    ("greater-exalted-orb", "AddModToRare2"),
    ("perfect-exalted-orb", "AddModToRare3"),
    ("greater-chaos-orb", "RerollRare2"),
    ("perfect-chaos-orb", "RerollRare3"),
    ("regal", "UpgradeMagicToRare"),
    ("greater-regal-orb", "UpgradeMagicToRare2"),
    ("perfect-regal-orb", "UpgradeMagicToRare3"),
    ("alch", "UpgradeToRare"),
    ("vaal", "Corrupt"),
    ("annul", "RemoveMod"),
    ("chance", "UpgradeRandomly"),
    ("aug", "AddModToMagic"),
    ("greater-orb-of-augmentation", "AddModToMagic2"),
    ("perfect-orb-of-augmentation", "AddModToMagic3"),
    ("transmute", "UpgradeToMagic"),
    ("greater-orb-of-transmutation", "UpgradeToMagic2"),
    ("perfect-orb-of-transmutation", "UpgradeToMagic3"),
    ("mirror", "Duplicate"),
];
const ANCHORS: usize = 3;

/// The place of a currency in `CURRENCIES`. Most listings are priced in the very first ones.
fn index(currency: &str) -> Option<usize> {
    CURRENCIES.iter().position(|(name, _)| *name == currency)
}

/// How many Exalted Orbs one unit of each of `CURRENCIES` is worth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates([Option<f64>; CURRENCIES.len()]);

impl Default for Rates {
    /// Only the Exalted Orb itself: enough to compare listings priced in it.
    fn default() -> Self {
        let mut rates = [None; CURRENCIES.len()];
        rates[0] = Some(1.0);
        Self(rates)
    }
}

impl Rates {
    /// For tests and examples; panics when there is no such currency.
    pub fn fixed(values: &[(&str, f64)]) -> Self {
        let mut rates = Self::default();
        for (currency, rate) in values {
            rates.0[index(currency).expect(currency)] = Some(*rate);
        }
        rates
    }

    /// How many Exalted Orbs one unit is worth; `None` when the rate is unknown.
    pub fn get(&self, currency: &str) -> Option<f64> {
        self.0[index(currency)?]
    }

    /// Whether the currencies most listings use are known.
    pub fn is_complete(&self) -> bool {
        self.get("divine").is_some() && self.get("chaos").is_some()
    }

    /// Takes the rates that are still missing from an older hour.
    pub fn fill_from(&mut self, older: &Self) {
        for (rate, older) in self.0.iter_mut().zip(older.0) {
            *rate = rate.or(older);
        }
    }

    /// Rates of whatever was exchanged in the league during the hour.
    pub fn parse(json: &str, league: &str) -> Result<Self, serde_json::Error> {
        let feed: Feed = serde_json::from_str(json)?;
        // volume[a][b]: how much of `a` changed hands in the pair with `b`
        let mut volume = [[0.0; CURRENCIES.len()]; CURRENCIES.len()];
        for market in feed.markets.iter().filter(|m| m.league.0 == league) {
            let [first, second] = &market.volume_traded.0;
            if let (Some((a, a_volume)), Some((b, b_volume))) = (first, second) {
                volume[*a][*b] = *a_volume;
                volume[*b][*a] = *b_volume;
            }
        }

        let mut rates = Self::default();
        for i in 1..CURRENCIES.len() {
            // The pair with the largest volume gives the most exact rate.
            let best = (0..ANCHORS)
                .filter(|anchor| *anchor != i)
                .filter_map(|anchor| {
                    let given = volume[i][anchor];
                    let got = volume[anchor][i] * rates.0[anchor]?;
                    (given > 0.0 && got > 0.0).then_some((got, got / given))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            rates.0[i] = best.map(|(_, rate)| rate);
        }
        Ok(rates)
    }
}

#[derive(Deserialize)]
struct Feed<'a> {
    #[serde(borrow)]
    markets: Vec<Market<'a>>,
}

#[derive(Deserialize)]
struct Market<'a> {
    #[serde(borrow)]
    league: Text<'a>,
    volume_traded: Volumes,
}

/// Borrowed from the response whenever the string has no escapes.
#[derive(Deserialize)]
struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

/// The two sides of a market as (index in `CURRENCIES`, volume). A side that is not a known
/// currency is `None`: the exchange also trades gems, runes and much more.
struct Volumes([Option<(usize, f64)>; 2]);

impl<'de> Deserialize<'de> for Volumes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Sides;
        impl<'de> Visitor<'de> for Sides {
            type Value = Volumes;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("the volumes of a market")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Volumes, A::Error> {
                let mut sides = [None; 2];
                let mut i = 0;
                while let Some((id, volume)) = map.next_entry::<Text, f64>()? {
                    if let Some(side) = sides.get_mut(i) {
                        let short = id.0.strip_prefix(ID_PREFIX);
                        *side = short.and_then(|s| CURRENCIES.iter().position(|c| c.1 == s)).map(|c| (c, volume));
                    }
                    i += 1;
                }
                Ok(Volumes(sides))
            }
        }
        deserializer.deserialize_map(Sides)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn market(league: &str, a: &str, a_volume: f64, b: &str, b_volume: f64) -> serde_json::Value {
        let (a, b) = (format!("{ID_PREFIX}{a}"), format!("{ID_PREFIX}{b}"));
        json!({"league": league, "market_id": format!("{a}|{b}"), "market_pair": [a, b], "volume_traded": {a.clone(): a_volume, b.clone(): b_volume}})
    }

    #[test]
    fn rates_come_from_traded_volume() {
        let json = json!({"next_change_id": 1, "markets": [
            market("L", "ModValues", 10.0, "AddModToRare", 3000.0),
            market("L", "RerollRare", 100.0, "AddModToRare", 1100.0),
            market("L", "RerollRare", 2700.0, "ModValues", 100.0),
            market("L", "RerollRare3", 10.0, "ModValues", 30.0),
            market("L", "SomethingNew", 10.0, "ModValues", 30.0),
            market("Other", "Duplicate", 1.0, "ModValues", 30.0),
        ]})
        .to_string();
        let rates = Rates::parse(&json, "L").unwrap();
        assert_eq!(rates.get("divine"), Some(300.0));
        // More chaos goes through divine: 100 div * 300 / 2700.
        assert!((rates.get("chaos").unwrap() - 11.11).abs() < 0.01);
        assert_eq!(rates.get("perfect-chaos-orb"), Some(900.0));
        assert_eq!(rates.get("mirror"), None);
        assert!(rates.is_complete());
        assert_eq!(Rates::parse(&json, "another league").unwrap(), Rates::default());
        assert!(Rates::parse("<html>", "L").is_err());
    }

    #[test]
    fn quiet_hours_are_filled_from_older_ones() {
        let mut rates = Rates::fixed(&[("divine", 300.0)]);
        rates.fill_from(&Rates::fixed(&[("divine", 250.0), ("chaos", 10.0)]));
        assert_eq!((rates.get("divine"), rates.get("chaos")), (Some(300.0), Some(10.0)));
    }
}
