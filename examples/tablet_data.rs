//! Writes `crates/item/src/tablets.txt`: the names, the pictures and the modifiers of all tablets in every
//! language of the game client, taken from the data of Exiled Exchange 2. Run it again when a new
//! league changes the tablets:
//!
//! `cargo run --example tablet_data -- <Exiled-Exchange-2>/renderer/public/data`
//!
//! A modifier that is not in `LABELS` gets a name made from its text, so the list below only has to
//! grow when that name is too clumsy.

use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::Path;

/// English comes first: its names are the ones trade uses.
const LANGUAGES: [&str; 10] = ["en", "ru", "ko", "cmn-Hant", "de", "es", "fr", "ja", "pt", "th"];

/// Modifiers of tablets whose text does not say that they are about maps.
const ALSO: [u32; 6] = [2065500219, 664606484, 3371085671, 3520418269, 3653794255, 1228222525];

/// Less is better: a cost, and the speed at which the fog leaves.
const LOWER_IS_BETTER: [u32; 4] = [1345835998, 2282052746, 1228222525, 3350944114];

/// Tablets have it with one value only, and the numbers in the data mean something else.
const WITHOUT_VALUE: [u32; 1] = [4256531808]; // "twice as likely to have Rewards"

/// These say that something increases, but the data calls them negative. (The Russian texts about
/// Verisium are the other way round in the game itself.)
const POSITIVE: [&str; 5] = [
    "マップのデリリウムの霧がスポーンさせる割れた鏡の破片の数が#%増加する",
    "マップでエクスペディションの爆発物の設置範囲が#%増加する",
    "地圖中的譫妄會增加#%玩家的譫妄程度",
    "#%增加包含的探險放置距離",
    "#% увеличение шанса появления ларцов",
];

/// Two letters for the columns and a short name for the rest: one of the numbers on trade → both.
const LABELS: [(u32, &str, &str); 119] = [
    // Every tablet
    (57434274, "XP", "Experience"),
    (1276056105, "GO", "Gold"),
    (2017682521, "PS", "Pack Size"),
    (2306002879, "IR", "Item Rarity"),
    (231864447, "RC", "Rare Chests"),
    (358129101, "AS", "Azmeri Spirits"),
    (395808938, "ES", "Essences"),
    (2839545956, "SC", "Summoning Circles"),
    (4142653832, "MR", "Monster Rarity"),
    (3793155082, "RM", "Rare Monsters"),
    (3873704640, "MM", "Magic Monsters"),
    (3550168289, "RE", "Rogue Exiles"),
    (2065500219, "ME", "Effectiveness"),
    (2777224821, "WS", "Waystones"),
    (1468737867, "SH", "Shrines"),
    (3240183538, "SB", "Strongboxes"),
    (3815617979, "A%", "Spirit Chance"),
    (1825943485, "E%", "Essence Chance"),
    (1352729973, "X%", "Exile Chance"),
    (689816330, "S%", "Shrine Chance"),
    (4279535856, "B%", "Strongbox Chance"),
    (267210597, "C%", "Circle Chance"),
    (588512487, "+M", "Random Modifiers"),
    (3371085671, "UM", "Unique Monster Mods"),
    // Overseer
    (3119172063, "BQ", "Boss Item Quantity"),
    (4255069232, "BR", "Boss Item Rarity"),
    (1457896329, "BW", "Boss Waystones"),
    (3860150265, "BX", "Boss Experience"),
    (1458461453, "BM", "Boss Modifiers"),
    (2588474575, "AH", "Azmeri Hunt"),
    // Delirium
    (3836551197, "SS", "Simulacrum Splinters"),
    (3962960008, "UB", "Unique Boss Chance"),
    (1769611692, "DE", "Deliriousness"),
    (3350944114, "FD", "Fog Dissipation"),
    (1174954559, "FT", "Fog Duration"),
    (900933517, "MS", "Mirror Shards"),
    (551040294, "FM", "Fracturing Mirrors"),
    (3465791711, "DP", "Delirium Pack Size"),
    (2323782229, "TP", "Timer Pause"),
    (1084853859, "EF", "Endless Fog"),
    // Abyss
    (1070816711, "AB", "Abysses"),
    (2890355696, "4A", "Four Abysses Chance"),
    (2789248444, "AM", "Abyssal Modifiers"),
    (1710200734, "DC", "Desecrated Currency"),
    (243380454, "AR", "Abyss Rare Monsters"),
    (4256531808, "PR", "Pit Rewards"),
    (664606484, "PE", "Pit Effectiveness"),
    (2722831300, "AD", "Abyssal Depths"),
    (944630113, "AQ", "Abyss Monsters"),
    (2741291867, "AO", "Abyssal Overrun"),
    // Breach
    (1210760818, "BP", "Breach Pack Size"),
    (2778285247, "HB", "Hiveblood"),
    (472809816, "WG", "Wombgifts"),
    (2889272422, "WL", "Wombgift Level"),
    (2895378479, "BE", "Breach Effectiveness"),
    (2433436306, "VX", "Vruun Chance"),
    (3762913035, "BA", "Breach Rare Monsters"),
    (2734787892, "HW", "Hive Waves"),
    (4104094246, "BT", "Breach Time"),
    // Expedition
    (2905096233, "ER", "Expedition Rarity"),
    (1083387327, "LB", "Logbooks"),
    (3039133122, "EA", "Explosive Area"),
    (1109460697, "VS", "Verisium Sentries"),
    (2852112245, "VR", "Vaal Relics"),
    (181823691, "BS", "Buried Strongboxes"),
    (1183698646, "IB", "Bosses in Ice"),
    (779964546, "DR", "Duplicated Runic"),
    (3653794255, "XR", "Extra Remnants"),
    (1640965354, "MK", "Runic Markers"),
    (3963944561, "FR", "First Runic Rare"),
    (3871299443, "RU", "Runic Modifiers"),
    (3520418269, "VE", "Verisium"),
    (144770454, "HL", "Half Life"),
    (2816104578, "RD", "Runic Duplicated"),
    // Ritual
    (1345835998, "DT", "Defer Cost"),
    (2282052746, "RT", "Reroll Cost"),
    (28208665, "SO", "Deferred Sooner"),
    (937291386, "F%", "Free Reroll Chance"),
    (120737942, "RR", "Rerolls"),
    (159726667, "TR", "Tribute"),
    (3979184174, "RV", "Revived Rare"),
    (1031644647, "MV", "Revived Magic"),
    (4219853180, "OM", "Omens"),
    (1228222525, "FC", "Favour Cost"),
    (2500154144, "2R", "Double Rerolls"),
    // Temple
    (3937291366, "BU", "Beacon Unique Chance"),
    (890040946, "BZ", "Beacon Pack Size"),
    (632698321, "BN", "Beacon Monsters"),
    (1359775981, "K%", "Beacon Packs Chance"),
    (3294218801, "BK", "Beacon Packs"),
    (2514439422, "BC", "Beacon Rare Chests"),
    (1940774881, "CR", "Crystals"),
    // The unique Irradiated Tablets, and what the maps can count as
    (3418590244, "TM", "Tower Maps"),
    (2371108370, "AI", "Adds Irradiation"),
    (3271982291, "WM", "Water Map"),
    (3517228691, "DM", "Desert Map"),
    (3160511599, "GM", "Grass Map"),
    (864099561, "FE", "Forest Map"),
    (1583884108, "MO", "Mountain Map"),
    (3755999954, "SW", "Swamp Map"),
    // Not on tablets at the moment
    (2390685262, "IQ", "Item Quantity"),
    (3732878551, "R+", "Rare Monster Mods"),
    (1314787770, "B1", "Boss Waystone Chance"),
    (360553763, "PD", "Pit Difficulty"),
    (624534143, "BL", "Breach Splinters"),
    (2224050171, "CH", "Clasped Hands"),
    (2504358770, "BF", "Breach Speed"),
    (1090596078, "BG", "Breach Magic Monsters"),
    (1653625239, "BI", "Breach Rare Monster"),
    (3049505189, "1B", "Extra Breach Chance"),
    (2440265466, "3B", "Three Breaches Chance"),
    (3428124128, "RP", "Reward Progress"),
    (1770833858, "XW", "Extra Reward Chance"),
    (3078574625, "EE", "Remnant Effect"),
    (1539368271, "PL", "Placement Range"),
    (3289828378, "ED", "Explosive Radius"),
    (2694800111, "EN", "Rare Expedition"),
    (4219583418, "AF", "Artifacts"),
    (3753446846, "EM", "Remnants"),
];

const IMAGES: &str = "https://web.poecdn.com";

fn read(folder: &Path, language: &str, file: &str) -> Vec<Value> {
    let path = folder.join(language).join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_else(|| panic!("{key} is missing in {value}"))
}

/// An entry may have variants for different items. On trade they are different modifiers, and in the
/// game they read the same.
fn variants(entry: &Value) -> Vec<&Value> {
    entry["stats"].as_array().map_or(vec![entry], |stats| stats.iter().collect())
}

fn ids(entry: &Value) -> Vec<u32> {
    let mut ids: Vec<u32> = Vec::new();
    for id in variants(entry).into_iter().flat_map(|v| v["trade"]["ids"]["explicit"].as_array()).flatten() {
        let number = id.as_str().and_then(|id| id.strip_prefix("explicit.stat_")).and_then(|n| n.parse().ok());
        ids.extend(number.filter(|n| !ids.contains(n)));
    }
    ids
}

fn is_about_maps(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|word| word == "Map" || word == "Maps")
}

/// `#% increased Pack Size in Map` → `increased Pack Size`
fn label_of(text: &str) -> String {
    text.replace('\n', " ").replace("#% ", "").replace("# ", "").replace(" in Map", "")
}

fn main() {
    let folder = std::env::args().nth(1).expect("the folder with the data of Exiled Exchange 2 is missing");
    let folder = Path::new(&folder);
    let mut out = String::from(
        "# Written by examples/tablet_data.rs from the data of Exiled Exchange 2 (MIT, see NOTICE.txt).\n\
         # base and unique: the picture, then the name in every language of the client.\n\
         # stat: numbers on trade, whether more is better, a code, a name, the English text, then all its\n\
         # forms in every language: + the text has the value, - the opposite value, = always this value.\n",
    );

    let items: Vec<Vec<Value>> = LANGUAGES.iter().map(|l| read(folder, l, "items.ndjson")).collect();
    let is_tablet = |item: &&Value| item["icon"].as_str().is_some_and(|icon| icon.contains("/PrecursorTablet"));
    for (kind, unique) in [("base", false), ("unique", true)] {
        for item in items[0].iter().filter(is_tablet).filter(|item| item["unique"].is_object() == unique) {
            let name = text(item, "refName");
            let picture = text(item, "icon").strip_prefix(IMAGES).expect("the picture is on another server");
            write!(out, "{kind}\t{picture}").unwrap();
            let mut names = Vec::new();
            for language in &items {
                let same = language.iter().find(|i| i["refName"] == name && i["unique"].is_object() == unique);
                names.push(text(same.unwrap_or_else(|| panic!("{name} is missing in one of the languages")), "name"));
            }
            writeln!(out, "\t{}", names.join("\t")).unwrap();
        }
    }

    let stats: Vec<Vec<Value>> = LANGUAGES.iter().map(|l| read(folder, l, "stats.ndjson")).collect();
    let mut used = BTreeSet::new();
    let mut written = BTreeSet::new();
    let mut count = 0;
    for entry in &stats[0] {
        let ids = ids(entry);
        let english = text(variants(entry)[0], "ref");
        let wanted = variants(entry).iter().any(|v| is_about_maps(text(v, "ref"))) || ids.iter().any(|id| ALSO.contains(id));
        if ids.is_empty() || !wanted {
            continue;
        }
        let known = LABELS.iter().find(|(id, ..)| ids.contains(id));
        let label = known.map_or_else(|| label_of(english), |(.., label)| label.to_string());
        let initials: String = label.split_whitespace().filter_map(|word| word.chars().next()).take(2).collect();
        let code = known.map_or(initials.to_uppercase(), |(_, code, _)| code.to_string());
        used.extend(known.map(|(id, ..)| *id));
        let better = if ids.iter().any(|id| LOWER_IS_BETTER.contains(id)) { "less" } else { "more" };
        let numbers: Vec<String> = ids.iter().map(u32::to_string).collect();
        writeln!(out, "stat\t{}\t{better}\t{code}\t{label}\t{}", numbers.join(","), english.replace('\n', "\\n")).unwrap();
        count += 1;

        let without_value = ids.iter().any(|id| WITHOUT_VALUE.contains(id));
        for language in &stats {
            // The languages do not always have the same variants.
            let same = language.iter().filter(|e| self::ids(e).iter().any(|id| ids.contains(id)));
            for matcher in same.flat_map(variants).flat_map(|v| v["matchers"].as_array()).flatten() {
                let string = text(matcher, "string").replace('\n', "\\n");
                let negative = matcher["negate"] == true && !POSITIVE.contains(&string.as_str());
                let kind = match (string.contains('#'), negative) {
                    (true, _) if without_value => continue,
                    (false, _) if without_value => "=1".to_string(),
                    (true, false) => "+".to_string(),
                    (true, true) => "-".to_string(),
                    (false, _) => format!("={}", matcher["value"].as_i64().unwrap_or(1)),
                };
                // Some languages have one entry for two old modifiers; the first of them gets it.
                if written.insert(string.clone()) {
                    writeln!(out, "{kind}\t{string}").unwrap();
                }
            }
        }
    }
    for (id, _, label) in LABELS {
        assert!(used.contains(&id), "{label} ({id}) is not in the data any more");
    }
    std::fs::write("crates/item/src/tablets.txt", &out).unwrap();
    println!("{count} modifiers, {} KB", out.len() / 1024);
}
