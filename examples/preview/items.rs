//! The waystones and tablets in the pictures with their made-up prices, and how they get into the
//! list. They are written as the game copies them, so they are read like real ones.

use app::{Shared, Status};
use item::{Measure, Role, Values};
use pricing::testing::found;
use std::time::{Duration, Instant};
use trade::{unix_now, Listing, Offer, Rates};

const MODS: [&str; 6] = [
    "Monsters deal 28(25-30)% of Damage as Extra Cold",
    "Monsters have 412(400-450)% increased Critical Hit Chance",
    "Area is overrun by the Abyssal",
    "Players are periodically Cursed with Elemental Weakness",
    "Monsters are Armoured",
    "Players have 27(30-25)% less Recovery Rate of Life and Energy Shield",
];

/// These have the modifier that is marked as dangerous.
const DANGEROUS: [&str; 2] = ["Tranquil Progression", "Dire Expedition"];

fn stone(rarity: &str, name: &str, tier: i32, v: Values, extra: &str) -> String {
    let labels = ["Item Rarity", "Pack Size", "Monster Rarity", "Monster Effectiveness", "Waystone Drop Chance"];
    let props: String = labels.iter().zip(v).filter(|(_, v)| *v > 0).map(|(l, v)| format!("{l}: +{v}% (augmented)\n")).collect();
    let mods = match rarity {
        "Normal" => &MODS[..0],
        "Magic" => &MODS[..2],
        _ if DANGEROUS.contains(&name) => &MODS[..],
        _ => &MODS[..3],
    };
    let mods: String = mods.iter().map(|m| format!("{{ Prefix Modifier \"X\" (Tier: 1) }}\n{m}\n")).collect();
    let name =
        if rarity == "Magic" { format!("{name} Waystone (Tier {tier}) of Evasion") } else { format!("{name}\nWaystone (Tier {tier})") };
    format!("Item Class: Waystones\nRarity: {rarity}\n{name}\n--------\nRevives Available: 1\n{props}--------\nItem Level: 81\n--------\n{mods}{extra}")
}

type Prices = &'static [(f64, &'static str)];
type Example = (&'static str, &'static str, i32, Values, &'static str, Prices);

pub(super) const STONES: [Example; 9] = [
    ("Magic", "Fleeting", 12, [0, 11, 0, 0, 30], "", &[]),
    ("Rare", "Ancestral Progression", 15, [0, 22, 0, 13, 60], "", &[(3.0, "exalted"); 6]),
    ("Rare", "Dire Expedition", 15, [31, 9, 18, 0, 80], "", &[(1.0, "chaos"), (2.0, "chaos"), (25.0, "exalted")]),
    (
        "Rare",
        "Terror Edge with a Very Long Generated Name",
        16,
        [64, 31, 55, 22, 120],
        "--------\nCorrupted\n",
        &[(1.0, "divine"), (1.0, "divine"), (1.0, "divine"), (340.0, "exalted"), (2.0, "divine")],
    ),
    (
        "Rare",
        "Blasted Control",
        15,
        [17, 20, 32, 45, 90],
        "",
        &[(9.0, "chaos"), (10.0, "chaos"), (12.0, "chaos"), (18.0, "chaos"), (20.0, "chaos")],
    ),
    ("Rare", "Hollow Path", 14, [0, 14, 0, 0, 70], "", &[]),
    ("Rare", "Destiny Remnant", 15, [27, 16, 36, 0, 100], "--------\nCorrupted\n", &[]),
    ("Normal", "Waystone", 13, [0, 0, 0, 0, 0], "", &[(1.0, "alch"), (1.0, "exalted"), (1.0, "exalted"), (1.0, "exalted")]),
    (
        "Rare",
        "Tranquil Progression",
        15,
        [52, 29, 41, 26, 100],
        "--------\nCorrupted\n--------\nNote: ~b/o 20 chaos\n",
        &[
            (1.0, "chaos"),
            (1.0, "perfect-orb-of-transmutation"),
            (32.0, "chaos"),
            (35.0, "chaos"),
            (35.0, "chaos"),
            (38.0, "chaos"),
            (40.0, "chaos"),
            (1.5, "divine"),
            (2.0, "divine"),
            (3.0, "divine"),
            (6.0, "divine"),
        ],
    ),
];

/// Rarity, name, type, uses, modifiers, the rest of the text, prices.
type ExampleTablet = (&'static str, &'static str, &'static str, i32, &'static [&'static str], &'static str, Prices);

pub(super) const TABLETS: [ExampleTablet; 9] = [
    ("Normal", "", "Temple Tablet", 10, &[], "", &[(1.0, "exalted"); 5]),
    (
        "Magic",
        "Teeming Overseer Tablet of Hunting",
        "Overseer Tablet",
        10,
        &["Map has 36(30-40)% increased Magic Monsters", "Map Bosses are Hunted by Azmeri Spirits"],
        "",
        &[(2.0, "exalted"), (3.0, "exalted"), (3.0, "exalted"), (5.0, "exalted")],
    ),
    (
        "Unique",
        "Season of the Hunt",
        "Irradiated Tablet",
        5,
        &["Map Bosses are Hunted by Azmeri Spirits", "Map contains 3 additional Azmeri Spirits"],
        "",
        &[(3.0, "divine"), (3.0, "divine"), (4.0, "divine"), (4.0, "divine"), (5.0, "divine")],
    ),
    (
        "Rare",
        "Runic Monolith",
        "Expedition Tablet",
        8,
        &["30(25-35)% increased Quantity of Expedition Logbooks dropped by Runic Monsters in Map", "Expeditions in Map have 3 Remnants"],
        "",
        &[],
    ),
    (
        "Rare",
        "Tainted Writ",
        "Abyss Tablet",
        10,
        &["Abysses in Map spawn 25(20-30)% increased Monsters", "Map contains an additional Strongbox"],
        "",
        &[(40.0, "exalted"), (45.0, "exalted"), (45.0, "exalted"), (50.0, "exalted")],
    ),
    (
        "Rare",
        "Sacred Offering",
        "Ritual Tablet",
        3,
        &[
            "Rerolling Favours at Ritual Altars in Map costs 25(30-20)% reduced Tribute",
            "Deferring Favours at Ritual Altars in Map costs 25(30-20)% reduced Tribute",
        ],
        "--------\nCorrupted\n",
        &[(1.0, "chaos"), (4.0, "chaos"), (6.0, "chaos"), (15.0, "chaos")],
    ),
    (
        "Rare",
        "Planar Challenge",
        "Delirium Tablet",
        10,
        &["7(5-7)% increased Pack Size in Map", "Delirium Fog in Map dissipates 25(30-20)% slower"],
        "",
        &[(20.0, "exalted"), (22.0, "exalted"), (25.0, "exalted"), (25.0, "exalted")],
    ),
    (
        "Unique",
        "Visions of Paradise",
        "Ritual Tablet",
        5,
        &["Can Reroll Favours at Ritual Altars in your Maps twice as many times"],
        "",
        &[(1.0, "divine"); 5],
    ),
    (
        "Rare",
        "Otherworldly Passage",
        "Breach Tablet",
        7,
        &[
            "Monsters have 13(10-15)% increased Effectiveness",
            "Map has 36(30-40)% increased Magic Monsters",
            "45(30-60)% increased Quantity of Hiveblood found in Map",
            "52(30-60)% increased Quantity of Wombgifts found in Map",
        ],
        "--------\nNote: ~b/o 1 divine\n",
        &[
            (1.0, "exalted"),
            (230.0, "exalted"),
            (250.0, "exalted"),
            (260.0, "exalted"),
            (1.0, "divine"),
            (1.0, "divine"),
            (30.0, "chaos"),
            (1.5, "divine"),
            (2.0, "divine"),
        ],
    ),
];

fn tablet((rarity, name, base, uses, mods, extra, _): ExampleTablet) -> String {
    let mods: String = mods.iter().map(|m| format!("{{ Prefix Modifier \"X\" (Tier: 1) }}\n{m}\n")).collect();
    let name = if matches!(rarity, "Normal" | "Magic") { [name, base][name.is_empty() as usize].into() } else { format!("{name}\n{base}") };
    format!("Item Class: Tablet\nRarity: {rarity}\n{name}\n--------\nItem Level: 81\n--------\n{{ Implicit Modifier }}\nAdds something to a Map\n{uses} uses remaining\n--------\n{mods}{extra}")
}

/// Adds an item. Most of its listings are worse than it if `weaker`, and none of them otherwise.
fn add(shared: &Shared, rates: &Rates, text: &str, prices: Prices, weaker: bool) {
    let mut state = shared.lock();
    let settings = state.settings.clone();
    assert!(state.add(text), "{text}");
    let entry = &mut state.entries[0];
    let missing = (weaker && entry.item.mod_lines.len() == 4) as usize;
    let measures = entry.item.measures();
    let value = |i: usize, (measure, value): &(Measure, i32)| {
        let i = i as i32;
        let near = match measure {
            _ if *value == 0 || measure.is_flag() => *value,
            Measure::Property(_) if weaker => value * 9 / 10 + i,
            Measure::Property(_) => value + i * 3,
            Measure::Uses => (value + i % 4).min(10),
            // No waystone or tablet has these.
            Measure::Points => *value,
            Measure::Trait(_) | Measure::Far(_) | Measure::Present(_) => *value,
            Measure::Modifier(_) => {
                let by = (i % 3 - weaker as i32) * (value.abs() / 10).min(3);
                if measure.is_within(value + 1, *value) {
                    value + by
                } else {
                    value - by
                }
            }
        };
        (*measure, near)
    };
    let listing = |(i, (amount, currency)): (usize, &(f64, &str))| Listing {
        seller: format!("Seller#{:04}", 1000 + i * 77),
        amount: *amount,
        currency: currency.to_string(),
        indexed: Some(unix_now() - 700 * (i as i64 * i as i64 * 6 + 1)),
        instant: i % 3 != 2,
        corrupted: i % 2 == 0,
        // Some of them lack what only adds to the price.
        values: measures
            .iter()
            .filter(|(measure, _)| missing == 0 || i % 3 != 1 || entry.item.role(*measure) == Role::Key)
            .map(|own| value(i, own))
            .collect(),
        ..Listing::default()
    };
    let (mut result, conditions) = found(&entry.item, prices.iter().enumerate().map(listing), rates, &settings, weaker as usize);
    result.total = Some(462);
    entry.set_result(result, conditions, &settings);
    entry.status = Status::Done;
}

pub(super) fn fill(shared: &Shared, rates: &Rates, stones: &[Example], tablets: &[ExampleTablet], weaker: bool) {
    for (rarity, name, tier, values, extra, prices) in stones {
        add(shared, rates, &stone(rarity, name, *tier, *values, extra), prices, weaker);
        let entry = &mut shared.lock().entries[0];
        match *name {
            "Hollow Path" => (entry.status, entry.result) = (Status::Failed("trade answered 503".into()), None),
            "Destiny Remnant" => (entry.status, entry.result) = (Status::Pending, None),
            _ => {}
        }
    }
    for example in tablets {
        add(shared, rates, &tablet(*example), example.6, weaker || example.4.len() == 4);
    }
    let mut state = shared.lock();
    state.waiting_until = Some(Instant::now() + Duration::from_secs(154));
}

/// Everything from the lists above is for sale. Two of the wares are gone at the next check.
pub(super) fn fill_shop(shared: &Shared, rates: &Rates) {
    let stones = STONES.iter().map(|s| (stone(s.0, s.1, s.2, s.3, s.4), s.5));
    let examples: Vec<(String, Prices)> = stones.chain(TABLETS.iter().map(|t| (tablet(*t), t.6))).collect();
    let mut state = shared.lock();
    let settings = state.settings.clone();
    let now = unix_now();
    // Some of them ask for much more or less than the others.
    let asked = [(3.0, "exalted"), (12.0, "chaos"), (1.0, "divine"), (25.0, "exalted"), (2.5, "divine")];
    let offers: Vec<Offer> = examples
        .iter()
        .zip(asked.iter().cycle())
        .enumerate()
        .map(|(i, ((text, _), (amount, currency)))| Offer {
            id: i.to_string(),
            text: text.clone(),
            amount: *amount,
            currency: currency.to_string(),
            listed_at: Some(now - 3600 * (i as i64 * 11 + 1)),
            spot: None,
        })
        .collect();
    state.show_shop(offers.clone(), now - 7000);
    state.show_shop(offers[2..].to_vec(), now - 300);
    for ware in &mut state.shop.wares {
        let prices = examples.iter().find(|(text, _)| *text == ware.offer.text).map_or(&[][..], |(_, prices)| prices);
        let measures = ware.entry.item.measures();
        let listing = |(i, (amount, currency)): (usize, &(f64, &str))| Listing {
            seller: format!("Seller#{:04}", 1000 + i),
            amount: *amount,
            currency: currency.to_string(),
            indexed: Some(now - 700),
            instant: true,
            corrupted: false,
            values: measures.clone(),
            ..Listing::default()
        };
        let (result, conditions) = found(&ware.entry.item, prices.iter().enumerate().map(listing), rates, &settings, 0);
        ware.entry.set_result(result, conditions, &settings);
        ware.entry.status = Status::Done;
    }
}
