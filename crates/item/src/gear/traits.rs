//! Everything trade can search for on things to wear and to hold, and how the game writes it. The tables are written
//! by `examples/gear_data.rs`.
//!
//! Values are kept in hundredths, because some of them are as small as `+1.52% to Critical Hit Chance`.

use super::names::LANGUAGES;
use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("traits.txt");
/// The texts of each language. Only those of the player's client and the English ones of trade are ever read.
const TEXTS: [&str; LANGUAGES] = [
    include_str!("en.txt"),
    include_str!("ru.txt"),
    include_str!("ko.txt"),
    include_str!("cmn-Hant.txt"),
    include_str!("de.txt"),
    include_str!("es.txt"),
    include_str!("fr.txt"),
    include_str!("ja.txt"),
    include_str!("pt.txt"),
    include_str!("th.txt"),
];

/// Where an item has something from. The same words are another thing on trade when they come from somewhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The numbers above its modifiers, such as its damage.
    Property,
    /// What several of its modifiers give together.
    Sum,
    /// The prefixes and suffixes. Trade finds with them also what was fractured, desecrated or crafted.
    Modifier,
    /// Only what was fractured, and so on: that matters to whoever wants to craft with it.
    Fractured,
    Desecrated,
    Crafted,
    /// Those of a relic, which has modifiers of its own.
    Relic,
    Implicit,
    Skill,
    Rune,
    Enchant,
    /// Nothing the item has, but how it is searched for.
    Choice,
}

impl Source {
    /// The prefixes and suffixes, whatever was done to them.
    pub fn is_affix(self) -> bool {
        matches!(self, Self::Modifier | Self::Fractured | Self::Desecrated | Self::Crafted | Self::Relic)
    }
}

/// How exact the value of something is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Digits {
    /// A part of one does not matter, unless the game writes one.
    #[default]
    Whole,
    /// The smaller the value is, the more of its digits count.
    Few,
    Two,
}

/// Something trade can search for.
#[derive(Debug)]
pub struct Trait {
    /// What trade calls it. Of several numbers an item can have only one, and any of them will do.
    pub ids: Vec<String>,
    pub source: Source,
    /// In English, with `#` in place of the value: `+#% to Fire Resistance`.
    pub text: String,
    pub lower_is_better: bool,
    /// `false`: an item either has it or does not. Trade may know a value that it does not write: "Loads an additional bolt".
    pub has_value: bool,
    /// Another value is something else, and neither better nor worse.
    pub is_exact: bool,
    pub digits: Digits,
    /// It allocates a passive skill that players pay for.
    pub is_dear: bool,
    /// The modifiers that read the same have the same one here, wherever they come from.
    pub(super) line: Option<usize>,
}

impl Trait {
    /// What every item has and hardly anybody looks for.
    pub fn is_minor(&self) -> bool {
        self.is_threshold() || self.source == Source::Property && self.ids[0] == "quality"
    }

    /// The level and the sockets of an item. A little less of them is not almost as good: it allows something else.
    pub fn is_threshold(&self) -> bool {
        self.source == Source::Property && matches!(self.ids[0].as_str(), "ilvl" | "total_augment_sockets")
    }
}

/// The numbers above the modifiers: the filter of trade, what it is called, whether less is better, and how exact it is.
pub(super) const PROPERTIES: [(&str, &str, bool, Digits); 15] = [
    ("dps", "Total DPS: #", false, Digits::Whole),
    ("pdps", "Physical DPS: #", false, Digits::Whole),
    ("edps", "Elemental DPS: #", false, Digits::Whole),
    ("aps", "Attacks per Second: #", false, Digits::Few),
    ("crit", "Critical Hit Chance: #%", false, Digits::Two),
    ("reload_time", "Reload Time: #", true, Digits::Few),
    ("ar", "Armour: #", false, Digits::Whole),
    ("ev", "Evasion Rating: #", false, Digits::Whole),
    ("es", "Energy Shield: #", false, Digits::Whole),
    ("ward", "Runic Ward: #", false, Digits::Whole),
    ("block", "Block Chance: #%", false, Digits::Whole),
    ("spirit", "Spirit: #", false, Digits::Whole),
    ("rune_sockets", "Sockets: #", false, Digits::Whole),
    ("ilvl", "Item Level: #", false, Digits::Whole),
    ("quality", "Quality: #", false, Digits::Whole),
];

/// How a search can differ from the usual one: the name of the way, what it is called, and whether less is better. They
/// are kept in the same files as the modifiers, so the names never change.
pub(super) const CHOICES: [(&str, &str, bool); 36] = [
    // The type of the item instead of anything of its class.
    ("exact_type", "This type only", false),
    // The preset for whoever buys it to craft with it.
    ("base_item", "Base item", false),
    // The label says the opposite of what the item is.
    ("other_corruption", "The other corruption", false),
    ("not_mirrored", "Not Mirrored", false),
    ("not_sanctified", "Not Sanctified", false),
    ("only_magic", "Magic", false),
    ("only_normal", "Normal", false),
    ("unidentified", "Unidentified", false),
    ("unidentified_tier", "Unidentified Tier: #", false),
    ("lvl", "Req. Level: #", true),
    ("pseudo.pseudo_number_of_unrevealed_mods", "Unrevealed: #", false),
    // The damage of one element, and of no other.
    ("edps_fire", "Elemental DPS: #", false),
    ("edps_cold", "Elemental DPS: #", false),
    ("edps_lightning", "Elemental DPS: #", false),
    ("no_cannon", "Cannot load or fire Ammunition", false),
    ("pseudo.pseudo_number_of_empty_affix_mods", "# Empty Modifier", false),
    ("pseudo.pseudo_number_of_empty_prefix_mods", "# Empty Modifier", false),
    ("pseudo.pseudo_number_of_empty_suffix_mods", "# Empty Modifier", false),
    // How the seller sells it, when it was listed, and what for: instead of what the settings say.
    ("status_available", "Instant or Online", false),
    ("status_securable", "Instant", false),
    ("status_online", "Online", false),
    ("status_any", "Offline & Online", false),
    ("listed_any", "Listed: Any Time", false),
    ("listed_1day", "1 Day Ago", false),
    ("listed_3days", "3 Days Ago", false),
    ("listed_1week", "1 Week Ago", false),
    ("listed_2weeks", "2 Weeks Ago", false),
    ("listed_1month", "1 Month Ago", false),
    ("listed_2months", "2 Months Ago", false),
    ("price_exalted", "Exalted Orbs", false),
    ("price_chaos", "Chaos Orb", false),
    ("price_divine", "Divine Orb", false),
    ("price_exalted_divine", "Ex/Div Orbs", false),
    // These two belong to nothing that is searched for any more, but older files may still have them.
    ("pseudo.pseudo_total_resistance", "+#% total Resistance", false),
    ("pseudo.pseudo_total_attributes", "+# total to Attributes", false),
    ("total_augment_sockets", "Sockets: #", false),
];

const FIRE: u32 = 3372524247;
const COLD: u32 = 4220027924;
const LIGHTNING: u32 = 1671376347;
const CHAOS: u32 = 2923486259;
const ELEMENTAL: u32 = 2901986750;
const FIRE_COLD: u32 = 2915988346;
const FIRE_LIGHTNING: u32 = 3441501978;
const COLD_LIGHTNING: u32 = 4277795662;
const FIRE_CHAOS: u32 = 378817135;
const COLD_CHAOS: u32 = 3393628375;
const LIGHTNING_CHAOS: u32 = 3465022881;
const LIFE: u32 = 3299347043;
const MANA: u32 = 1050105434;
const STRENGTH: u32 = 4080418644;
const DEXTERITY: u32 = 3261801346;
const INTELLIGENCE: u32 = 328541901;
const ATTRIBUTES: u32 = 1379411836;
const STRENGTH_DEXTERITY: u32 = 538848803;
const STRENGTH_INTELLIGENCE: u32 = 1535626285;
const DEXTERITY_INTELLIGENCE: u32 = 2300185227;
/// Of the item itself, and of whoever wears it.
const SHIELD: [u32; 2] = [4052037485, 3489782002];
const MORE_SHIELD: u32 = 2482852589;
const SPEED: u32 = 2250533757;

/// What a modifier does for the numbers above it: so much is added, or so many percent more.
pub(super) struct Makes {
    pub flat: &'static [u32],
    pub more: &'static [u32],
}

const MORE_ARMOUR_SHIELD: u32 = 3321629045;
const MORE_ARMOUR_EVASION: u32 = 2451402625;
const MORE_EVASION_SHIELD: u32 = 1999113824;
const MORE_DEFENCES: u32 = 3523867985;
pub(super) const ARMOUR: Makes =
    Makes { flat: &[3484657501, 809229260], more: &[1062208444, 2866361420, MORE_ARMOUR_SHIELD, MORE_ARMOUR_EVASION, MORE_DEFENCES] };
pub(super) const EVASION: Makes =
    Makes { flat: &[2144192055, 53045048], more: &[124859000, 2106365538, MORE_ARMOUR_EVASION, MORE_EVASION_SHIELD, MORE_DEFENCES] };
pub(super) const ENERGY_SHIELD: Makes =
    Makes { flat: &SHIELD, more: &[4015621042, MORE_ARMOUR_SHIELD, MORE_EVASION_SHIELD, MORE_DEFENCES] };
pub(super) const WARD: Makes = Makes { flat: &[3336230913, 774059442], more: &[830161081] };
pub(super) const BLOCK: Makes = Makes { flat: &[], more: &[2481353198, 4147897060] };
pub(super) const PHYSICAL: Makes = Makes { flat: &[1940865751], more: &[1509134228] };
pub(super) const FIRE_DAMAGE: Makes = Makes { flat: &[709508406], more: &[] };
pub(super) const COLD_DAMAGE: Makes = Makes { flat: &[1037193709], more: &[] };
pub(super) const LIGHTNING_DAMAGE: Makes = Makes { flat: &[3336890334], more: &[] };
pub(super) const ATTACK_SPEED: Makes = Makes { flat: &[], more: &[210067635, 681332047] };
pub(super) const CRIT_CHANCE: Makes = Makes { flat: &[518292764], more: &[2375316951, 587431675] };
pub(super) const SPIRIT: Makes = Makes { flat: &[], more: &[1416406066, 3984865854] };

/// "Has 1 Charm Slot": a part of one is none.
pub(super) const CHARM_SLOT: [u32; 2] = [1416292992, 2582079000];
/// So many more prefixes and suffixes than usual.
pub(super) const MORE_PREFIXES: u32 = 3182714256;
pub(super) const MORE_SUFFIXES: u32 = 718638445;

/// A sum of trade.
pub(super) struct Sum {
    pub id: &'static str,
    text: &'static str,
    /// The numbers of what counts in it, and how many times.
    pub parts: &'static [(u32, i32)],
    /// Without this one nobody looks for it.
    pub needed: Option<u32>,
    pub is_on: bool,
}

const fn sum(id: &'static str, text: &'static str, parts: &'static [(u32, i32)]) -> Sum {
    Sum { id, text, parts, needed: None, is_on: false }
}

pub(super) const ALL_ELEMENTS: &str = "pseudo.pseudo_total_all_elemental_resistances";
pub(super) const ONE_ELEMENT: [&str; 3] =
    ["pseudo.pseudo_total_fire_resistance", "pseudo.pseudo_total_cold_resistance", "pseudo.pseudo_total_lightning_resistance"];
pub(super) const CHAOS_RESISTANCE: &str = "pseudo.pseudo_total_chaos_resistance";
pub(super) const ALL_ATTRIBUTES: &str = "pseudo.pseudo_total_all_attributes";
pub(super) const ONE_ATTRIBUTE: [&str; 3] =
    ["pseudo.pseudo_total_strength", "pseudo.pseudo_total_dexterity", "pseudo.pseudo_total_intelligence"];
pub(super) const MOVEMENT_SPEED: &str = "pseudo.pseudo_increased_movement_speed";

/// Whoever looks for resistances does not care which modifier they come from. These stand for the modifiers they are made
/// of, in the order in which they are shown.
pub(super) const SUMS: [Sum; 15] = [
    sum(
        ALL_ELEMENTS,
        "+#% total to all Elemental Resistances",
        &[
            (FIRE, 1),
            (COLD, 1),
            (LIGHTNING, 1),
            (ELEMENTAL, 1),
            (FIRE_COLD, 1),
            (FIRE_LIGHTNING, 1),
            (COLD_LIGHTNING, 1),
            (FIRE_CHAOS, 1),
            (COLD_CHAOS, 1),
            (LIGHTNING_CHAOS, 1),
        ],
    ),
    Sum {
        is_on: true,
        ..sum(
            "pseudo.pseudo_total_elemental_resistance",
            "+#% total Elemental Resistance",
            &[
                (FIRE, 1),
                (COLD, 1),
                (LIGHTNING, 1),
                (ELEMENTAL, 3),
                (FIRE_COLD, 2),
                (FIRE_LIGHTNING, 2),
                (COLD_LIGHTNING, 2),
                (FIRE_CHAOS, 1),
                (COLD_CHAOS, 1),
                (LIGHTNING_CHAOS, 1),
            ],
        )
    },
    sum(ONE_ELEMENT[0], "+#% total to Fire Resistance", &[(FIRE, 1), (ELEMENTAL, 1), (FIRE_COLD, 1), (FIRE_LIGHTNING, 1), (FIRE_CHAOS, 1)]),
    sum(ONE_ELEMENT[1], "+#% total to Cold Resistance", &[(COLD, 1), (ELEMENTAL, 1), (FIRE_COLD, 1), (COLD_LIGHTNING, 1), (COLD_CHAOS, 1)]),
    sum(
        ONE_ELEMENT[2],
        "+#% total to Lightning Resistance",
        &[(LIGHTNING, 1), (ELEMENTAL, 1), (FIRE_LIGHTNING, 1), (COLD_LIGHTNING, 1), (LIGHTNING_CHAOS, 1)],
    ),
    Sum {
        is_on: true,
        ..sum(CHAOS_RESISTANCE, "+#% total to Chaos Resistance", &[(CHAOS, 1), (FIRE_CHAOS, 1), (COLD_CHAOS, 1), (LIGHTNING_CHAOS, 1)])
    },
    sum(ALL_ATTRIBUTES, "+# total to all Attributes", &[(ATTRIBUTES, 1)]),
    sum(ONE_ATTRIBUTE[0], "+# total to Strength", &[(ATTRIBUTES, 1), (STRENGTH, 1), (STRENGTH_INTELLIGENCE, 1), (STRENGTH_DEXTERITY, 1)]),
    sum(
        ONE_ATTRIBUTE[1],
        "+# total to Dexterity",
        &[(ATTRIBUTES, 1), (DEXTERITY, 1), (STRENGTH_DEXTERITY, 1), (DEXTERITY_INTELLIGENCE, 1)],
    ),
    sum(
        ONE_ATTRIBUTE[2],
        "+# total to Intelligence",
        &[(ATTRIBUTES, 1), (INTELLIGENCE, 1), (STRENGTH_INTELLIGENCE, 1), (DEXTERITY_INTELLIGENCE, 1)],
    ),
    // One Strength gives two Life, and one Intelligence two Mana. But nobody looks for Life on what has only Strength.
    Sum {
        needed: Some(LIFE),
        is_on: true,
        ..sum(
            "pseudo.pseudo_total_life",
            "+# total maximum Life",
            &[(LIFE, 1), (ATTRIBUTES, 2), (STRENGTH, 2), (STRENGTH_INTELLIGENCE, 2), (STRENGTH_DEXTERITY, 2)],
        )
    },
    Sum {
        needed: Some(MANA),
        ..sum(
            "pseudo.pseudo_total_mana",
            "+# total maximum Mana",
            &[(MANA, 1), (ATTRIBUTES, 2), (INTELLIGENCE, 2), (STRENGTH_INTELLIGENCE, 2), (DEXTERITY_INTELLIGENCE, 2)],
        )
    },
    sum("pseudo.pseudo_increased_energy_shield", "#% total increased maximum Energy Shield", &[(MORE_SHIELD, 1)]),
    sum("pseudo.pseudo_total_energy_shield", "+# total maximum Energy Shield", &[(SHIELD[0], 1), (SHIELD[1], 1)]),
    Sum { is_on: true, ..sum(MOVEMENT_SPEED, "#% increased Movement Speed", &[(SPEED, 1)]) },
];

/// What stands for something that was chosen on another item, or with an older version of the program: the same thing is
/// called otherwise on this one.
pub(super) const INSTEAD: [(&str, &[&str]); 16] = [
    ("dps", &["pdps", "edps"]),
    ("pseudo.pseudo_total_resistance", &["pseudo.pseudo_total_elemental_resistance"]),
    ("explicit.stat_2901986750", &["pseudo.pseudo_total_elemental_resistance"]),
    ("explicit.stat_3372524247", &["pseudo.pseudo_total_elemental_resistance"]),
    ("explicit.stat_4220027924", &["pseudo.pseudo_total_elemental_resistance"]),
    ("explicit.stat_1671376347", &["pseudo.pseudo_total_elemental_resistance"]),
    ("explicit.stat_2923486259", &[CHAOS_RESISTANCE]),
    ("explicit.stat_3299347043", &["pseudo.pseudo_total_life"]),
    ("explicit.stat_1050105434", &["pseudo.pseudo_total_mana"]),
    ("explicit.stat_4080418644", &[ONE_ATTRIBUTE[0]]),
    ("explicit.stat_3261801346", &[ONE_ATTRIBUTE[1]]),
    ("explicit.stat_328541901", &[ONE_ATTRIBUTE[2]]),
    ("explicit.stat_1379411836", &[ALL_ATTRIBUTES]),
    ("explicit.stat_2482852589", &["pseudo.pseudo_increased_energy_shield"]),
    ("explicit.stat_3489782002", &["pseudo.pseudo_total_energy_shield"]),
    ("explicit.stat_2250533757", &[MOVEMENT_SPEED]),
];

/// What an item kept by an older version was searched for, and what the row with the same meaning is called now.
pub(super) const RENAMED: [(&str, &str); 13] = [
    ("explicit.stat_3299347043", "pseudo.pseudo_total_life"),
    ("explicit.stat_1050105434", "pseudo.pseudo_total_mana"),
    ("explicit.stat_3489782002", "pseudo.pseudo_total_energy_shield"),
    ("explicit.stat_2250533757", MOVEMENT_SPEED),
    ("explicit.stat_2923486259", CHAOS_RESISTANCE),
    ("explicit.stat_3372524247", "pseudo.pseudo_total_fire_resistance"),
    ("explicit.stat_4220027924", "pseudo.pseudo_total_cold_resistance"),
    ("explicit.stat_1671376347", "pseudo.pseudo_total_lightning_resistance"),
    ("explicit.stat_2901986750", "pseudo.pseudo_total_all_elemental_resistances"),
    ("explicit.stat_4080418644", ONE_ATTRIBUTE[0]),
    ("explicit.stat_3261801346", ONE_ATTRIBUTE[1]),
    ("explicit.stat_328541901", ONE_ATTRIBUTE[2]),
    ("explicit.stat_1379411836", ALL_ATTRIBUTES),
];

/// One number on trade of each augment that is bound to its socket, from the data of Exiled Exchange 2. Fourteen of the 91
/// have none of their own and are not known.
pub(super) const BOUND: [u32; 74] = [
    11014011, 44972811, 98977150, 201332984, 227523295, 275498888, 326965591, 331731406, 352044736, 412462523, 518292764, 566086661,
    602344904, 704409219, 718638445, 769129523, 803737631, 876831634, 939832726, 998711981, 1092987622, 1150343007, 1273508088, 1291132817,
    1311130924, 1433896639, 1513447578, 1540254896, 1624833382, 1676950499, 1683578560, 1702195217, 1770091046, 1895552497, 1910743684,
    1927467683, 1933674044, 1936645603, 1940865751, 1963398329, 1993713050, 2036307261, 2041668411, 2139847597, 2153364323, 2244366478,
    2293111154, 2390027291, 2438634449, 2443032293, 2511217560, 2524254339, 2547063279, 2621116283, 2635559734, 2715190555, 2875218423,
    2881298780, 2897413282, 2957287092, 2968503605, 2995914769, 3132681620, 3198163869, 3292710273, 3393547195, 3430033313, 3538915253,
    3675300253, 3686997387, 3848047105, 4185805262, 4253454700, 4258409981,
];

/// What is written on Mageblood. The same one can be there several times, and trade counts them.
const LEGACY: &str = "264262054|";
/// The number in a timeless jewel tells which passive skills it changes, and how.
const TIMELESS: &str = "3418580811|";

/// The letters of the groups in the table, what they are called on trade, and what they mean here.
const GROUPS: [(char, &str, Source); 9] = [
    ('e', "explicit", Source::Modifier),
    ('f', "fractured", Source::Fractured),
    ('d', "desecrated", Source::Desecrated),
    ('c', "crafted", Source::Crafted),
    ('x', "sanctum", Source::Relic),
    ('i', "implicit", Source::Implicit),
    ('s', "skill", Source::Skill),
    ('r', "rune", Source::Rune),
    ('n', "enchant", Source::Enchant),
];

struct Table {
    /// The properties, the sums, the ways to search, and then what is in the file.
    all: Vec<Trait>,
    /// For every line of the file: which one it is in `all` when it comes from each of `GROUPS`.
    lines: Vec<[Option<usize>; GROUPS.len()]>,
    by_id: HashMap<String, usize>,
}

/// Something that is not in the file.
fn written(id: &str, text: &str, source: Source, lower_is_better: bool, digits: Digits) -> Trait {
    Trait {
        ids: vec![id.to_string()],
        source,
        text: text.to_string(),
        lower_is_better,
        has_value: text.contains('#'),
        is_exact: false,
        digits,
        is_dear: false,
        line: None,
    }
}

fn table() -> &'static Table {
    static ALL: OnceLock<Table> = OnceLock::new();
    ALL.get_or_init(|| {
        let properties = PROPERTIES.iter().map(|(id, text, less, digits)| written(id, text, Source::Property, *less, *digits));
        let sums = SUMS.iter().map(|sum| written(sum.id, sum.text, Source::Sum, false, Digits::Whole));
        // What only an older list still asks for is no way to search, but something that such an item must have.
        let source = |id: &str| match id {
            "total_augment_sockets" => Source::Property,
            _ if id.starts_with("pseudo.pseudo_total_") => Source::Sum,
            _ => Source::Choice,
        };
        let choices = CHOICES.iter().map(|(id, text, less)| written(id, text, source(id), *less, Digits::Whole));
        let mut table = Table { all: properties.chain(sums).chain(choices).collect(), lines: Vec::new(), by_id: HashMap::new() };
        for (i, known) in table.all.iter().enumerate() {
            table.by_id.insert(known.ids[0].clone(), i);
        }
        // The game writes some values that trade leaves out of its text. The texts of each modifier end with an empty line.
        let mut texts = TEXTS[0].lines();
        for line in TABLE.lines().filter(|line| !line.starts_with("# ")) {
            let has_value =
                texts.by_ref().take_while(|text| !text.is_empty()).filter(|text| !text.starts_with('=') && text.contains('#')).count() > 0;
            let mut fields = line.split('\t');
            let (Some(numbers), Some(marks), Some(text)) = (fields.next(), fields.next(), fields.next()) else { continue };
            let text = text.replace("\\n", "\n");
            let has_value = has_value || numbers.starts_with(LEGACY);
            let digits = match () {
                _ if CRIT_CHANCE.flat.iter().any(|number| numbers.starts_with(&number.to_string())) => Digits::Two,
                _ if marks.contains('.') => Digits::Few,
                _ => Digits::Whole,
            };
            let mut places = [None; GROUPS.len()];
            for (place, (letter, group, source)) in places.iter_mut().zip(GROUPS) {
                let of_group =
                    numbers.split(' ').filter_map(|token| token.rsplit_once(':')).filter(|(_, letters)| letters.contains(letter));
                let id = |(number, _): (&str, &str)| match number.starts_with(|c: char| c.is_ascii_digit()) {
                    true => format!("{group}.stat_{number}"),
                    false => format!("{group}.{number}"),
                };
                let ids: Vec<String> = of_group.map(id).collect();
                if ids.is_empty() {
                    continue;
                }
                let at = table.all.len();
                *place = Some(at);
                table.by_id.extend(ids.iter().map(|id| (id.clone(), at)));
                table.all.push(Trait {
                    ids,
                    source,
                    text: text.clone(),
                    lower_is_better: marks.contains('-'),
                    has_value,
                    is_exact: numbers.starts_with(TIMELESS),
                    digits,
                    is_dear: marks.contains('!'),
                    line: Some(table.lines.len()),
                });
            }
            table.lines.push(places);
        }
        table
    })
}

/// Everything trade can search for. The place of each is the number in `Measure::Trait`.
pub fn traits() -> &'static [Trait] {
    &table().all
}

/// What trade calls by this id.
pub fn trait_of(id: &str) -> Option<usize> {
    table().by_id.get(id).copied()
}

/// The same modifier from somewhere else.
pub(super) fn from_source(place: usize, source: Source) -> Option<usize> {
    let line = table().lines.get(traits()[place].line?)?;
    column(line, source)
}

fn column(line: &[Option<usize>; GROUPS.len()], source: Source) -> Option<usize> {
    line[GROUPS.iter().position(|(.., known)| *known == source)?]
}

/// Whether trade calls it by one of these numbers, wherever it comes from.
pub(super) fn is_one_of(place: usize, numbers: &[u32]) -> bool {
    let number = |id: &String| id.rsplit_once('_').and_then(|(_, number)| number.parse::<u32>().ok());
    traits()[place].ids.iter().filter_map(number).any(|number| numbers.contains(&number))
}

/// One of the texts of a modifier.
struct Form {
    /// Its line in the table.
    line: usize,
    /// Which of its numbers are the value. Of two, such as the least and the most damage, trade takes the middle.
    value: Vec<usize>,
    is_negative: bool,
    /// The value of a text without one.
    always: i32,
    /// The numbers that are a part of the text. `None` where any number may be.
    fixed: Vec<Option<i32>>,
}

/// The text without its numbers → the modifiers that read like this.
type Forms = HashMap<String, Vec<Form>>;

fn forms(language: usize) -> &'static Forms {
    static FORMS: [OnceLock<Forms>; LANGUAGES] = [const { OnceLock::new() }; LANGUAGES];
    FORMS[language].get_or_init(|| {
        let mut forms = Forms::new();
        let mut line = 0;
        for text in TEXTS[language].lines() {
            let kind = text.chars().next();
            match kind {
                None => line += 1,
                Some('=') => {
                    let Some((value, text)) = text[1..].split_once('\t') else { continue };
                    let (key, numbers) = outline(&text.replace("\\n", " "));
                    let fixed = numbers.into_iter().map(Some).collect();
                    let always = value.parse::<i32>().unwrap_or(1) * 100;
                    forms.entry(key).or_default().push(Form { line, value: Vec::new(), is_negative: false, always, fixed });
                }
                Some(sign) => {
                    let text = text[1..].replace("\\n", " ");
                    let (key, numbers) = outline(&text.replace('#', "0"));
                    let mut fixed: Vec<Option<i32>> = numbers.into_iter().map(Some).collect();
                    let before = |at: usize| outline(&text[..at].replace('#', "0")).1.len();
                    let value: Vec<usize> = text.match_indices('#').map(|(at, _)| before(at)).filter(|i| *i < fixed.len()).collect();
                    value.iter().for_each(|i| fixed[*i] = None);
                    forms.entry(key).or_default().push(Form { line, value, is_negative: sign == '-', always: 0, fixed });
                }
            }
        }
        // "Gain 1 Rage" may be another modifier than any other number of them.
        for forms in forms.values_mut().filter(|forms| forms.len() > 1) {
            forms.sort_by_key(|form| form.fixed.iter().filter(|number| number.is_none()).count());
        }
        forms
    })
}

/// Reads the tables ahead that everybody needs. It takes a few milliseconds.
pub(super) fn preload() {
    table();
    forms(0);
}

/// The number at the beginning of the text in hundredths, and how long it is: `1,043.5` → 104350.
pub(super) fn number(text: &str) -> (i32, usize) {
    let digits = |from: usize| text[from..].bytes().take_while(u8::is_ascii_digit).count();
    let mut end = digits(0);
    let mut whole = text[..end].to_string();
    while text[end..].starts_with(',') && digits(end + 1) == 3 {
        whole += &text[end + 1..end + 4];
        end += 4;
    }
    let mut value = whole.parse::<i32>().unwrap_or(0).saturating_mul(100);
    if text[end..].starts_with('.') {
        let count = digits(end + 1);
        if count > 0 {
            let part = &text[end + 1..end + 1 + count.min(2)];
            value = value.saturating_add(part.parse::<i32>().unwrap_or(0) * if part.len() == 1 { 10 } else { 1 });
            end += 1 + count;
        }
    }
    (value, end)
}

/// The text without what may differ from one item to another, and the numbers it had, in hundredths.
/// `+7% increased` → `#% increased`, 700
fn outline(text: &str) -> (String, Vec<i32>) {
    let mut result = String::with_capacity(text.len());
    let mut numbers = Vec::new();
    for word in text.split_whitespace() {
        if !result.is_empty() {
            result.push(' ');
        }
        let mut rest = word;
        while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
            let (value, length) = number(&rest[start..]);
            let before = rest[..start].strip_suffix(['+', '-']);
            let sign = if before.is_some() && rest[..start].ends_with('-') { -1 } else { 1 };
            result += before.unwrap_or(&rest[..start]);
            result.push('#');
            numbers.push(sign * value);
            rest = &rest[start + length..];
        }
        result += rest;
    }
    (result.to_lowercase(), numbers)
}

/// Finds what this line of an item is on trade, its value in hundredths, and which of its numbers the value is made of. The
/// others belong to the text: `per 100 maximum Mana`.
pub(super) fn read(language: usize, source: Source, text: &str) -> Option<(usize, i32, &'static [usize])> {
    let (key, numbers) = outline(text);
    let fits = |form: &Form| form.fixed.iter().zip(&numbers).all(|(fixed, number)| fixed.is_none_or(|n| n == *number));
    let mut found = forms(language).get(&key)?.iter().filter(|form| fits(form));
    // Without a header nobody knows what was done to it, and some modifiers are only there after that.
    let place = |form: &Form| {
        let line = table().lines.get(form.line)?;
        let others = [Source::Fractured, Source::Desecrated, Source::Crafted];
        let others = others.into_iter().chain([Source::Modifier]).filter(|_| source.is_affix() && source != Source::Relic);
        column(line, source).or_else(|| others.into_iter().find_map(|other| column(line, other)))
    };
    let (form, place) = found.find_map(|form| Some((form, place(form)?)))?;
    let value = match form.value.as_slice() {
        [] => form.always,
        all @ ([_] | [_, _] | [_, _, _, _]) => {
            let sum: i32 = all.iter().filter_map(|i| numbers.get(*i)).sum();
            sum / all.len() as i32
        }
        [first, ..] => numbers.get(*first).copied()?,
    };
    Some((place, if form.is_negative { -value } else { value }, &form.value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn read(language: usize, source: Source, text: &str) -> Option<(usize, i32)> {
        super::read(language, source, text).map(|(place, value, _)| (place, value))
    }

    fn found(source: Source, text: &str) -> (&'static str, &'static str, i32) {
        let (place, value) = read(0, source, text).unwrap_or_else(|| panic!("not found: {text}"));
        let known = &traits()[place];
        (known.ids[0].as_str(), known.text.as_str(), value)
    }

    #[test]
    fn numbers_are_read_as_the_game_writes_them() {
        for (text, value, length) in [
            ("7", 700, 1),
            ("1,043 more", 104_300, 5),
            ("1.2", 120, 3),
            ("3.45%", 345, 4),
            ("8.256", 825, 5),
            // The point belongs to the sentence, and the comma to a list.
            ("5. Then", 500, 1),
            ("89, 12", 8900, 2),
            ("1,04", 100, 1),
        ] {
            assert_eq!(number(text), (value, length), "{text}");
        }
    }

    #[test]
    fn a_modifier_is_found_with_its_value() {
        let life = ("explicit.stat_3299347043", "# to maximum Life", 15200);
        assert_eq!(found(Source::Modifier, "+152 to maximum Life"), life);
        assert_eq!(found(Source::Implicit, "+152 to maximum Life").0, "implicit.stat_3299347043");
        assert_eq!(found(Source::Modifier, "+4.4% to Critical Hit Chance").2, 440);
        // Trade takes the middle of the least and the most damage.
        assert_eq!(found(Source::Modifier, "Adds 9 to 14 Fire Damage").2, 1150);
        // Requirements are worse the higher they are, and what is reduced is a negative increase.
        let requirements = found(Source::Modifier, "20% reduced Attribute Requirements");
        assert_eq!((requirements.1, requirements.2), ("#% increased Attribute Requirements", -2000));
        assert!(traits()[trait_of(requirements.0).unwrap()].lower_is_better);
        // But of these trade says itself that they are reduced.
        let charges = found(Source::Implicit, "14% reduced Charm Charges used");
        assert_eq!((charges.1, charges.2), ("#% reduced Charm Charges used", 1400));
        assert!(!traits()[trait_of(charges.0).unwrap()].lower_is_better);
        assert_eq!(found(Source::Enchant, "Allocates Doomsayer").0, "enchant.stat_2954116742|57190");
        assert_eq!(found(Source::Skill, "Grants Skill: Level 20 Chaos Bolt").2, 2000);
        assert!(read(0, Source::Modifier, "Somebody has seen 5 of these").is_none() && read(0, Source::Sum, "").is_none());
    }

    #[test]
    fn a_modifier_with_several_numbers_on_trade_has_all_of_them() {
        // On a weapon it is a local one, and elsewhere it is not.
        let (place, _) = read(0, Source::Modifier, "25% increased Attack Speed").unwrap();
        let mut ids: Vec<&str> = traits()[place].ids.iter().map(String::as_str).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["explicit.stat_210067635", "explicit.stat_681332047"]);
        for id in ids {
            assert_eq!(trait_of(id), Some(place), "{id}");
        }
        // What was fractured is another thing on trade, and the same modifier here.
        let fractured = trait_of("fractured.stat_681332047").unwrap();
        assert_eq!((from_source(place, Source::Fractured), from_source(fractured, Source::Modifier)), (Some(fractured), Some(place)));
        assert_eq!((from_source(place, Source::Skill), from_source(trait_of("ilvl").unwrap(), Source::Rune)), (None, None));
    }

    /// The sums name numbers of trade by hand.
    #[test]
    fn everything_that_is_summed_up_exists() {
        for sum in SUMS {
            assert!(trait_of(sum.id).is_some());
            let mut seen = HashSet::new();
            for (number, _) in sum.parts {
                assert!(trait_of(&format!("explicit.stat_{number}")).is_some() && seen.insert(number), "{}: {number}", sum.id);
            }
            assert!(sum.needed.iter().all(|number| seen.contains(number)), "{}", sum.id);
        }
        for (id, others) in INSTEAD {
            assert!(trait_of(id).is_some() && others.iter().all(|other| trait_of(other).is_some()), "{id}");
        }
        for (old, new) in RENAMED {
            assert!(trait_of(old).is_some() && trait_of(new).is_some(), "{old} and {new}");
        }
        for number in BOUND {
            assert!(trait_of(&format!("rune.stat_{number}")).is_some(), "{number}");
        }
    }

    #[test]
    fn every_language_has_its_texts() {
        for language in 0..LANGUAGES {
            let forms = forms(language);
            assert!(forms.len() > 4000, "{}", forms.len());
            let last = forms.values().flatten().map(|form| form.line).max().unwrap();
            assert!(last < table().lines.len(), "language {language}: {last}");
        }
        for (language, text) in [
            (1, "+152 к максимуму здоровья"),
            (2, "생명력 최대치 +152"),
            (4, "+152 zu maximalem Leben"),
            (5, "+152 a la vida máxima"),
            (8, "+152 de Vida máxima"),
        ] {
            let (place, value) = read(language, Source::Modifier, text).unwrap_or_else(|| panic!("not found: {text}"));
            assert_eq!((traits()[place].ids[0].as_str(), value), ("explicit.stat_3299347043", 15200), "{text}");
        }
    }
}
