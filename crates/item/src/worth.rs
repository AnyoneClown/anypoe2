//! What players pay for in the tablets of each type. Most modifiers do not change the price, and a
//! search for all of them finds hardly anything, so only these take part in it.
//!
//! The table was made on 23 December 2026, two weeks after the release of version 1.0, from two
//! sources: which modifiers the dear tablets on trade have and the cheap ones do not, and the guide of
//! Maxroll to the farming of tablets. A new league may change what is wanted.

use super::table::Stat;
use super::Limits;

/// What a modifier means for the price.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The price comes from it, so a tablet without it is another thing.
    Key,
    /// It makes the tablet somewhat dearer.
    Extra,
    /// Nobody pays for it.
    Idle,
}

/// A modifier by one of its numbers on trade, and the least value that is worth something.
type Wanted = (u32, i32);

struct Worth {
    /// The English name of the type.
    base: &'static str,
    /// Those of one group are the key only together. Apart, they are extras.
    keys: &'static [&'static [Wanted]],
    extras: &'static [u32],
}

const EFFECTIVENESS: u32 = 2065500219;
const RARE_MONSTERS: u32 = 3793155082;
const MONSTER_RARITY: u32 = 4142653832;
const ITEM_RARITY: u32 = 2306002879;
const UNIQUE_MONSTER_MODS: u32 = 3371085671;

const WORTH: [Worth; 8] = [
    Worth {
        base: "Abyss Tablet",
        keys: &[&[(2722831300, 1)], &[(RARE_MONSTERS, 1), (MONSTER_RARITY, 1)]], // Abyssal Depths
        // Rare monsters from abysses, abyssal modifiers, four abysses, rewards and effectiveness of the pits
        extras: &[243380454, 2789248444, 2890355696, 4256531808, 664606484, EFFECTIVENESS, ITEM_RARITY],
    },
    Worth {
        base: "Breach Tablet",
        keys: &[&[(2778285247, 1), (472809816, 1)]],                   // Hiveblood with Wombgifts
        extras: &[3762913035, 2895378479, EFFECTIVENESS, ITEM_RARITY], // rare monsters of breaches: more, stronger
    },
    Worth {
        base: "Delirium Tablet",
        keys: &[&[(3836551197, 1)]], // Simulacrum Splinters
        // Fracturing mirrors, mirror shards, unique bosses
        extras: &[551040294, 900933517, 3962960008, EFFECTIVENESS, RARE_MONSTERS, MONSTER_RARITY],
    },
    Worth {
        base: "Expedition Tablet",
        keys: &[&[(3653794255, 1)]], // more Verisium Remnants
        // Runic modifiers, bosses in ice
        extras: &[3871299443, 1183698646, UNIQUE_MONSTER_MODS, EFFECTIVENESS, RARE_MONSTERS, MONSTER_RARITY, ITEM_RARITY],
    },
    Worth {
        base: "Irradiated Tablet",
        keys: &[&[(588512487, 1)], &[(EFFECTIVENESS, 1), (RARE_MONSTERS, 1)]], // random modifiers
        extras: &[2777224821, MONSTER_RARITY, ITEM_RARITY],                    // waystones
    },
    Worth {
        base: "Overseer Tablet",
        keys: &[&[(358129101, 2)]], // Azmeri Spirits: any tablet may have one of them
        extras: &[3119172063, 4255069232, EFFECTIVENESS, MONSTER_RARITY], // items of the boss: more, rarer
    },
    Worth {
        base: "Ritual Tablet",
        keys: &[&[(120737942, 1)], &[(4219853180, 1)]],               // rerolls, omens
        extras: &[159726667, 1345835998, 2282052746, MONSTER_RARITY], // tribute, costs of deferring and rerolling
    },
    Worth {
        base: "Temple Tablet",
        keys: &[&[(1940774881, 1)]],                                              // Crystals
        extras: &[3937291366, UNIQUE_MONSTER_MODS, EFFECTIVENESS, RARE_MONSTERS], // unique monsters of beacons
    },
];

/// What a modifier of a tablet with this type and these modifiers is good for. In a type that is not in
/// the table nothing is known, so everything may matter.
pub(super) fn role(base: &str, all: &Limits, stat: &Stat) -> Role {
    let Some(worth) = WORTH.iter().find(|worth| worth.base == base) else { return Role::Extra };
    let has =
        |(id, least): &Wanted| all.iter().any(|(measure, value)| measure.stat().is_some_and(|s| s.ids.contains(id)) && value >= least);
    let mut groups = worth.keys.iter().filter(|group| group.iter().any(|(id, _)| stat.ids.contains(id))).peekable();
    let is_named = groups.peek().is_some() || worth.extras.iter().any(|id| stat.ids.contains(id));
    match groups.any(|group| group.iter().all(has)) {
        true => Role::Key,
        false if is_named => Role::Extra,
        false => Role::Idle,
    }
}

#[cfg(test)]
mod tests {
    use super::super::table::{self, stats};
    use super::super::Measure;
    use super::*;
    use std::collections::HashSet;

    fn roles(base: &str, mods: &[&str]) -> Vec<Role> {
        let read = |text: &&str| table::read(text).unwrap_or_else(|| panic!("not found: {text}"));
        let all: Limits = mods.iter().map(read).map(|(stat, value)| (Measure::Modifier(stat), value)).collect();
        all.iter().map(|(measure, _)| role(base, &all, measure.stat().unwrap())).collect()
    }

    #[test]
    fn every_type_has_what_it_is_bought_for() {
        for named in table::types() {
            let worth = WORTH.iter().find(|worth| worth.base == named.name()).unwrap_or_else(|| panic!("{}", named.name()));
            let keys = worth.keys.iter().flat_map(|group| group.iter().map(|(id, _)| *id));
            let mut seen = HashSet::new();
            for id in keys.chain(worth.extras.iter().copied()) {
                let place = stats().iter().position(|stat| stat.ids.contains(&id));
                assert!(place.is_some(), "{}: {id} is not a modifier of tablets", worth.base);
                assert!(seen.insert(place), "{}: {id} is there twice", worth.base);
            }
        }
        assert_eq!(WORTH.len(), table::types().len());
    }

    #[test]
    fn the_same_modifier_is_worth_something_only_on_some_types() {
        let mods = ["55% increased chance to be Omens", "20% increased Monster Rarity", "12% increased Rarity of Items found in Map"];
        let mods = [&format!("Ritual Favours in Map have {}", mods[0]), &format!("Map has {}", mods[1]), mods[2]];
        assert_eq!(roles("Ritual Tablet", &mods), [Role::Key, Role::Extra, Role::Idle]);
        assert_eq!(roles("Irradiated Tablet", &mods), [Role::Idle, Role::Extra, Role::Extra]);
        assert_eq!(roles("Something New", &mods), [Role::Extra; 3]);
    }

    #[test]
    fn a_half_of_a_pair_is_only_an_extra() {
        let [hiveblood, wombgifts] = ["Hiveblood", "Wombgifts"].map(|what| format!("50% increased Quantity of {what} found in Map"));
        assert_eq!(
            roles("Breach Tablet", &[&hiveblood, &wombgifts, "30% increased Gold found in Map"]),
            [Role::Key, Role::Key, Role::Idle]
        );
        assert_eq!(roles("Breach Tablet", &[&hiveblood]), [Role::Extra]);
        let spirits = |count: &str| roles("Overseer Tablet", &[&format!("Map contains {count} additional Azmeri Spirits")]);
        assert_eq!((spirits("1"), spirits("2")), (vec![Role::Extra], vec![Role::Key]));
    }
}
