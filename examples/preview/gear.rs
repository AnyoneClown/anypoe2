//! Things to wear and to hold in the pictures: some wait for the choice of the player, and one was searched for.

use app::{Shared, Status};
use item::gear::{Ink, Look, Told};
use pricing::{Choice, Conditions, Found, PriceResult};
use std::sync::Arc;
use trade::{unix_now, Listing, Presence, Rates};

const CROSSBOW: &str = "Item Class: Crossbows\nRarity: Rare\nDragon Core\nSiege Crossbow\n--------\nQuality: +29% (augmented)\nPhysical Damage: 414-1,043 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 2.07 (augmented)\nReload Time: 0.60 (augmented)\n--------\nSockets: S S\n--------\nItem Level: 82\n--------\n36% increased Physical Damage (rune)\n--------\n{ Implicit Modifier }\nGrenade Skills Fire an additional Projectile\n--------\n{ Prefix Modifier \"Merciless\" (Tier: 1) }\n173(170-179)% increased Physical Damage\n{ Prefix Modifier \"Dictator's\" (Tier: 1) }\n78(75-79)% increased Physical Damage\n+175(175-200) to Accuracy Rating\n{ Desecrated Prefix Modifier \"Flaring\" (Tier: 1) }\nAdds 54(37-55) to 94(63-94) Physical Damage\n{ Fractured Suffix Modifier \"of Infamy\" (Tier: 1) }\n25(23-25)% increased Attack Speed\n{ Suffix Modifier \"of the Sniper\" (Tier: 1) }\n+7 to Level of all Projectile Skills\n{ Suffix Modifier \"of Bursting\" (Tier: 1) }\nLoads 2 additional bolts\n--------\nFractured Item\n";

const BOOTS: &str = "Item Class: Boots\nRarity: Rare\nDoom Track\nFortress Sabatons\n--------\nQuality: +20% (augmented)\nArmour: 418 (augmented)\nEvasion Rating: 381 (augmented)\n--------\nSockets: S\n--------\nItem Level: 81\n--------\n{ Prefix Modifier \"Hellion's\" (Tier: 2) }\n30% increased Movement Speed\n{ Prefix Modifier \"Fecund\" (Tier: 3) }\n+124(120-134) to maximum Life\n{ Suffix Modifier \"of the Magma\" (Tier: 2) }\n+38(36-40)% to Fire Resistance\n{ Suffix Modifier \"of the Polar Bear\" (Tier: 3) }\n+33(31-35)% to Cold Resistance\n{ Suffix Modifier \"of Plunder\" (Tier: 1) }\n15(15-18)% increased Rarity of Items found\n{ Suffix Modifier \"of Novelty\" (Tier: 1) }\nSomething that was added to the game yesterday\n";

const AMULET: &str = "Item Class: Amulets\nRarity: Rare\nBrood Locket\nGold Amulet\n--------\nItem Level: 81\n--------\nAllocates Cooked (enchant)\n--------\n{ Implicit Modifier }\n18(12-20)% increased Rarity of Items found\n--------\n{ Prefix Modifier \"Lady's\" (Tier: 5) }\n+30(30-33) to Spirit\n{ Prefix Modifier \"Gentian\" (Tier: 6) }\n+90(90-104) to maximum Mana\n{ Prefix Modifier \"Incanter's\" (Tier: 1) }\n29(27-30)% increased Spell Damage\n{ Suffix Modifier \"of the Sorcerer\" (Tier: 1) }\n+3 to Level of all Spell Skills\n{ Desecrated Suffix Modifier \"of Amanamu\" (Tier: 1) }\n+17(13-17)% to Fire and Chaos Resistances\n";

const BOW: &str = "Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nItem Level: 80\n--------\n{ Prefix Modifier \"Shocking\" (Tier: 4) }\nAdds 5(1-5) to 82(62-89) Lightning Damage\n{ Prefix Modifier \"Scorching\" (Tier: 5) }\nAdds 27(20-30) to 36(31-46) Fire Damage\n{ Prefix Modifier \"Icy\" (Tier: 8) }\nAdds 9(6-9) to 13(10-15) Cold Damage\n{ Suffix Modifier \"of Radiance\" (Tier: 1) }\n+57(41-60) to Accuracy Rating\n15% increased Light Radius\n";

const MASK: &str = "Item Class: Helmets\nRarity: Unique\nMask of the Sanguimancer\nFace Mask\n--------\nEvasion Rating: 63 (augmented)\nEnergy Shield: 32 (augmented)\n--------\nSockets: S\n--------\nItem Level: 82\n--------\n18% increased Armour, Evasion and Energy Shield (rune)\n--------\n{ Unique Modifier — Attribute }\n+13(10-20) to Strength\n{ Unique Modifier — Attribute }\n+17(10-20) to Intelligence\n{ Unique Modifier — Caster, Critical }\n21(20-40)% increased Critical Hit Chance for Spells\n{ Unique Modifier — Life, Mana }\nBlood Magic — Unscalable Value\n{ Unique Modifier — Evasion, Energy Shield }\n+21(20-25) to Evasion Rating\n+11(10-15) to maximum Energy Shield\n";

/// What the sellers of similar boots ask, and before how many minutes they have listed them.
const PRICES: [(f64, &str, i64); 16] = [
    (6.0, "chaos", 44),
    (10.0, "chaos", 130),
    (150.0, "exalted", 310),
    (180.0, "exalted", 95),
    (1.0, "divine", 1_500),
    (1.0, "divine", 640),
    (1.0, "divine", 12),
    (30.0, "chaos", 2_900),
    (2.0, "divine", 8_700),
    (2.0, "divine", 5_100),
    (3.0, "annul", 190),
    (3.5, "divine", 26_000),
    (4.0, "divine", 1_900),
    (5.0, "divine", 60),
    (1.0, "mirror", 90_000),
    (12.0, "divine", 45_000),
];

/// The newest one is the last. `is_found`: the boots were searched for as they are.
pub(super) fn fill_gear(shared: &Shared, rates: &Rates, mode: &str) {
    let mut state = shared.lock();
    let is_found = mode == "gear-found";
    let last = match mode {
        "gear-found" | "gear-boots" => BOOTS,
        "gear-bow" => BOW,
        "gear-amulet" => AMULET,
        "gear-unique" => MASK,
        _ => CROSSBOW,
    };
    let others = [MASK, AMULET, BOW, BOOTS, CROSSBOW].into_iter().filter(|text| *text != last);
    for text in others.chain([last]) {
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
    let chosen = Choice::usual(gear, &settings).limits(gear);
    let told = |text: &str, tier: &str| Told { text: text.into(), tier: tier.into(), ink: Ink::Plain };
    let look = Look {
        names: vec!["Gloom Stride".into(), "Fortress Sabatons".into()],
        rarity: "Rare".into(),
        sections: vec![
            vec![told("Boots", ""), told("Armour: 431", ""), told("Evasion Rating: 392", "")],
            vec![told("Item Level: 82", ""), told("Requires Level 65, 56 Str, 56 Dex", "")],
            vec![told("35% increased Movement Speed", "P1"), told("+127 to maximum Life", "P3"), told("+41% to Fire Resistance", "S1")],
        ],
    };
    let level = gear.checks[0].chips[0].place;
    let listing = |(i, (amount, currency, minutes)): (usize, &(f64, &str, i64))| Listing {
        seller: format!("Seller#{:04}", 1000 + i * 77),
        amount: *amount,
        currency: currency.to_string(),
        indexed: Some(unix_now() - 60 * minutes),
        instant: i % 5 != 3,
        values: vec![(item::Measure::Trait(level), [8_100, 7_900, 8_200][i % 3])],
        look: Some(Box::new(look.clone())),
        presence: if i == 3 { Presence::Online } else { Presence::Away },
        in_demand: i == 1,
        ..Listing::default()
    };
    let listings = PRICES.iter().enumerate().map(listing).map(Arc::new).collect();
    let found = Found { listings, stage: 0, total: Some(37), found_at: unix_now() };
    let result = PriceResult::restored(&entry.item, Some(&chosen), found, rates, &settings);
    let conditions = Conditions::new(&entry.item, Some(&chosen), &settings);
    entry.custom = Some(chosen);
    entry.set_result(result, conditions, &settings);
    entry.status = Status::Done;
}
