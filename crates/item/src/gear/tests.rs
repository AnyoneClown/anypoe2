//! Rings, bows and boots as the game copies them. The texts come from the tests of Exiled Exchange 2.

use super::super::{listed, listed_lines, parse, Item, Rarity};
use super::*;
use serde_json::json;

const CROSSBOW: &str = "Item Class: Crossbows\r\nRarity: Rare\r\nDragon Core\r\nSiege Crossbow\r\n--------\r\nQuality: +29% (augmented)\r\nPhysical Damage: 414-1,043 (augmented)\r\nCritical Hit Chance: 5.00%\r\nAttacks per Second: 2.07 (augmented)\r\nReload Time: 0.60 (augmented)\r\n--------\r\nRequires: Level 79, 89 (unmet) Str, 89 Dex\r\n--------\r\nSockets: S S \r\n--------\r\nItem Level: 82\r\n--------\r\n36% increased Physical Damage (rune)\r\n--------\r\n{ Implicit Modifier }\r\nGrenade Skills Fire an additional Projectile\r\n--------\r\n{ Prefix Modifier \"Merciless\" (Tier: 1) — Damage, Physical, Attack }\r\n173(170-179)% increased Physical Damage\r\n{ Prefix Modifier \"Dictator's\" (Tier: 1) — Damage, Physical, Attack }\r\n78(75-79)% increased Physical Damage\r\n+175(175-200) to Accuracy Rating\r\n{ Desecrated Prefix Modifier \"Flaring\" (Tier: 1) — Damage, Physical, Attack }\r\nAdds 54(37-55) to 94(63-94) Physical Damage\r\n{ Fractured Suffix Modifier \"of Infamy\" (Tier: 1) — Attack, Speed }\r\n25(23-25)% increased Attack Speed\r\n{ Suffix Modifier \"of the Sniper\" (Tier: 1) }\r\n+7 to Level of all Projectile Skills\r\n{ Suffix Modifier \"of Novelty\" (Tier: 3) }\r\nNobody has seen 5(4-6) of these before\r\n--------\r\nFractured Item\r\n--------\r\nNote: ~b/o 10 divine\r\n";

const RING: &str = "Item Class: Rings\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\n--------\nRune Loop\nPrismatic Ring\n--------\nRequires: Level 45\n--------\nItem Level: 79\n--------\n{ Implicit Modifier — Elemental, Fire, Cold, Lightning, Resistance }\n+8(7-10)% to all Elemental Resistances\n(Maximum Resistances cannot be raised\nabove 90%)\n--------\n{ Prefix Modifier \"Fecund\" (Tier: 1) — Life }\n+119(100-119) to maximum Life\n{ Suffix Modifier \"of the Wrestler\" (Tier: 7) — Attribute }\n+12(9-12) to Strength\n{ Suffix Modifier \"of Warmth\" (Tier: 3) — Mana }\n8(8-12)% increased Mana Regeneration Rate\n5% increased Light Radius\n{ Suffix Modifier \"of the Penguin\" (Tier: 7) — Elemental, Cold, Resistance }\n+15(11-15)% to Cold Resistance\n--------\nCorrupted\n";

/// What the player can choose from: the text, the value and the tier.
fn choice(item: &Item) -> Vec<(&str, i32, Option<i32>)> {
    item.gear().unwrap().own.iter().map(|own| (own.text.as_str(), own.value, own.tier)).collect()
}

#[test]
fn a_weapon_is_read_with_its_damage() {
    let item = parse(CROSSBOW).unwrap();
    let gear = item.gear().unwrap();
    assert_eq!((item.name.as_str(), gear.base.as_str(), item.rarity, item.noun()), ("Dragon Core", "Siege Crossbow", Rarity::Rare, "item"));
    assert_eq!((gear.class.name(), item.target().category, item.target().rarity), ("Crossbows", "weapon.crossbow", "nonunique"));
    assert_eq!((item.mods, item.note.as_deref()), (Some(6), Some("~b/o 10 divine")));
    assert_eq!(
        choice(&item),
        [
            // 728.5 on average, 2.07 times in a second. It has more quality than usual already.
            ("Physical DPS: 1508", 150_800, None),
            ("Attacks per Second: 2.07", 207, None),
            ("Critical Hit Chance: 5%", 500, None),
            ("Reload Time: 0.6", 60, None),
            // Two modifiers of the same kind count together.
            ("251% increased Physical Damage", 25_100, Some(1)),
            ("+175 to Accuracy Rating", 17_500, Some(1)),
            ("Adds 54 to 94 Physical Damage", 7_400, Some(1)),
            ("25% increased Attack Speed", 2_500, Some(1)),
            ("+7 to Level of all Projectile Skills", 700, Some(1)),
            ("Nobody has seen 5 of these before", 0, Some(3)),
            ("Grenade Skills Fire an additional Projectile", 100, None),
            ("36% increased Physical Damage", 3_600, None),
            ("Sockets: 2", 200, None),
            ("Item Level: 82", 8_200, None),
            ("Quality: 29%", 2_900, None),
        ]
    );
    // What was fractured or desecrated is found with the usual number, and what trade does not know cannot be chosen.
    let id = |text: &str| gear.own.iter().find(|own| own.text.contains(text)).unwrap().what.map(Measure::key);
    assert_eq!(id("Adds 54").as_deref(), Some("explicit.stat_1940865751"));
    assert_eq!((id("36%").as_deref(), id("Nobody")), (Some("rune.stat_1509134228"), None));
    assert_eq!(item.measures().len(), 14);
}

#[test]
fn resistances_and_life_are_added_up() {
    let item = parse(RING).unwrap();
    assert_eq!((item.name.as_str(), item.gear().unwrap().base.as_str(), item.corrupted), ("Rune Loop", "Prismatic Ring", true));
    assert_eq!(
        choice(&item),
        [
            ("+39% total Elemental Resistance", 3_900, None),
            ("+143 total maximum Life", 14_300, None),
            ("+119 to maximum Life", 11_900, Some(1)),
            ("+12 to Strength", 1_200, Some(7)),
            ("8% increased Mana Regeneration Rate", 800, Some(3)),
            ("5% increased Light Radius", 500, Some(3)),
            ("+15% to Cold Resistance", 1_500, Some(7)),
            ("+8% to all Elemental Resistances", 800, None),
            ("Item Level: 79", 7_900, None),
        ]
    );
    let sources: Vec<Source> = item.gear().unwrap().own.iter().map(|own| own.source).collect();
    assert_eq!((sources[0], sources[2], sources[7], sources[8]), (Source::Sum, Source::Modifier, Source::Implicit, Source::Property));
}

/// Trade counts with the quality an item will have once somebody uses it, as long as it can be changed.
#[test]
fn defences_are_told_with_the_usual_quality() {
    let boots = |quality: &str, end: &str| {
        let text = format!("Item Class: Boots\nRarity: Magic\nHasty Dragonscale Boots\n--------\n{quality}Evasion Rating: 374 (augmented)\n--------\nItem Level: 81\n--------\n{{ Prefix Modifier \"Hasty\" (Tier: 3) — Speed }}\n25% increased Movement Speed\n{end}");
        choice(&parse(&text).unwrap())[0].1
    };
    // 448.8 would be more than trade says about the same boots.
    assert_eq!((boots("", ""), boots("Quality: +20% (augmented)\n", "")), (44_800, 37_400));
    assert_eq!((boots("Quality: +10% (augmented)\n", ""), boots("", "--------\nCorrupted\n")), (40_800, 37_400));
    // Fire, Cold and Lightning are told apart, and they do not depend on the quality.
    let bow = "Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nAttacks per Second: 1.20\n--------\nItem Level: 80\n";
    let bow = parse(bow).unwrap();
    assert_eq!(choice(&bow)[..3].iter().map(|own| own.0).collect::<Vec<_>>(), ["Total DPS: 173", "Physical DPS: 69", "Elemental DPS: 103"]);
    // Only what is more than the item shows tells so.
    assert_eq!(bow.gear().unwrap().own[..4].iter().map(|own| own.at_quality).collect::<Vec<_>>(), [Some(20), Some(20), None, None]);
}

/// Trade finds a sceptre only by the Spirit it shows, whatever its quality.
#[test]
fn the_spirit_of_a_sceptre_is_told_as_it_is() {
    let text = "Item Class: Sceptres\nRarity: Rare\nVortex Grinder\nChronal Sceptre\n--------\nSpirit: 100\n--------\nItem Level: 79\n--------\nGrants Skill: Level 18 Transience\n";
    let item = parse(text).unwrap();
    let texts = ["Spirit: 100", "Grants Skill: Level 18 Transience", "Item Level: 79"];
    assert_eq!(choice(&item).iter().map(|own| own.0).collect::<Vec<_>>(), texts);
}

/// The numbers are those of a bow that was for sale, and trade said 231.6.
#[test]
fn chaos_damage_is_a_part_of_all_the_damage() {
    let bow = |lines: &str| {
        let text = format!("Item Class: Bows\nRarity: Rare\nX\nFanatic Bow\n--------\nQuality: +20% (augmented)\n{lines}Critical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nItem Level: 80\n");
        parse(&text).unwrap().gear().unwrap().own.iter().map(|own| own.text.clone()).collect::<Vec<_>>()
    };
    let all = bow("Physical Damage: 56-98 (augmented)\nLightning Damage: 2-107 (lightning)\nChaos Damage: 28-64 (chaos)\n");
    assert_eq!(all[..3], ["Total DPS: 213", "Physical DPS: 92", "Elemental DPS: 65"]);
    assert_eq!(bow("Physical Damage: 56-98\nХаос: 28-64 (chaos)\n")[..2], ["Total DPS: 147", "Physical DPS: 92"], "in any language");
}

/// Trade finds no charm by what it does, which is told before its level.
#[test]
fn what_a_charm_does_is_no_modifier() {
    let charm = "Item Class: Charms\nRarity: Magic\nHearty Ruby Charm\n--------\nLasts 4.60 Seconds\nConsumes 20 of 60 Charges on use\nCurrently has 0 Charges\n+25% to Fire Resistance\n--------\nItem Level: 70\n--------\n{ Implicit Modifier }\nUsed when you take Fire damage from a Hit\n--------\n{ Prefix Modifier \"Hearty\" (Tier: 3) }\n56(50-60)% increased maximum Charges\n";
    let item = parse(charm).unwrap();
    let texts: Vec<&str> = choice(&item).into_iter().map(|(text, ..)| text).collect();
    assert_eq!(texts, ["56% increased maximum Charges", "Used when you take Fire damage from a Hit", "Item Level: 70"]);
}

/// The line has what was rolled, and the header how much more it gives.
#[test]
fn a_catalyst_adds_to_the_modifiers() {
    let ring = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\nQuality (Life Modifiers): +22% (augmented)\n--------\nItem Level: 79\n--------\n{ Prefix Modifier \"Fecund\" (Tier: 1) — Life — 22% Increased }\n+113(100-119) to maximum Life\n{ Suffix Modifier \"of Leeching\" (Tier: 2) — Life — 22% Increased }\nLeech 5.9(5-5.9)% of Physical Attack Damage as Life\n{ Suffix Modifier \"of X\" (Tier: 2) — Life — 22% Increased }\n+13(10-15) to Strength — Unscalable Value\n{ Suffix Modifier \"of Y\" (Tier: 2) — Cold }\n+20(16-20)% to Cold Resistance\n";
    let item = parse(ring).unwrap();
    let find = |part: &str| choice(&item).into_iter().find(|(text, ..)| text.contains(part)).unwrap_or_else(|| panic!("{part}"));
    assert_eq!(find("maximum Life"), ("+163 total maximum Life", 16_300, None), "137 and twice 13");
    assert_eq!(find("+137"), ("+137 to maximum Life", 13_700, Some(1)));
    assert_eq!(find("Leech"), ("Leech 7.2% of Physical Attack Damage as Life", 720, Some(2)));
    assert_eq!((find("Strength").1, find("to Cold").1, find("Quality").1), (1_300, 2_000, 2_200));
}

#[test]
fn gear_is_read_in_other_languages() {
    let texts = [
        "Класс предмета: Кольца\nРедкость: Редкий\nПетля рун\nРубиновое кольцо\n--------\nУровень предмета: 79\n--------\n{ Префикс \"Плодовитый\" (Ранг: 1) — Здоровье }\n+119(100-119) к максимуму здоровья\n",
        "Gegenstandsklasse: Ringe\nSeltenheit: Selten\nRunenschlinge\nRubinring\n--------\nGegenstandsstufe: 79\n--------\n{ Präfix-Modifikator \"Fruchtbarer\" (Rang: 1) — Leben }\n+119(100-119) zu maximalem Leben\n",
        "아이템 종류: 반지\n아이템 희귀도: 희귀\n룬 고리\n루비 반지\n--------\n아이템 레벨: 79\n--------\n{ 접두어 속성 부여 \"다산의\" (등급: 1) — 생명력 }\n생명력 최대치 +119(100-119)\n",
    ];
    for text in texts {
        let item = parse(text).unwrap_or_else(|| panic!("{text}"));
        assert_eq!((item.gear().unwrap().class.name(), item.mods), ("Rings", Some(1)));
        let own = &item.gear().unwrap().own;
        let found: Vec<_> = own.iter().map(|own| (own.what.map(Measure::key).unwrap_or_default(), own.value, own.tier)).collect();
        assert_eq!(found, [("explicit.stat_3299347043".into(), 11_900, Some(1)), ("ilvl".into(), 7_900, None)], "{text}");
    }
}

/// Exiled Exchange 2 keeps these together with others that read alike.
#[test]
fn what_reads_alike_is_told_apart_where_it_can_be() {
    let id = |class: &str, line: &str| {
        let start = match class {
            "Rings" | "Bucklers" | "Relics" | "Body Armours" => format!("Item Class: {class}\nRarity: Rare\n"),
            "Кольца" | "Луки" => format!("Класс предмета: {class}\nРедкость: Редкий\n"),
            _ => format!("Gegenstandsklasse: {class}\nSeltenheit: Selten\n"),
        };
        let item = parse(&format!("{start}X\nY\n--------\n{{ Prefix Modifier }}\n{line}\n")).unwrap();
        let own = item.gear().unwrap().own.iter().find(|own| own.source != Source::Sum).unwrap().clone();
        (own.what.map(|what| (what.of_gear().unwrap().ids.join(" "), what.lower_is_better())), own.value)
    };
    let known = |ids: &str, is_low_good: bool, value: i32| (Some((ids.to_string(), is_low_good)), value);
    let rarity = known("explicit.stat_3917489142", false, 1_800);
    assert_eq!(id("Rings", "18% increased Rarity of Items found"), rarity);
    assert_eq!(id("Кольца", "18% повышение редкости найденных предметов"), rarity);
    assert_eq!(id("Ringe", "18% erhöhte Seltenheit gefundener Gegenstände"), rarity);
    // A shield and a relic have the same words for two things.
    assert_eq!(id("Bucklers", "+1% to all maximum Resistances"), known("explicit.stat_569299859", false, 100));
    assert_eq!(id("Relics", "+1% to all Maximum Resistances"), known("sanctum.stat_3376488707", false, 100));
    // The leech of a weapon and that of all attacks: some languages have the same words for both.
    let leech = known("explicit.stat_2557965901 explicit.stat_55876295", false, 590);
    assert_eq!(id("Луки", "5.9% физического урона от атак похищается в виде здоровья"), leech);
    assert_eq!(id("Bögen", "5.9% des physischen Schadens werden als Leben geraubt"), leech);
    // Of these less is better, and trade counts what it calls reduced itself.
    assert_eq!(id("Body Armours", "58% reduced Poison Duration on you"), known("explicit.stat_3301100256", true, -5_800));
    assert_eq!(id("Relics", "Monsters deal 6% reduced Damage"), known("sanctum.stat_1890519597", true, -600));
    assert_eq!(id("Body Armours", "25% reduced effect of Curses on you"), known("explicit.stat_3407849389", false, 2_500));
}

/// A new one may be good to have little of, and then the search would go the wrong way: see `LESS_IS_BETTER` in
/// `examples/gear_data.rs`.
#[test]
fn whatever_is_below_zero_was_looked_at() {
    // What is bad about an item: more of it, which is less below zero, is better.
    const BAD: [&str; 20] = [
        "to Spirit per 2 Levels",
        "reduced Runic Ward Cost Efficiency",
        "to Maximum Rage",
        "to all Maximum Elemental Resistances",
        "Damage 10% slower",
        "reduced Attack Speed",
        "Leech Life 15% slower",
        "less maximum Life",
        "to Chaos Resistance",
        "to all Elemental Resistances",
        "less Attack Damage",
        "reduced Life Regeneration rate",
        "reduced Reservation Efficiency",
        "reduced Spirit",
        "have 25% reduced effect",
        "reduced Mana Cost Efficiency",
        "reduced maximum Mana",
        "reduced Presence Area of Effect",
        "reduced Amount Recovered",
        "less Mana Regeneration Rate",
    ];
    let lines = include_str!("../../tests/gear_modifiers.txt").lines().map(|line| line.split_once('\t').unwrap());
    for (kind, text) in lines {
        let source = match kind {
            "x" => Source::Relic,
            "c" => Source::Enchant,
            "r" | "b" => Source::Rune,
            _ => Source::Modifier,
        };
        let text = if kind == "b" { format!("Bonded: {text}") } else { text.replace("\\n", " ") };
        let Some((place, value)) = traits::read(0, source, &text) else { continue };
        let is_known = traits()[place].lower_is_better || BAD.iter().any(|bad| text.contains(bad));
        assert!(value >= 0 || is_known, "{text}");
    }
}

#[test]
fn nothing_is_made_of_a_unique_item() {
    assert_eq!(parse(&CROSSBOW.replace("Rarity: Rare", "Rarity: Unique")), None);
    // One that was not identified still has its numbers.
    let boots = "Item Class: Boots\nRarity: Rare\nDunerunner Sandals\n--------\nEnergy Shield: 58\n--------\nItem Level: 68\n--------\nUnidentified\n";
    let item = parse(boots).unwrap();
    assert_eq!((item.name.as_str(), item.unidentified, item.measures().len()), ("Dunerunner Sandals", true, 2));
}

/// Trade tells the numbers of the modifiers, and everything else in words.
#[test]
fn gear_on_trade_is_compared_by_the_same() {
    let modifier = |hash: &str, text: &str| json!({"description": text, "hash": format!("stat.{hash}")});
    let json = json!({
        "baseType": "Dragonscale Boots",
        "ilvl": 81,
        "extended": {"ev": 448.8},
        "sockets": [{"group": 0}],
        "properties": [{"name": "Boots", "values": []}, {"name": "[Evasion|Evasion Rating]", "values": [["374", 1]]}],
        "implicitMods": [modifier("implicit.stat_3372524247", "+20% to [Resistances|Fire Resistance]")],
        "explicitMods": [
            modifier("explicit.stat_2250533757", "30% increased Movement Speed"),
            modifier("desecrated.stat_3372524247", "+38% to [Resistances|Fire Resistance]"),
            modifier("fractured.stat_4220027924", "+33% to [Resistances|Cold Resistance]"),
            modifier("explicit.stat_1", "Something new"),
        ],
        "runeMods": [modifier("rune.stat_3372524247", "+12% to [Resistances|Fire Resistance]")],
        "grantedSkills": [{"name": "Grants Skill", "values": [["Level 17 Reap", 25]], "hash": "stat.skill.reap"}],
    });
    let values: Vec<(String, i32)> = listed(&json).into_iter().map(|(measure, value)| (measure.key(), value)).collect();
    let expected = [
        ("ev", 44_800),
        ("total_augment_sockets", 100),
        ("ilvl", 8_100),
        ("pseudo.pseudo_total_elemental_resistance", 10_300),
        ("implicit.stat_3372524247", 2_000),
        ("skill.reap", 1_700),
        ("explicit.stat_2250533757", 3_000),
        ("explicit.stat_3372524247", 3_800),
        ("explicit.stat_4220027924", 3_300),
        ("rune.stat_3372524247", 1_200),
    ];
    assert_eq!(values, expected.map(|(key, value)| (key.to_string(), value)));
    let lines = listed_lines(&json);
    assert_eq!(
        (lines.len(), lines[0].as_str(), lines[1].as_str(), lines[6].as_str()),
        (7, "+20% to Fire Resistance (implicit)", "Grants Skill: Level 17 Reap", "+12% to Fire Resistance (rune)")
    );
    // Waystones and tablets have no such lines.
    assert!(listed_lines(&json!({"baseType": "Waystone (Tier 15)", "explicitMods": ["x"]})).is_empty());
}

#[test]
fn values_are_written_like_in_the_game() {
    let ring = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\n{ Prefix Modifier }\n-15(-20--10)% to Fire Resistance\n{ Prefix Modifier }\n-5% to Cold Resistance\n";
    assert_eq!(choice(&parse(ring).unwrap())[0], ("-20% total Elemental Resistance", -2_000, None));
    assert_eq!([15_200, 345, 450, -1_250, 5].map(digits), ["152", "3.45", "4.5", "-12.5", "0.05"]);
}

/// One of every modifier that poe2db.tw listed for such items in December 2026, apart from the few that trade has no
/// number for: `m` a usual one, `x` one of a relic, `c` one of a corrupted item, `r` from a rune, `b` the bonus of a rune.
#[test]
fn every_modifier_is_known() {
    let all = include_str!("../../tests/gear_modifiers.txt");
    assert!(all.lines().count() > 1400);
    let mut unknown = Vec::new();
    for line in all.lines() {
        let (kind, text) = line.split_once('\t').unwrap();
        let text = text.replace("\\n", "\n");
        let lines = match kind {
            "r" => text.lines().map(|line| format!("{line} (rune)\n")).collect(),
            "b" => text.lines().map(|line| format!("Bonded: {line} (rune)\n")).collect::<String>(),
            "c" => format!("{{ Corruption Enhancement }}\n{text}\n"),
            _ => format!("{{ Prefix Modifier \"X\" (Tier: 1) }}\n{text}\n"),
        };
        let class = if kind == "x" { "Relics" } else { "Rings" };
        let item = parse(&format!("Item Class: {class}\nRarity: Rare\nX\nRuby Ring\n--------\n{lines}")).unwrap();
        unknown.extend(item.gear().unwrap().own.iter().filter(|own| own.what.is_none()).map(|own| format!("{kind} {}", own.text)));
    }
    assert_eq!(unknown, Vec::<String>::new());
}

/// Another item with as much of the other elements is as good, so the sum is there for one resistance too. One of Life
/// would only say the same twice.
#[test]
fn one_resistance_has_a_sum_and_one_modifier_with_life_has_none() {
    let text = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\n{ Prefix Modifier }\n+90 to maximum Life\n{ Suffix Modifier }\n+40% to Fire Resistance\n";
    let item = parse(text).unwrap();
    let texts: Vec<&str> = choice(&item).into_iter().map(|(text, ..)| text).collect();
    assert_eq!(texts, ["+40% total Elemental Resistance", "+90 to maximum Life", "+40% to Fire Resistance"]);
    // What was chosen on another item is found here all the same.
    let like = |key: &str| item.gear().unwrap().like(key).map(|own| own.text.as_str());
    assert_eq!(like("explicit.stat_3372524247"), Some("+40% to Fire Resistance"));
    assert_eq!(like("pseudo.pseudo_total_life"), Some("+90 to maximum Life"));
    assert_eq!(like("pseudo.pseudo_total_resistance"), Some("+40% total Elemental Resistance"));
    assert_eq!((like("pseudo.pseudo_total_mana"), like("dps"), like("something new")), (None, None, None));
    let bow = parse("Item Class: Bows\nRarity: Rare\nX\nRider Bow\n--------\nPhysical Damage: 36-61\nAttacks per Second: 1.20\n").unwrap();
    assert_eq!(bow.gear().unwrap().like("dps").unwrap().text, "Physical DPS: 69");
}
