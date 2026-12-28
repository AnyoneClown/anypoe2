//! Writes the tables of `crates/item/src/gear/`: everything trade can search for on things to wear and to hold, how the
//! game writes it in every language of its client, the names of the classes of items, and all types with their pictures.
//! Run it again when a new league adds modifiers:
//!
//! `cargo run --example gear_data -- <Exiled-Exchange-2>/renderer/public/data <stats.json> <classes> <items.json> <bases.json>`
//!
//! `stats.json` is https://www.pathofexile.com/api/trade2/data/stats: it knows modifiers that are too new for anybody
//! else, but only in English. `classes` is a folder with `item_classes.min.json` of RePoE in every language,
//! https://repoe-fork.github.io/poe2, under the names that the folders of Exiled Exchange 2 have: `en.json`, `ru.json`.
//! `items.json` is https://www.pathofexile.com/api/trade2/data/items, and `bases.json` is `base_items.min.json` of RePoE.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::path::Path;

/// English comes first: trade knows only that.
const LANGUAGES: [&str; 10] = ["en", "ru", "ko", "cmn-Hant", "de", "es", "fr", "ja", "pt", "th"];

/// The classes of RePoE and what trade calls them.
const CLASSES: [(&str, &str); 37] = [
    ("Amulet", "accessory.amulet"),
    ("Belt", "accessory.belt"),
    ("Ring", "accessory.ring"),
    ("Body Armour", "armour.chest"),
    ("Boots", "armour.boots"),
    ("Buckler", "armour.buckler"),
    ("CrestShield", "armour.crestshield"),
    ("Focus", "armour.focus"),
    ("Gloves", "armour.gloves"),
    ("Helmet", "armour.helmet"),
    ("Quiver", "armour.quiver"),
    ("Targe", "armour.targe"),
    ("TowerShield", "armour.towershield"),
    ("UtilityFlask", "flask.charm"),
    ("LifeFlask", "flask.life"),
    ("ManaFlask", "flask.mana"),
    ("Jewel", "jewel"),
    ("Relic", "sanctum.relic"),
    ("Bow", "weapon.bow"),
    ("Claw", "weapon.claw"),
    ("Crossbow", "weapon.crossbow"),
    ("Dagger", "weapon.dagger"),
    ("Flail", "weapon.flail"),
    ("One Hand Axe", "weapon.oneaxe"),
    ("One Hand Mace", "weapon.onemace"),
    ("One Hand Sword", "weapon.onesword"),
    ("FishingRod", "weapon.rod"),
    ("Sceptre", "weapon.sceptre"),
    ("Spear", "weapon.spear"),
    ("Staff", "weapon.staff"),
    ("Talisman", "weapon.talisman"),
    ("TrapTool", "weapon.trap"),
    ("Wand", "weapon.wand"),
    ("Warstaff", "weapon.warstaff"),
    ("Two Hand Axe", "weapon.twoaxe"),
    ("Two Hand Mace", "weapon.twomace"),
    ("Two Hand Sword", "weapon.twosword"),
];

/// The labels in the copied text that tell something about such items, as Exiled Exchange 2 calls them.
const LABELS: [&str; 35] = [
    "ITEM_CLASS",
    "ITEM_LEVEL",
    "QUALITY",
    "SOCKETS",
    "PHYSICAL_DAMAGE",
    "ELEMENTAL_DAMAGE",
    "FIRE_DAMAGE",
    "COLD_DAMAGE",
    "LIGHTNING_DAMAGE",
    "CRIT_CHANCE",
    "ATTACK_SPEED",
    "RELOAD_SPEED",
    "ARMOUR",
    "EVASION",
    "ENERGY_SHIELD",
    "RUNIC_WARD",
    "BLOCK_CHANCE",
    "BASE_SPIRIT",
    "CANNOT_USE_ITEM",
    "IMPLICIT_MODIFIER",
    "ENCHANT_MODIFIER",
    "CORRUPTED_IMPLICIT",
    "PREFIX_MODIFIER",
    "SUFFIX_MODIFIER",
    "FRACTURED_MODIFIER",
    "DESECRATED_MODIFIER",
    "CRAFTED_MODIFIER",
    "REQUIRES",
    "MIRRORED",
    "SANCTIFIED",
    "DOUBLE_CORRUPTED",
    "UNMODIFIABLE",
    "VEILED_PREFIX",
    "VEILED_SUFFIX",
    "VAAL_UNIQUE_MODIFIER",
];

/// The groups of trade and the letters that stand for them in the table. Sums are not in the text of an item.
const GROUPS: [(&str, char); 9] = [
    ("explicit", 'e'),
    ("fractured", 'f'),
    ("desecrated", 'd'),
    ("crafted", 'c'),
    ("implicit", 'i'),
    ("rune", 'r'),
    ("enchant", 'n'),
    ("skill", 's'),
    ("sanctum", 'x'),
];

const OPPOSITES: [(&str, &str); 4] = [("increased", "reduced"), ("reduced", "increased"), ("more", "less"), ("less", "more")];

/// The numbers of what is good to have little of, although Exiled Exchange 2 says otherwise.
const LESS_IS_BETTER: [u32; 22] = [
    165746512,  // Slowing Potency of Debuffs on You, with a bonded rune
    199414195,  // Rare Monsters deal more Damage, on a relic like the next four
    1890519597, // Monsters
    2207905451, // Bosses
    3554921410, // Traps
    3909654181, // Monsters are faster
    227374493,  // Movement Speed Penalty while Readied
    548070846,  // Ailments on you
    589270455,  // the delay of Curse zones
    752930724,  // Attribute Requirements of the Equipment and the Gems
    978111083,  // Slowing Potency of Debuffs on You, on a relic
    1279298634, // Non-Damaging Ailments on you, with a bonded rune
    1519474779, // and without
    1427421137, // resistances of Enemies in your Storms
    1772929282, // and of those you Curse
    2135541924, // Critical Hits against you, in a Radius
    4270096386, // and everywhere
    2580617872, // Slowing Potency of Debuffs on You, in a Radius
    3144895835, // Bleeding on You
    3301100256, // Poison on you
    3370077792, // Life Regeneration of Enemies
    3441651621, // Physical Damage taken from Attack Hits
];

/// Trade says itself that these are reduced, and so counts what is reduced as more. Exiled Exchange 2 does not tell.
const REDUCED: [u32; 3] = [
    2712223935, // Armour Break taken
    3407849389, // effect of Curses on you
    3839676903, // Slowing Potency of Debuffs on You if you've used a Charm Recently
];
/// The first is for all attacks and the second for the weapon it is on. Some languages have the same words for both, and
/// no item has both, so they are one here as in the game.
const TWINS: [[u32; 2]; 5] = [
    [2557965901, 55876295],   // Life leeched
    [707457662, 669069897],   // Mana leeched
    [239367161, 791928121],   // Stun Buildup
    [2174054121, 1519615863], // Bleeding
    [1030153674, 1604736568], // Mana recovered on Kill, which is another one on a Jewel
];

const HEAD: &str = "# Written by examples/gear_data.rs from the data of Exiled Exchange 2 (MIT, see NOTICE.txt)";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn json(path: &Path) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Everything that reads the same in the game. On trade it may have several numbers: a local modifier of a weapon and
/// one for all attacks, for example. An item can have only one of them, so a search asks for any.
#[derive(Default)]
struct Trait {
    ids: BTreeSet<String>,
    english: String,
    lower_is_better: bool,
    /// Its values are so small that a part of one counts.
    counts_parts: bool,
    /// It allocates a passive skill that players pay for.
    is_dear: bool,
    /// In every language: `+` the text has the value, `-` the opposite value, `=` always this value.
    forms: [Vec<String>; LANGUAGES.len()],
}

fn variants(entry: &Value) -> Vec<&Value> {
    entry["stats"].as_array().map_or(vec![entry], |stats| stats.iter().collect())
}

/// The numbers of a variant on trade, apart from the sums.
fn ids(variant: &Value) -> impl Iterator<Item = &str> {
    let groups = variant["trade"]["ids"].as_object().into_iter().flatten().filter(|(group, _)| *group != "pseudo");
    groups.flat_map(|(_, ids)| ids.as_array().into_iter().flatten().filter_map(Value::as_str))
}

/// Waystones and tablets are not for wearing.
fn is_about_maps(entry: &Value, variant: &Value) -> bool {
    entry["fromAreaMods"] == true || variant["fromAreaMods"] == true || about_maps(variant["ref"].as_str().unwrap_or_default())
}

/// The numbers of a variant that are of use here. Of what changes a map only a relic can have something: the map of a
/// trial.
fn known_ids(entry: &Value, variant: &Value, in_words: &BTreeMap<String, String>) -> BTreeSet<String> {
    let is_map = is_about_maps(entry, variant);
    ids(variant).filter(|id| in_words.contains_key(*id) && (!is_map || is_of_a_relic(id))).map(String::from).collect()
}

fn is_one_of(ids: &BTreeSet<String>, numbers: &[u32]) -> bool {
    ids.iter().any(|id| numbers.iter().any(|number| token(id).0 == number.to_string()))
}

fn is_of_a_relic(id: &str) -> bool {
    id.starts_with("sanctum.")
}

fn about_maps(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|word| word == "Map" || word == "Maps")
}

/// One form of the text of a modifier, for a line of the table.
fn form(matcher: &Value, text: &str, is_inverted: bool) -> String {
    // The Portuguese texts have marks that nobody sees, and the copied ones lose them.
    let text = text.replace('\n', "\\n").replace('\u{200b}', "");
    let sign = if is_inverted { -1 } else { 1 };
    match (text.contains('#'), (matcher["negate"] == true) != is_inverted) {
        (true, false) => format!("+{text}"),
        (true, true) => format!("-{text}"),
        (false, _) => format!("={}\t{text}", matcher["value"].as_i64().unwrap_or(1) * sign),
    }
}

/// The text a matcher has in the usual copy of an item, and the one it has when the game tells the ranges too.
fn texts(matcher: &Value) -> impl Iterator<Item = &str> {
    ["string", "advanced"].into_iter().filter_map(|key| matcher[key].as_str())
}

/// The numbers of the emotions a passive skill needs: these three cost more than the others.
fn is_dear(matcher: &Value) -> bool {
    let mut needed = matcher["oils"].as_str().unwrap_or_default().split(',');
    needed.any(|number| matches!(number, "9" | "11" | "12"))
}

/// `enchant.stat_2954116742|57190` → `2954116742|57190` and `n`
fn token(id: &str) -> (String, char) {
    let (group, name) = id.split_once('.').unwrap_or_else(|| panic!("{id} has no group"));
    let letter = GROUPS.iter().find(|(known, _)| *known == group).unwrap_or_else(|| panic!("{id} is of a new group")).1;
    (name.strip_prefix("stat_").unwrap_or(name).into(), letter)
}

/// Where an item can have it from. What was fractured, desecrated or crafted is an explicit modifier like the others.
fn sources(ids: &BTreeSet<String>) -> BTreeSet<char> {
    let letter = |id: &String| match token(id).1 {
        'f' | 'd' | 'c' => 'e',
        letter => letter,
    };
    ids.iter().map(letter).collect()
}

/// Whether nothing else from one of these sources reads like that.
fn is_new(seen: &mut HashMap<String, BTreeSet<char>>, sources: &BTreeSet<char>, form: &str) -> bool {
    let text = form.split_once('\t').map_or(&form[1..], |(_, text)| text);
    let known = seen.entry(text.to_lowercase()).or_default();
    let is_new = !sources.is_subset(known);
    known.extend(sources);
    is_new
}

/// Every type that is on trade: its class, its picture in the files of the game, and its name in every language.
fn types(data: &Path, trade: &Value, bases: &Value) -> String {
    let mut out = format!("{HEAD}, RePoE and trade.\n# The class on trade, the picture, the name in every language if it is known.\n");
    let names = LANGUAGES.map(|language| -> HashMap<String, String> {
        let text = read(&data.join(language).join("items.ndjson"));
        let all = text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()).filter(|item| item["namespace"] == "ITEM");
        all.filter_map(|item| Some((item["refName"].as_str()?.into(), item["name"].as_str()?.into()))).collect()
    });
    let class = |base: &Value| CLASSES.iter().find(|(class, _)| base["item_class"] == *class).map(|(_, category)| *category);
    let mut known: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
    for base in bases.as_object().unwrap().values().filter(|base| base["release_state"] == "released") {
        let picture = base["visual_identity"]["dds_file"].as_str().and_then(|path| path.strip_prefix("Art/2DItems/")?.strip_suffix(".dds"));
        if let (Some(name), Some(class), Some(picture)) = (base["name"].as_str(), class(base), picture) {
            known.entry(name).or_insert((class, picture));
        }
    }
    let entries = trade["result"].as_array().unwrap().iter().flat_map(|group| group["entries"].as_array().unwrap());
    let types: BTreeSet<&str> = entries.filter(|entry| entry["name"].is_null()).filter_map(|entry| entry["type"].as_str()).collect();
    for (name, (class, picture)) in types.into_iter().filter_map(|name| Some((name, known.get(name)?))) {
        let others = names[1..].iter().map(|names| names.get(name).filter(|other| *other != name).map_or("", String::as_str));
        writeln!(out, "{class}\t{picture}\t{name}\t{}", others.collect::<Vec<_>>().join("\t")).unwrap();
    }
    out
}

fn label(strings: &str, key: &str) -> String {
    let start = format!("  {key}: '");
    let line = strings.lines().find_map(|line| line.strip_prefix(start.as_str())).unwrap_or_else(|| panic!("no {key}"));
    let text = line.trim_end().trim_end_matches(',').strip_suffix('\'').unwrap_or_else(|| panic!("{key} is written in another way"));
    text.replace("\\'", "'").trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '：' | '«')).trim_start().into()
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [data, stats, classes, items, bases] = arguments.as_slice() else { panic!("two folders and three files are needed") };
    let (data, classes) = (Path::new(data), Path::new(classes));
    let folder = Path::new("crates/item/src/gear");
    std::fs::create_dir_all(folder).unwrap();

    // The names of the classes and the labels.
    let strings = LANGUAGES.map(|language| read(&data.join(language).join("client_strings.js")));
    let names = LANGUAGES.map(|language| json(&classes.join(format!("{language}.json"))));
    let mut out = format!(
        "{HEAD} and RePoE.\n# label or class: its name there, or its category on trade, then what the game writes in every language.\n"
    );
    for key in LABELS {
        writeln!(out, "label\t{key}\t{}", strings.each_ref().map(|s| label(s, key)).join("\t")).unwrap();
    }
    for (class, category) in &CLASSES {
        let name = |all: &Value| all[class]["name"].as_str().unwrap_or_else(|| panic!("{class} has no name")).trim().to_string();
        writeln!(out, "class\t{category}\t{}", names.each_ref().map(name).join("\t")).unwrap();
    }
    std::fs::write(folder.join("names.txt"), &out).unwrap();
    std::fs::write(folder.join("bases.txt"), types(data, &json(Path::new(items)), &json(Path::new(bases)))).unwrap();

    // What trade can search for, in its own words.
    let trade = json(Path::new(stats));
    let mut in_words: BTreeMap<String, String> = BTreeMap::new();
    for entry in trade["result"].as_array().unwrap().iter().flat_map(|group| group["entries"].as_array().unwrap()) {
        let (id, text) = (entry["id"].as_str().unwrap(), entry["text"].as_str().unwrap());
        if !id.starts_with("pseudo.") && (is_of_a_relic(id) || !about_maps(text)) {
            // In the game nothing tells whether it is about this item only.
            in_words.insert(id.into(), text.replace(" (Local)", "").replace(" (Global)", ""));
        }
    }

    // How the game writes it.
    let entries = LANGUAGES.map(|name| -> Vec<Value> {
        read(&data.join(name).join("stats.ndjson")).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    });
    let mut traits: Vec<Trait> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    for (language, entries) in entries.iter().enumerate() {
        for entry in entries {
            let has_options = entry["trade"]["option"] == true;
            let matchers = |variant: &Value| variant["matchers"].as_array().cloned().unwrap_or_default();
            // With options every text is a modifier of its own.
            let parts: Vec<(&Value, BTreeSet<String>, Vec<Value>)> = if has_options {
                let with = |matcher: Value| {
                    let all = ids(entry).map(|id| format!("{id}|{}", matcher["value"])).filter(|id| in_words.contains_key(id));
                    (entry, all.collect(), vec![matcher])
                };
                matchers(entry).into_iter().map(with).collect()
            } else {
                variants(entry).into_iter().map(|variant| (variant, known_ids(entry, variant, &in_words), matchers(variant))).collect()
            };
            for (variant, mut ids, matchers) in parts.into_iter().filter(|(_, ids, _)| !ids.is_empty()) {
                let (is_inverted, is_reduced) = (variant["trade"]["inverted"] == true, is_one_of(&ids, &REDUCED));
                let twin = |id: &String| TWINS.iter().find(|pair| pair.iter().any(|number| token(id).0 == number.to_string()));
                if let Some(pair) = ids.iter().find_map(twin) {
                    ids.extend(in_words.keys().filter(|id| twin(id) == Some(pair)).cloned());
                }
                let mut places: BTreeSet<usize> = ids.iter().filter_map(|id| place.get(id).copied()).collect();
                if language == 0 && places.is_empty() {
                    let english = in_words[ids.first().unwrap()].clone();
                    let lower_is_better = is_one_of(&ids, &LESS_IS_BETTER) || (variant["better"] == -1) != is_inverted;
                    // One that is only about the item it is on, and one for everything, read the same: see `Trait`.
                    let same = traits.iter().position(|t| t.english == english).unwrap_or(traits.len());
                    if same == traits.len() {
                        traits.push(Trait { ids: BTreeSet::new(), english, ..Trait::default() });
                    }
                    traits[same].lower_is_better |= lower_is_better;
                    traits[same].counts_parts |= !matches!(variant["dp"], Value::Null | Value::Bool(false));
                    traits[same].is_dear |= matchers.iter().any(is_dear);
                    places.insert(same);
                }
                for i in places {
                    if language == 0 {
                        place.extend(ids.iter().map(|id| (id.clone(), i)));
                        traits[i].ids.extend(ids.iter().cloned());
                    }
                    // The text of a value is marked as that of the opposite one by mistake, if a language has only this one
                    // and English has the value itself.
                    let has_value = |matcher: &&Value| texts(matcher).any(|text| text.contains('#'));
                    let is_slip = language > 0
                        && !is_inverted
                        && matchers.iter().filter(has_value).all(|matcher| matcher["negate"] == true)
                        && traits[i].forms[0].iter().any(|form| form.starts_with('+'));
                    for matcher in &matchers {
                        for text in texts(matcher) {
                            let form = if has_options {
                                format!("=1\t{}", text.replace('\n', "\\n"))
                            } else {
                                form(matcher, text, is_inverted || is_reduced || is_slip && text.contains('#'))
                            };
                            if !traits[i].forms[language].contains(&form) {
                                traits[i].forms[language].push(form);
                            }
                        }
                    }
                }
            }
        }
    }

    // What only trade knows so far. The same words are the same modifier.
    let mut new: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for (id, text) in in_words.iter().filter(|(id, _)| !place.contains_key(*id)) {
        new.entry(text).or_default().insert(id.clone());
    }
    let added = new.len();
    for (text, ids) in new {
        let known = traits.iter_mut().find(|t| t.english == text);
        if let Some(known) = known {
            known.ids.extend(ids);
            continue;
        }
        let form =
            if text.contains('#') { format!("+{}", text.replace('\n', "\\n")) } else { format!("=1\t{}", text.replace('\n', "\\n")) };
        let mut forms: [Vec<String>; LANGUAGES.len()] = Default::default();
        forms[0].push(form);
        traits.push(Trait { ids, english: text.into(), forms, ..Trait::default() });
    }
    traits.sort_by(|a, b| a.english.cmp(&b.english).then_with(|| a.ids.cmp(&b.ids)));

    // One text must not lead to two places, unless the item tells where it comes from.
    for language in 0..LANGUAGES.len() {
        let mut seen: HashMap<String, BTreeSet<char>> = HashMap::new();
        for t in &mut traits {
            let sources = sources(&t.ids);
            t.forms[language].retain(|form| is_new(&mut seen, &sources, form));
        }
        if language > 0 {
            continue;
        }
        // Trade may have other words for one of the numbers, and on a relic the game writes these.
        for t in &mut traits {
            for id in &t.ids {
                let text = in_words[id].replace('\n', "\\n");
                let form = if text.contains('#') { format!("+{text}") } else { format!("=1\t{text}") };
                if !t.forms[0].iter().any(|known| known[1..] == form[1..]) && is_new(&mut seen, &sources(&[id.clone()].into()), &form) {
                    t.forms[0].push(form);
                }
            }
        }
        // Some texts have the singular where the game counts.
        for t in &mut traits {
            let counted: Vec<String> = t.forms[0].iter().map(|form| form.replace("# charge ", "# charges ")).collect();
            let sources = sources(&t.ids);
            t.forms[0].extend(counted.into_iter().filter(|form| is_new(&mut seen, &sources, form)));
        }
        // The game writes the opposite of an increase too, although trade knows only negative increases.
        for t in traits.iter_mut().filter(|t| !t.forms[0].is_empty()) {
            let sources = sources(&t.ids);
            let opposite = |form: &String| {
                let (sign, text) = form.split_at(1);
                let other = match sign {
                    "+" => "-",
                    "-" => "+",
                    _ => return None,
                };
                let (word, opposite) = OPPOSITES.iter().find(|(word, _)| text.contains(word))?;
                Some(format!("{other}{}", text.replacen(word, opposite, 1)))
            };
            let opposites: Vec<String> = t.forms[0].iter().filter_map(opposite).collect();
            t.forms[0].extend(opposites.into_iter().filter(|form| is_new(&mut seen, &sources, form)));
        }
    }

    let mut out = format!(
        "{HEAD} and of trade.\n\
         # The numbers on trade and the letters of the groups that have them, some marks, the English text. The marks: - less is better,\n\
         # . a part of one counts, ! a passive skill players pay for. How the game writes it is in the file of the language: the texts\n\
         # of the first one here come before its first empty line.\n"
    );
    for t in &traits {
        let mut tokens: BTreeMap<String, String> = BTreeMap::new();
        for (name, letter) in t.ids.iter().map(|id| token(id)) {
            tokens.entry(name).or_default().push(letter);
        }
        let tokens: Vec<String> = tokens.into_iter().map(|(name, letters)| format!("{name}:{letters}")).collect();
        let marks = [(t.lower_is_better, '-'), (t.counts_parts, '.'), (t.is_dear, '!')];
        let marks: String = marks.into_iter().filter(|(on, _)| *on).map(|(_, mark)| mark).collect();
        writeln!(out, "{}\t{marks}\t{}", tokens.join(" "), t.english.replace('\n', "\\n")).unwrap();
    }
    std::fs::write(folder.join("traits.txt"), &out).unwrap();
    let mut size = out.len();
    for (language, name) in LANGUAGES.iter().enumerate() {
        let mut out = String::new();
        for t in &traits {
            t.forms[language].iter().for_each(|form| writeln!(out, "{form}").unwrap());
            out.push('\n');
        }
        size += out.len();
        std::fs::write(folder.join(format!("{name}.txt")), out).unwrap();
    }
    let ids: usize = traits.iter().map(|t| t.ids.len()).sum();
    println!("{} modifiers with {ids} numbers on trade, {added} texts only trade knows, {} KB", traits.len(), size / 1024);
}
