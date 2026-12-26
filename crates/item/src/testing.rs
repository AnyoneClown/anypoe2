//! Items for the tests of every crate.

use crate::{table, Item, Kind, Limits, Measure, ModLine, Rarity, Tablet, Values, Waystone};

/// What matters on a Breach Tablet: two that are the key together, and two extras.
pub const MODS: [&str; 4] = [
    "50% increased Quantity of Hiveblood found in Map",
    "40% increased Quantity of Wombgifts found in Map",
    "20% increased Effectiveness of Rare Breach Monsters in Map",
    "10% increased Rarity of Items found in Map",
];

/// Nobody pays for these on a Breach Tablet. They are written in every way a modifier can be.
pub const IDLE_MODS: [&str; 4] = [
    "7% increased Pack Size in Map",
    "Map contains 2 additional Shrines",
    "Rerolling Favours at Ritual Altars in Map costs 25% reduced Tribute",
    "Runic Monsters in your Maps are Duplicated",
];

/// A rare waystone with this name, as the game copies it.
pub fn text(name: &str) -> String {
    format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nPack Size: +20%\n")
}

pub fn properties(values: Values) -> Limits {
    values.into_iter().enumerate().map(|(i, value)| (Measure::Property(i), value)).collect()
}

pub fn item(kind: Kind) -> Item {
    Item {
        identity: String::new(),
        name: "X".into(),
        rarity: Rarity::Rare,
        corrupted: false,
        unidentified: false,
        mods: Some(6),
        mod_lines: Vec::new(),
        note: None,
        kind,
    }
}

pub fn stone(values: Values) -> Item {
    item(Kind::Waystone(Waystone { tier: 15, revives: None, values }))
}

/// A rare Breach Tablet with these modifiers.
pub fn tablet(uses: i32, mods: &[&str]) -> Item {
    let base = table::type_named("Breach Tablet").unwrap();
    let line = |text: &&str| ModLine { text: text.to_string(), template: String::new(), stat: table::read(text) };
    let kind = Kind::Tablet(Tablet { base, title: base.name(), unique: None, uses: Some(uses) });
    Item { mod_lines: mods.iter().map(line).collect(), ..item(kind) }
}

/// Rare boots as the game copies them: two resistances, and a modifier that trade does not know.
pub const BOOTS: &str = "Item Class: Boots\nRarity: Rare\nDoom Track\nFortress Sabatons\n--------\nQuality: +20% (augmented)\nArmour: 418 (augmented)\n--------\nItem Level: 81\n--------\n{ Prefix Modifier \"Hellion's\" (Tier: 2) }\n30% increased Movement Speed\n{ Prefix Modifier \"Fecund\" (Tier: 3) }\n+124(120-134) to maximum Life\n{ Suffix Modifier \"of the Magma\" (Tier: 2) }\n+38(36-40)% to Fire Resistance\n{ Suffix Modifier \"of the Polar Bear\" (Tier: 3) }\n+33(31-35)% to Cold Resistance\n{ Suffix Modifier \"of Novelty\" (Tier: 1) }\nSomething that was added to the game yesterday\n";
