//! Things to wear and to hold in the pictures: some wait for the choice of the player, and one was searched for.

use app::{Shared, Status};
use item::gear::Source;
use item::{Limits, Measure};
use pricing::{usual_limit, Conditions, Found, PriceResult};
use std::sync::Arc;
use trade::{unix_now, Listing, Rates};

const CROSSBOW: &str = "Item Class: Crossbows\nRarity: Rare\nDragon Core\nSiege Crossbow\n--------\nQuality: +29% (augmented)\nPhysical Damage: 414-1,043 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 2.07 (augmented)\nReload Time: 0.60 (augmented)\n--------\nSockets: S S\n--------\nItem Level: 82\n--------\n36% increased Physical Damage (rune)\n--------\n{ Implicit Modifier }\nGrenade Skills Fire an additional Projectile\n--------\n{ Prefix Modifier \"Merciless\" (Tier: 1) }\n173(170-179)% increased Physical Damage\n{ Prefix Modifier \"Dictator's\" (Tier: 1) }\n78(75-79)% increased Physical Damage\n+175(175-200) to Accuracy Rating\n{ Desecrated Prefix Modifier \"Flaring\" (Tier: 1) }\nAdds 54(37-55) to 94(63-94) Physical Damage\n{ Fractured Suffix Modifier \"of Infamy\" (Tier: 1) }\n25(23-25)% increased Attack Speed\n{ Suffix Modifier \"of the Sniper\" (Tier: 1) }\n+7 to Level of all Projectile Skills\n{ Suffix Modifier \"of Bursting\" (Tier: 1) }\nLoads 2 additional bolts\n--------\nFractured Item\n";

const BOOTS: &str = "Item Class: Boots\nRarity: Rare\nDoom Track\nFortress Sabatons\n--------\nQuality: +20% (augmented)\nArmour: 418 (augmented)\nEvasion Rating: 381 (augmented)\n--------\nSockets: S\n--------\nItem Level: 81\n--------\n{ Prefix Modifier \"Hellion's\" (Tier: 2) }\n30% increased Movement Speed\n{ Prefix Modifier \"Fecund\" (Tier: 3) }\n+124(120-134) to maximum Life\n{ Suffix Modifier \"of the Magma\" (Tier: 2) }\n+38(36-40)% to Fire Resistance\n{ Suffix Modifier \"of the Polar Bear\" (Tier: 3) }\n+33(31-35)% to Cold Resistance\n{ Suffix Modifier \"of Plunder\" (Tier: 1) }\n15(15-18)% increased Rarity of Items found\n{ Suffix Modifier \"of Novelty\" (Tier: 1) }\nSomething that was added to the game yesterday\n";

const AMULET: &str = "Item Class: Amulets\nRarity: Rare\nBrood Locket\nGold Amulet\n--------\nItem Level: 81\n--------\nAllocates Cooked (enchant)\n--------\n{ Implicit Modifier }\n18(12-20)% increased Rarity of Items found\n--------\n{ Prefix Modifier \"Lady's\" (Tier: 5) }\n+30(30-33) to Spirit\n{ Prefix Modifier \"Gentian\" (Tier: 6) }\n+90(90-104) to maximum Mana\n{ Prefix Modifier \"Incanter's\" (Tier: 1) }\n29(27-30)% increased Spell Damage\n{ Suffix Modifier \"of the Sorcerer\" (Tier: 1) }\n+3 to Level of all Spell Skills\n{ Desecrated Suffix Modifier \"of Amanamu\" (Tier: 1) }\n+17(13-17)% to Fire and Chaos Resistances\n";

/// What the sellers of similar boots ask.
const PRICES: [(f64, &str); 9] = [
    (6.0, "chaos"),
    (10.0, "chaos"),
    (1.0, "divine"),
    (1.0, "divine"),
    (1.0, "divine"),
    (30.0, "chaos"),
    (2.0, "divine"),
    (3.5, "divine"),
    (12.0, "divine"),
];

/// The newest one is the last. `is_found`: the boots were searched for by their speed, their life and their resistances.
pub(super) fn fill_gear(shared: &Shared, rates: &Rates, is_found: bool) {
    let mut state = shared.lock();
    for text in if is_found { [AMULET, CROSSBOW, BOOTS] } else { [AMULET, BOOTS, CROSSBOW] } {
        assert!(state.add(text));
    }
    let id = state.entries[0].id;
    state.open_popup(id, false);
    if !is_found {
        return;
    }
    let settings = state.settings.clone();
    let entry = &mut state.entries[0];
    let gear = entry.item.gear().unwrap();
    let wanted = ["Movement Speed", "maximum Life", "total Elemental"];
    let is_wanted = |own: &&item::gear::Own| own.source != Source::Property && wanted.iter().any(|part| own.text.contains(part));
    let own: Limits = gear.own.iter().filter(is_wanted).filter_map(|own| Some((own.what?, own.value))).collect();
    let limit = |(measure, value): &(Measure, i32)| (*measure, usual_limit(*measure, *value, settings.similarity));
    let mut chosen: Limits = own.iter().map(limit).collect();
    chosen.sort_unstable();
    let listing = |(i, (amount, currency)): (usize, &(f64, &str))| Listing {
        seller: format!("Seller#{:04}", 1000 + i * 77),
        amount: *amount,
        currency: currency.to_string(),
        indexed: Some(unix_now() - 700 * (i as i64 * i as i64 * 6 + 1)),
        instant: true,
        corrupted: false,
        values: own.iter().map(|(measure, value)| (*measure, value + [0, 500, -300][i % 3])).collect(),
        lines: ["+127 to maximum Life", "30% increased Movement Speed", "+41% to Fire Resistance"].map(String::from).to_vec(),
    };
    let listings = PRICES.iter().enumerate().map(listing).map(Arc::new).collect();
    let found = Found { listings, stage: 0, total: Some(37), found_at: unix_now() };
    let result = PriceResult::restored(&entry.item, Some(&chosen), found, rates, &settings);
    let conditions = Conditions::new(&entry.item, Some(&chosen), &settings);
    entry.custom = Some(chosen);
    entry.set_result(result, conditions, &settings);
    entry.status = Status::Done;
}
