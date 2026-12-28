//! Rings, bows and boots as the game copies them. The texts come from the tests of Exiled Exchange 2.

use super::super::{listed, look_of, parse, Item, Rarity};
use super::*;
use serde_json::json;

const CROSSBOW: &str = "Item Class: Crossbows\r\nRarity: Rare\r\nDragon Core\r\nSiege Crossbow\r\n--------\r\nQuality: +29% (augmented)\r\nPhysical Damage: 414-1,043 (augmented)\r\nCritical Hit Chance: 5.00%\r\nAttacks per Second: 2.07 (augmented)\r\nReload Time: 0.60 (augmented)\r\n--------\r\nRequires: Level 79, 89 (unmet) Str, 89 Dex\r\n--------\r\nSockets: S S \r\n--------\r\nItem Level: 82\r\n--------\r\n36% increased Physical Damage (rune)\r\n--------\r\n{ Implicit Modifier }\r\nGrenade Skills Fire an additional Projectile\r\n--------\r\n{ Prefix Modifier \"Merciless\" (Tier: 1) — Damage, Physical, Attack }\r\n173(170-179)% increased Physical Damage\r\n{ Prefix Modifier \"Dictator's\" (Tier: 1) — Damage, Physical, Attack }\r\n78(75-79)% increased Physical Damage\r\n+175(175-200) to Accuracy Rating\r\n{ Desecrated Prefix Modifier \"Flaring\" (Tier: 1) — Damage, Physical, Attack }\r\nAdds 54(37-55) to 94(63-94) Physical Damage\r\n{ Fractured Suffix Modifier \"of Infamy\" (Tier: 1) — Attack, Speed }\r\n25(23-25)% increased Attack Speed\r\n{ Suffix Modifier \"of the Sniper\" (Tier: 1) }\r\n+7 to Level of all Projectile Skills\r\n{ Suffix Modifier \"of Novelty\" (Tier: 3) }\r\nNobody has seen 5(4-6) of these before\r\n--------\r\nFractured Item\r\n--------\r\nNote: ~b/o 10 divine\r\n";

const RING: &str = "Item Class: Rings\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\n--------\nRune Loop\nPrismatic Ring\n--------\nRequires: Level 45\n--------\nItem Level: 79\n--------\n{ Implicit Modifier — Elemental, Fire, Cold, Lightning, Resistance }\n+8(7-10)% to all Elemental Resistances\n(Maximum Resistances cannot be raised\nabove 90%)\n--------\n{ Prefix Modifier \"Fecund\" (Tier: 1) — Life }\n+119(100-119) to maximum Life\n{ Suffix Modifier \"of the Wrestler\" (Tier: 7) — Attribute }\n+12(9-12) to Strength\n{ Suffix Modifier \"of Warmth\" (Tier: 3) — Mana }\n8(8-12)% increased Mana Regeneration Rate\n5% increased Light Radius\n{ Suffix Modifier \"of the Penguin\" (Tier: 7) — Elemental, Cold, Resistance }\n+15(11-15)% to Cold Resistance\n--------\nCorrupted\n";

/// What the modifiers give: the text, the value and the tier.
fn choice(item: &Item) -> Vec<(&str, i32, Option<i32>)> {
    let stats = item.gear().unwrap().modifiers.iter().flat_map(|modifier| modifier.stats.iter().map(|stat| (stat, modifier.tier)));
    stats.map(|(stat, tier)| (stat.text.as_str(), stat.roll.value, tier)).collect()
}

/// The rows of the usual check.
fn rows(item: &Item) -> Vec<&str> {
    item.gear().unwrap().check().rows.iter().map(|row| row.text.as_str()).collect()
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
            ("36% increased Physical Damage", 3_600, None),
            ("Grenade Skills Fire an additional Projectile", 100, None),
            ("173% increased Physical Damage", 17_300, Some(1)),
            ("78% increased Physical Damage", 7_800, Some(1)),
            ("+175 to Accuracy Rating", 17_500, Some(1)),
            ("Adds 54 to 94 Physical Damage", 7_400, Some(1)),
            ("25% increased Attack Speed", 2_500, Some(1)),
            ("+7 to Level of all Projectile Skills", 700, Some(1)),
        ]
    );
    let facts = &gear.facts;
    assert_eq!((facts.physical, facts.speed, facts.crit, facts.reload), (72_850, 207, 500, 60), "728.5 on average");
    assert_eq!((facts.level, facts.needed_level, facts.sockets, facts.quality), (82, 79, Some(2), 2_900));
    // Every line of a modifier with two of them has the same source, and the runes are one.
    let modifiers: Vec<_> = gear.modifiers.iter().map(|modifier| (modifier.source, modifier.affix, modifier.stats.len())).collect();
    let (prefix, suffix) = (Some(Affix::Prefix), Some(Affix::Suffix));
    let first = [(Source::Rune, None, 1), (Source::Implicit, None, 1), (Source::Modifier, prefix, 1), (Source::Modifier, prefix, 2)];
    assert_eq!(modifiers[..4], first);
    assert_eq!(modifiers[4..6], [(Source::Desecrated, prefix, 1), (Source::Fractured, suffix, 1)]);
    assert_eq!((gear.modifiers[2].name.as_str(), gear.modifiers.len()), ("Merciless", 8));
    // The middle of the least and of the most, like the value.
    assert_eq!(gear.modifiers[4].stats[0].roll, Roll { value: 7_400, least: 5_000, most: 7_450 });
    // What trade does not know cannot be chosen, but it takes the place of a suffix.
    assert_eq!(gear.unknown, [(Source::Modifier, "Nobody has seen 5 of these before".into())]);
    assert_eq!((gear.modifiers[7].stats.len(), gear.modifiers[7].affix), (0, suffix));
    let id = |i: usize| traits()[gear.modifiers[i].stats[0].place].ids[0].as_str();
    assert_eq!((id(0), id(4), id(5)), ("rune.stat_1509134228", "desecrated.stat_1940865751", "fractured.stat_210067635"));
}

#[test]
fn resistances_and_life_are_added_up() {
    let item = parse(RING).unwrap();
    assert_eq!((item.name.as_str(), item.gear().unwrap().base.as_str(), item.corrupted), ("Rune Loop", "Prismatic Ring", true));
    assert_eq!(
        choice(&item),
        [
            ("+8% to all Elemental Resistances", 800, None),
            ("+119 to maximum Life", 11_900, Some(1)),
            ("+12 to Strength", 1_200, Some(7)),
            ("8% increased Mana Regeneration Rate", 800, Some(3)),
            ("5% increased Light Radius", 500, Some(3)),
            ("+15% to Cold Resistance", 1_500, Some(7)),
        ]
    );
    let all = [
        "8% total to all Elemental Resistances",
        "39% total Elemental Resistance",
        "23% total to Cold Resistance",
        "12 total to Strength",
        "143 total maximum Life",
        "8% increased Mana Regeneration Rate",
        "5% increased Light Radius",
    ];
    assert_eq!(rows(&item), all, "nobody can craft with it, so there is no word about room for more");
    assert_eq!(item.gear().unwrap().checks.len(), 1);
}

/// Trade counts with the quality an item will have once somebody uses it, as long as it can be changed.
#[test]
fn defences_are_told_with_the_usual_quality() {
    let boots = |quality: &str, end: &str| {
        let text = format!("Item Class: Boots\nRarity: Magic\nHasty Dragonscale Boots\n--------\n{quality}Evasion Rating: 374 (augmented)\n--------\nItem Level: 81\n--------\n{{ Prefix Modifier \"Hasty\" (Tier: 3) — Speed }}\n25% increased Movement Speed\n{end}");
        rows(&parse(&text).unwrap())[0].to_string()
    };
    // 448.8 would be more than trade says about the same boots.
    assert_eq!((boots("", ""), boots("Quality: +20% (augmented)\n", "")), ("Evasion Rating: 448".into(), "Evasion Rating: 374".into()));
    let few = (boots("Quality: +10% (augmented)\n", ""), boots("", "--------\nCorrupted\n"));
    assert_eq!(few, ("Evasion Rating: 408".into(), "Evasion Rating: 374".into()));
    assert_eq!((boots("", "--------\nMirrored\n"), boots("", "--------\nSanctified\n")), (few.1.clone(), few.1));
    // Fire, Cold and Lightning are told apart, and they do not depend on the quality.
    let bow = "Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nAttacks per Second: 1.20\n--------\nItem Level: 80\n";
    let bow = parse(bow).unwrap();
    assert_eq!(rows(&bow)[..3], ["Total DPS: 173", "Elemental DPS: 103", "Physical DPS: 69"]);
    let quality = |i: usize| bow.gear().unwrap().check().rows[i].quality;
    assert_eq!([0, 1, 2, 3].map(quality), [Some(20), None, Some(20), None]);
}

/// Trade finds a sceptre only by the Spirit it shows, whatever its quality.
#[test]
fn the_spirit_of_a_sceptre_is_told_as_it_is() {
    let text = "Item Class: Sceptres\nRarity: Rare\nVortex Grinder\nChronal Sceptre\n--------\nSpirit: 100\n--------\nItem Level: 79\n--------\nGrants Skill: Level 18 Transience\n";
    let item = parse(text).unwrap();
    assert_eq!(rows(&item), ["Spirit: 100", "Grants Skill: Level 18 Transience"]);
}

/// The numbers are those of a bow that was for sale, and trade said 231.6.
#[test]
fn chaos_damage_is_a_part_of_all_the_damage() {
    let bow = |lines: &str| {
        let text = format!("Item Class: Bows\nRarity: Rare\nX\nFanatic Bow\n--------\nQuality: +20% (augmented)\n{lines}Critical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nItem Level: 80\n");
        rows(&parse(&text).unwrap()).into_iter().map(String::from).collect::<Vec<_>>()
    };
    let all = bow("Physical Damage: 56-98 (augmented)\nLightning Damage: 2-107 (lightning)\nChaos Damage: 28-64 (chaos)\n");
    assert_eq!(all[..3], ["Total DPS: 213", "Elemental DPS: 65", "Physical DPS: 92"]);
    assert_eq!(bow("Physical Damage: 56-98\nХаос: 28-64 (chaos)\n")[..2], ["Total DPS: 147", "Physical DPS: 92"], "in any language");
}

/// Trade finds no charm by what it does, which is told before its level.
#[test]
fn what_a_charm_does_is_no_modifier() {
    let charm = "Item Class: Charms\nRarity: Magic\nHearty Ruby Charm\n--------\nLasts 4.60 Seconds\nConsumes 20 of 60 Charges on use\nCurrently has 0 Charges\n+25% to Fire Resistance\n--------\nItem Level: 70\n--------\n{ Implicit Modifier }\nUsed when you take Fire damage from a Hit\n--------\n{ Prefix Modifier \"Hearty\" (Tier: 3) }\n56(50-60)% increased maximum Charges\n";
    let item = parse(charm).unwrap();
    assert_eq!(rows(&item)[..2], ["Used when you take Fire damage from a Hit", "56% increased maximum Charges"]);
    assert_eq!(item.gear().unwrap().modifiers.len(), 2);
}

/// The line has what was rolled, and the header how much more it gives.
#[test]
fn a_catalyst_adds_to_the_modifiers() {
    let ring = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\nQuality (Life Modifiers): +22% (augmented)\n--------\nItem Level: 79\n--------\n{ Prefix Modifier \"Fecund\" (Tier: 1) — Life — 22% Increased }\n+113(100-119) to maximum Life\n{ Suffix Modifier \"of Leeching\" (Tier: 2) — Life — 22% Increased }\nLeech 5.9(5-5.9)% of Physical Attack Damage as Life\n{ Suffix Modifier \"of X\" (Tier: 2) — Life — 22% Increased }\n+13(10-15) to Strength — Unscalable Value\n{ Suffix Modifier \"of Y\" (Tier: 2) — Cold }\n+20(16-20)% to Cold Resistance\n";
    let item = parse(ring).unwrap();
    let find = |part: &str| choice(&item).into_iter().find(|(text, ..)| text.contains(part)).unwrap_or_else(|| panic!("{part}"));
    assert_eq!(rows(&item)[3], "163 total maximum Life", "137 and twice 13");
    assert_eq!(find("maximum Life"), ("+137 to maximum Life", 13_700, Some(1)));
    assert_eq!(find("Leech"), ("Leech 7.19% of Physical Attack Damage as Life", 719, Some(2)));
    assert_eq!((find("Strength").1, find("to Cold").1), (1_300, 2_000));
    // The range gets more too, and the quality of a catalyst is not that of the ring.
    let gear = item.gear().unwrap();
    assert_eq!(gear.modifiers[0].stats[0].roll, Roll { value: 13_700, least: 12_200, most: 14_500 });
    assert_eq!((gear.facts.quality, gear.checks.len()), (0, 2));
}

#[test]
fn gear_is_read_in_other_languages() {
    let texts = [
        "Класс предмета: Кольца\nРедкость: Редкий\nПетля рун\nКольцо с рубином\n--------\nУровень предмета: 79\n--------\n{ Префикс \"Плодовитый\" (Ранг: 1) — Здоровье }\n+119(100-119) к максимуму здоровья\n",
        "Gegenstandsklasse: Ringe\nSeltenheit: Selten\nRunenschlinge\nRubinring\n--------\nGegenstandsstufe: 79\n--------\n{ Präfix-Modifikator \"Fruchtbarer\" (Rang: 1) — Leben }\n+119(100-119) zu maximalem Leben\n",
        "아이템 종류: 반지\n아이템 희귀도: 희귀\n룬 고리\n루비 반지\n--------\n아이템 레벨: 79\n--------\n{ 접두어 속성 부여 \"다산의\" (등급: 1) — 생명력 }\n생명력 최대치 +119(100-119)\n",
    ];
    for text in texts {
        let item = parse(text).unwrap_or_else(|| panic!("{text}"));
        assert_eq!((item.gear().unwrap().class.name(), item.mods), ("Rings", Some(1)));
        let gear = item.gear().unwrap();
        let life = &gear.modifiers[0];
        assert_eq!(
            (life.affix, life.tier, life.stats[0].roll),
            (Some(Affix::Prefix), Some(1), Roll { value: 11_900, least: 10_000, most: 11_900 })
        );
        assert_eq!((traits()[life.stats[0].place].ids[0].as_str(), gear.facts.level), ("explicit.stat_3299347043", 79), "{text}");
        assert_eq!(gear.kind, Some("Ruby Ring"), "{text}");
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
        let stat = item.gear().unwrap().modifiers[0].stats[0].clone();
        let known = &traits()[stat.place];
        ((known.ids.join(" "), known.lower_is_better), stat.roll.value)
    };
    let known = |ids: &str, is_low_good: bool, value: i32| ((ids.to_string(), is_low_good), value);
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
        let Some((place, value, _)) = traits::read(0, source, &text) else { continue };
        let is_known = traits()[place].lower_is_better || BAD.iter().any(|bad| text.contains(bad));
        assert!(value >= 0 || is_known, "{text}");
    }
}

/// One that was not identified still has its numbers.
#[test]
fn an_unidentified_item_has_no_rows() {
    let boots = "Item Class: Boots\nRarity: Rare\nDunerunner Sandals\n--------\nEnergy Shield: 58\n--------\nItem Level: 68\n--------\nUnidentified\n";
    let item = parse(boots).unwrap();
    assert_eq!((item.name.as_str(), item.unidentified, item.gear().unwrap().check().rows.len()), ("Dunerunner Sandals", true, 0));
}

fn unique(name: &str) -> Item {
    let all = include_str!("../../tests/unique_items.txt");
    let part = all.split("=== ").find_map(|part| part.split_once('\n').filter(|(known, _)| known.trim() == name));
    parse(part.unwrap_or_else(|| panic!("{name} is not in the file")).1).unwrap()
}

/// Trade is asked for the name and the type in English, whatever the language of the client is.
#[test]
fn a_unique_item_is_found_by_its_name() {
    let target = |name: &str| {
        let target = unique(name).target();
        (target.unique.unwrap_or_default().into_owned(), target.base.unwrap_or_default(), target.rarity)
    };
    let named = |name: &str, base: &'static str| (name.to_string(), base, "");
    assert_eq!(target("Focus"), named("The Eternal Spark", "Crystal Focus"));
    assert_eq!(target("Bow"), named("Quill Rain", "Runeforged Shortbow"));
    assert_eq!(target("Unusable"), named("Mask of the Sanguimancer", "Runemastered Face Mask"));
    assert_eq!(target("RussianRing"), named("Dream Fragments", "Sapphire Ring"));
    assert_eq!(target("GermanSpear"), named("Tangletongue", "Forked Spear"));
    // No rare item has this type.
    assert_eq!(target("Timeless"), named("Heroic Tragedy", "Timeless Jewel"));
    // Trade may know a new name before this version does, but only in English.
    assert_eq!(target("New"), named("Hands of Tomorrow", ""));
    let unnamed = |base: &'static str| (String::new(), base, "unique");
    assert_eq!(target("GermanNew"), unnamed("Ruby Ring"));
    assert_eq!((target("Unidentified"), target("UnidentifiedBelt")), (unnamed("Wrapped Sandals"), unnamed("Rawhide Belt")));
    // The same type, although only unique items have it.
    assert_eq!(target("UnidentifiedTimeless"), unnamed("Timeless Jewel"));
}

#[test]
fn a_unique_item_has_its_own_picture() {
    let picture = |name: &str| unique(name).picture();
    assert_eq!(picture("Mageblood"), Some("Belts/Uniques/Mageblood"));
    // Nobody can tell what is not identified, and of what is new only the type may be known.
    assert_eq!((picture("UnidentifiedBelt"), picture("New")), (Some("Belts/Basetypes/Belt01"), None));
}

/// The table tells only these two, and the rest is there to be looked at.
#[test]
fn a_listing_tells_its_level_and_its_quality() {
    let json = json!({
        "baseType": "Dragonscale Boots",
        "ilvl": 81,
        "properties": [{"name": "Boots", "values": []}, {"name": "[Quality]", "values": [["+20%", 1]]}],
        "explicitMods": [{"description": "30% increased Movement Speed", "mods": [{"tier": "P2"}]}],
    });
    let values: Vec<(String, i32)> = listed(&json).into_iter().map(|(measure, value)| (measure.key(), value)).collect();
    assert_eq!(values, [("ilvl".into(), 8_100), ("quality".into(), 2_000)]);
    assert_eq!(look_of(&json).unwrap().sections[2][0].tier, "P2");
    // Waystones and tablets are not looked at like this.
    assert_eq!(look_of(&json!({"baseType": "Waystone (Tier 15)", "explicitMods": ["x"]})), None);
}

#[test]
fn values_are_written_like_in_the_game() {
    let ring = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\n{ Prefix Modifier }\n-15(-20--10)% to Fire Resistance\n{ Prefix Modifier }\n-5% to Cold Resistance\n";
    assert_eq!(rows(&parse(ring).unwrap())[1], "-20% total Elemental Resistance");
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
        unknown.extend(item.gear().unwrap().unknown.iter().map(|(_, text)| format!("{kind} {text}")));
    }
    assert_eq!(unknown, Vec::<String>::new());
}

/// The same thing may be called otherwise on another item, or by an older version.
#[test]
fn what_was_chosen_on_another_item_is_found_here() {
    let text = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\n{ Prefix Modifier }\n+90 to maximum Life\n{ Suffix Modifier }\n+40% to Fire Resistance\n";
    let item = parse(text).unwrap();
    let like = |item: &Item, key: &str| {
        let gear = item.gear().unwrap();
        gear.like(key).map(|(row, way)| (gear.check().rows[row].text.clone(), gear.check().rows[row].ways[way].name))
    };
    let found = |text: &str| Some((text.to_string(), ""));
    assert_eq!(like(&item, "explicit.stat_3372524247"), found("40% total Elemental Resistance"));
    assert_eq!(like(&item, "explicit.stat_3299347043"), found("90 total maximum Life"));
    assert_eq!(like(&item, "pseudo.pseudo_total_resistance"), found("40% total Elemental Resistance"));
    assert_eq!((like(&item, "pseudo.pseudo_total_mana"), like(&item, "dps"), like(&item, "something new")), (None, None, None));
    let bow = "Item Class: Bows\nRarity: Rare\nX\nRider Bow\n--------\nPhysical Damage: 36-61\nAttacks per Second: 1.20\n";
    assert_eq!(like(&parse(bow).unwrap(), "dps"), found("Physical DPS: 69"));
    let cold = bow.replace("Attacks", "Cold Damage: 9-13\nAttacks") + "--------\n{ Prefix Modifier }\nAdds 9 to 13 Cold Damage\n";
    assert_eq!(like(&parse(&cold).unwrap(), "edps_cold"), Some(("Elemental DPS: 13".into(), "Cold")));
}

/// Whoever wants to use it needs the level, and that comes first in every language.
#[test]
fn the_level_somebody_needs_is_read() {
    let ring = |line: &str| {
        let text = format!("Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\n{line}\n--------\nItem Level: 60\n");
        parse(&text).unwrap().gear().unwrap().facts.needed_level
    };
    assert_eq!(
        (ring("Requires: Level 45"), ring("Requires: Level 90 (unmet), 125 (augmented) Int"), ring("Requires: 89 (unmet) Str")),
        (45, 90, 0)
    );
}

/// The words of the header stand in another order there, and the names in other quotation marks.
#[test]
fn headers_are_read_in_other_languages() {
    let modifier = |start: &str, header: &str, line: &str| {
        let text = format!("{start}\n--------\n{header}\n{line}\n");
        let gear = parse(&text).unwrap_or_else(|| panic!("{text}")).gear().unwrap().clone();
        let Modifier { source, affix, name, tier, .. } = gear.modifiers[0].clone();
        (source, affix, name, tier)
    };
    let (prefix, suffix) = (Some(Affix::Prefix), Some(Affix::Suffix));
    let spanish = "Clase de objeto: Anillos\nRareza: Raro\nX\nAnillo de rubí";
    let crafted =
        modifier(spanish, "{ Mod. de prefijo \"filoso\" de fabricación (Grado: 3) — Daño, Físico, Ataque }", "+152 a la vida máxima");
    assert_eq!(crafted, (Source::Crafted, prefix, "filoso".into(), Some(3)));
    let thai = "ชนิดไอเทม: แหวน\nความหายาก: แรร์\nX\nY";
    let fractured = modifier(thai, "{ ม็อดพรีฟิกซ์ \"Spectre's\" แตกร้าว (อันดับ: 5) — การหลบหลีก }", "X");
    assert_eq!(fractured, (Source::Fractured, prefix, "Spectre's".into(), Some(5)));
    let japanese = "アイテムクラス: 指輪\nレアリティ: レア\nX\nY";
    assert_eq!(
        modifier(japanese, "{ サフィックスモッド 「シュラインの」 (ティア: 1) }", "X"),
        (Source::Modifier, suffix, "シュラインの".into(), Some(1))
    );
    let french = "Classe d'objet: Bagues\nRareté: Rare\nX\nY";
    assert_eq!(
        modifier(french, "{ Modificateur de préfixe : « Toniques » (Palier : 9) — Vie }", "X"),
        (Source::Modifier, prefix, "Toniques".into(), Some(9))
    );
}

/// The Chinese client has a word between the least and the most damage.
#[test]
fn damage_is_read_in_chinese_too() {
    assert_eq!((damage("47 到 79"), damage("414-1,043 (augmented)"), damage("27-36 (fire), 9 到 13 (cold)")), (6_300, 72_850, 4_250));
    assert!(is_damage("28 到 64 (chaos)") && is_damage("28-64") && !is_damage("Level 5-9") && !is_damage("28"));
}

/// Nobody has seen what is there, but it takes its place.
#[test]
fn a_modifier_that_was_not_revealed_yet_is_told() {
    let ring = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\nItem Level: 70\n--------\n{ Prefix Modifier \"Veiled\" }\nDesecrated Prefix\n{ Prefix Modifier \"Fecund\" (Tier: 1) }\n+119(100-119) to maximum Life\n";
    let item = parse(ring).unwrap();
    let gear = item.gear().unwrap();
    assert_eq!((gear.facts.unrevealed, gear.unknown.len(), item.mods), (1, 0, Some(2)));
    let check = gear.check();
    assert!(check.rows.iter().all(|row| !row.is_on), "{:?}", check.rows);
    let chips: Vec<_> = check.chips.iter().map(|chip| (chip.name, chip.value, chip.is_on)).collect();
    assert_eq!(chips, [("Item Level:", Some(7_000), true), ("Unrevealed:", Some(100), false)]);
    assert_eq!(check.rows.last().unwrap().text, "4 Empty Modifier");
}

/// Every language has another separator in big numbers, and damage never has a part of one.
#[test]
fn big_numbers_are_read_in_every_language() {
    for text in ["414-1,043", "414-1.043", "414-1 043", "414-1\u{a0}043", "414-1\u{202f}043", "414-1’043", "414–1'043 (augmented)"] {
        assert_eq!(damage(text), 72_850, "{text}");
    }
    assert_eq!((damage("1.014-1.943"), damage("27-1.036 (fire), 9-13 (cold)")), (147_850, 54_250));
    assert_eq!((points("36 (fire)"), points("418"), points("1,04")), ((3_600, 2), (41_800, 3), (100, 1)));
}

/// `per 100 maximum Mana` is a part of the text.
#[test]
fn a_catalyst_adds_only_to_the_value() {
    let header = "{ Prefix Modifier \"X\" (Tier: 1) — Damage — 20% Increased }";
    let first = |line: &str| {
        let item = parse(&format!("Item Class: Amulets\nRarity: Rare\nX\nGold Amulet\n--------\n{header}\n{line}\n")).unwrap();
        let stat = item.gear().unwrap().modifiers[0].stats[0].clone();
        (stat.text, stat.roll.value, stat.roll.least, stat.roll.most)
    };
    assert_eq!(first("5(4-6)% increased Spell Damage per 100 maximum Mana").1, 600);
    let (text, value, ..) = first("59% increased Cold Damage if you've collected a Cold Infusion in the past 8 seconds");
    assert_eq!((text.as_str(), value), ("70% increased Cold Damage if you've collected a Cold Infusion in the past 8 seconds", 7_000));
    assert_eq!(first("30(25-35)% increased Spell Damage").1, 3_600);
}

/// On a Jewel it has another number on trade than on a Shield, and in the game the same words.
#[test]
fn mana_on_kill_is_found_on_a_jewel() {
    let ids = |header: &str| {
        let text = format!("Item Class: Jewels\nRarity: Rare\nX\nSapphire\n--------\n{header}\nRecover 2(1-2)% of maximum Mana on Kill\n");
        let gear = parse(&text).unwrap().gear().unwrap().clone();
        assert!(gear.unknown.is_empty());
        gear.modifiers[0].stats.iter().flat_map(|stat| traits()[stat.place].ids.clone()).collect::<Vec<_>>()
    };
    assert!(ids("{ Suffix Modifier \"X\" (Tier: 1) }").contains(&"explicit.stat_1604736568".to_string()));
    assert_eq!(ids("{ Desecrated Suffix Modifier \"X\" (Tier: 1) }"), ["desecrated.stat_1604736568"]);
}

/// Neither "Superior" nor the names of its modifiers belong to the type.
#[test]
fn the_type_is_told_alone() {
    let base = |class: &str, rarity: &str, name: &str| {
        let item = parse(&format!("Item Class: {class}\nRarity: {rarity}\n{name}\n--------\nItem Level: 60\n")).unwrap();
        let gear = item.gear().unwrap();
        assert_eq!(item.name, name);
        (gear.base.clone(), gear.kind)
    };
    assert_eq!(base("Jewels", "Magic", "Archer's Emerald of Menace"), ("Emerald".into(), Some("Emerald")));
    assert_eq!(base("Helmets", "Normal", "Superior Divine Crown"), ("Divine Crown".into(), Some("Divine Crown")));
    assert_eq!(base("Helmets", "Normal", "Superior Newest Crown"), ("Superior Newest Crown".into(), None));
}

/// Nobody can use a socket whose augment stays in it for ever.
#[test]
fn a_bound_augment_takes_its_socket() {
    let chip = |end: &str| {
        let runes = "Corrupting will always result in change (rune)\n1% increased Skill Speed for each Corrupted Item Equipped (rune)\n";
        let text = format!(
            "Item Class: Gloves\nRarity: Rare\nX\nY\n--------\nSockets: S{end}\n--------\nItem Level: 80\n--------\n{runes}--------\nCorrupted\n"
        );
        let item = parse(&text).unwrap();
        let chips = &item.gear().unwrap().check().chips;
        chips.iter().find(|chip| chip.name == "Sockets:").map(|chip| (chip.value, chip.is_on))
    };
    assert_eq!((chip(""), chip(" S")), (None, Some((Some(100), true))));
}

/// "Non-Damaging" has a hyphen and no minus.
#[test]
fn what_is_reduced_is_told_above_zero() {
    let text = "Item Class: Boots\nRarity: Rare\nX\nY\n--------\nItem Level: 80\n--------\n25% reduced Effect of Non-Damaging Ailments on you (rune)\n";
    let item = parse(text).unwrap();
    let row = item.gear().unwrap().check().rows.iter().find(|row| row.text.contains("Non-Damaging")).unwrap().clone();
    assert!(row.ways[0].extent.unwrap().is_reversed);
}

/// Other crossbows have nothing in common with it.
#[test]
fn a_cannon_is_only_like_other_cannons() {
    let text = "Item Class: Crossbows\nRarity: Rare\nX\nTrarthan Cannon\n--------\nPhysical Damage: 95-219\nAttacks per Second: 1.40\n--------\nItem Level: 60\n";
    let item = parse(text).unwrap();
    let gear = item.gear().unwrap();
    assert!(gear.has_only_type() && gear.checks.iter().all(|check| check.is_exact));
    let other = parse(&text.replace("Trarthan Cannon", "Siege Crossbow")).unwrap();
    assert!(!other.gear().unwrap().has_only_type() && !other.gear().unwrap().check().is_exact);
}
