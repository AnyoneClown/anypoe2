//! How the values of items are written to a file: `[["pack", 20], ["stat_57434274", 12]]`.

use item::{Limits, Measure};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub fn serialize<S: Serializer>(limits: &Limits, serializer: S) -> Result<S::Ok, S::Error> {
    limits.iter().map(|(measure, value)| (measure.key(), *value)).collect::<Vec<_>>().serialize(serializer)
}

/// What this version does not know any more is left out.
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Limits, D::Error> {
    let all: Vec<(String, i32)> = Deserialize::deserialize(deserializer)?;
    Ok(all.into_iter().filter_map(|(key, value)| Some((Measure::from_key(&key)?, value))).collect())
}
