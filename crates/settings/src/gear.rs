//! What the player looks for on rare items: whatever they have chosen otherwise than usual on one of them is chosen
//! otherwise on the next one of its class too.

use super::Settings;
use item::gear::{trait_of, traits, Gear, Preset, Row};
use item::{Item, Measure};
use std::collections::BTreeMap;

/// Before the name of what the player does not want, although it is usual.
const UNWANTED: char = '-';

fn key(row: &Row) -> &'static str {
    traits()[row.ways[0].place].ids[0].as_str()
}

/// The row that a remembered name is about. What was wanted may be called otherwise on this item. But whoever does not want
/// all of the damage has said nothing about a part of it.
fn row_of(gear: &Gear, name: &str) -> Option<usize> {
    match name.strip_prefix(UNWANTED) {
        Some(name) => gear.check().rows.iter().position(|row| key(row) == name),
        None => gear.like(name).map(|(row, _)| row),
    }
}

impl Settings {
    /// The rows of the usual check of this item that the player has decided about on the last ones of its class, and
    /// whether they are chosen.
    pub fn habits(&self, gear: &Gear) -> BTreeMap<usize, bool> {
        // On every unique item something else matters, so nothing is remembered about them and nothing is taken from the others.
        let all = self.choices.get(gear.class.category).filter(|_| gear.unique.is_none()).into_iter().flatten();
        let known = all.filter_map(|name| Some((row_of(gear, name)?, !name.starts_with(UNWANTED))));
        // What is hidden is chosen by hand every time.
        known.filter(|(row, _)| gear.check().rows[*row].hidden.is_none()).collect()
    }

    /// The player has searched for these on this item. What it does not have at all may still be wanted on the next one.
    pub fn remember_choice(&mut self, item: &Item, chosen: &[(Measure, i32)]) {
        let Some(gear) = item.gear() else { return };
        let is_there = |place: usize| chosen.iter().any(|(measure, _)| measure.id() == traits()[place].ids[0]);
        // Whoever crafts looks for other things.
        if gear.unique.is_some() || gear.check().preset != Preset::Pseudo || trait_of("base_item").is_some_and(is_there) {
            return;
        }
        let mut wanted = self.choices.get(gear.class.category).cloned().unwrap_or_default();
        for (i, row) in gear.check().rows.iter().enumerate().filter(|(_, row)| row.hidden.is_none()) {
            let is_chosen = row.ways.iter().any(|way| is_there(way.place));
            // What says the same stays: on this item the row may begin otherwise than on most.
            wanted.retain(|name| row_of(gear, name) != Some(i) || !name.starts_with(UNWANTED) == is_chosen);
            match (is_chosen, row.is_on) {
                (true, false) => drop(wanted.insert(key(row).into())),
                (false, true) => drop(wanted.insert(format!("{UNWANTED}{}", key(row)))),
                _ => {}
            }
        }
        self.choices.insert(gear.class.category.into(), wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use item::parse;

    fn gear(class: &str, mods: &[&str]) -> Item {
        let mods: String = mods.iter().map(|text| format!("{{ Prefix Modifier \"X\" (Tier: 3) }}\n{text}\n")).collect();
        parse(&format!("Item Class: {class}\nRarity: Rare\nX\nY\n--------\nItem Level: 60\n--------\n{mods}")).unwrap()
    }

    /// The rows of this item that are chosen from the beginning.
    fn told(settings: &Settings, item: &Item) -> Vec<String> {
        let gear = item.gear().unwrap();
        let habits = settings.habits(gear);
        let rows = gear.check().rows.iter().enumerate();
        rows.filter(|(i, row)| habits.get(i).copied().unwrap_or(row.is_on)).map(|(_, row)| row.text.clone()).collect()
    }

    /// Searches for the rows with these words, and for nothing else.
    fn choose(settings: &mut Settings, item: &Item, parts: &[&str]) {
        let rows = item.gear().unwrap().check().rows.iter().filter(|row| parts.iter().any(|part| row.text.contains(part)));
        let chosen: Vec<(Measure, i32)> = rows.map(|row| (Measure::Trait(row.ways[row.way].place), 100)).collect();
        assert_eq!(chosen.len(), parts.len());
        settings.remember_choice(item, &chosen);
    }

    const SPEED: &str = "30% increased Movement Speed";
    const LIFE: &str = "+124 to maximum Life";
    const FIRE: &str = "+38% to Fire Resistance";
    const MANA: &str = "+90 to maximum Mana";

    #[test]
    fn every_class_has_habits_of_its_own() {
        let mut settings = Settings::default();
        let boots = gear("Boots", &[SPEED, LIFE, FIRE, MANA]);
        let usual = ["38% total Elemental Resistance", "124 total maximum Life", "30% increased Movement Speed"];
        assert_eq!(told(&settings, &boots), usual);
        // The mana was wanted besides the usual, and the resistance was not.
        choose(&mut settings, &boots, &["Speed", "maximum Life", "maximum Mana"]);
        let next = gear("Boots", &["25% increased Movement Speed", "+20% to Cold Resistance", "+50 to maximum Mana"]);
        assert_eq!(told(&settings, &next), ["50 total maximum Mana", "25% increased Movement Speed"]);
        let gloves = gear("Gloves", &[LIFE, FIRE]);
        assert_eq!(told(&settings, &gloves), ["38% total Elemental Resistance", "124 total maximum Life"]);
        // It is still there after a restart, and nothing has to be searched for again because of it.
        let saved = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap(), settings);
        assert!(settings.searches_like(&Settings::default()));
        // A waystone has nothing to choose.
        settings.remember_choice(&item::testing::stone([20; 5]), &[]);
        assert_eq!(settings.choices.len(), 1);
    }

    #[test]
    fn only_what_the_item_has_changes_a_habit() {
        let mut settings = Settings::default();
        choose(&mut settings, &gear("Boots", &[SPEED, LIFE, MANA]), &["Speed", "maximum Mana"]);
        // These have no Mana, so nobody can tell whether it is still wanted. The Life is again.
        choose(&mut settings, &gear("Boots", &[SPEED, LIFE]), &["Speed", "maximum Life"]);
        assert_eq!(settings.choices["armour.boots"].iter().collect::<Vec<_>>(), ["pseudo.pseudo_total_mana"]);
        // A modifier that this version does not know is not lost either.
        settings.choices.get_mut("armour.boots").unwrap().insert("explicit.stat_1".into());
        choose(&mut settings, &gear("Boots", &[LIFE]), &["maximum Life"]);
        assert!(settings.choices["armour.boots"].contains("explicit.stat_1"));
    }

    /// Version 0.13 kept the modifiers one by one, and all that were wanted.
    #[test]
    fn what_an_older_version_has_remembered_still_counts() {
        let mut settings = Settings::default();
        let old = ["explicit.stat_1050105434", "explicit.stat_3372524247", "ilvl", "dps"].map(String::from);
        settings.choices.insert("armour.boots".into(), old.into());
        let boots = gear("Boots", &[SPEED, FIRE, MANA]);
        let all = ["38% total Elemental Resistance", "90 total maximum Mana", "30% increased Movement Speed"];
        assert_eq!(told(&settings, &boots), all);
    }

    fn mace(damage: &str) -> Item {
        parse(&format!("Item Class: Two Hand Maces\nRarity: Rare\nX\nY\n--------\n{damage}\nAttacks per Second: 1.10\n")).unwrap()
    }

    #[test]
    fn whoever_leaves_out_all_the_damage_may_still_want_a_part_of_it() {
        let mut settings = Settings::default();
        let both = mace("Physical Damage: 200-300\nFire Damage: 50-70");
        assert_eq!(told(&settings, &both), ["Total DPS: 396", "Elemental DPS: 66", "Physical DPS: 330"]);
        choose(&mut settings, &both, &["Physical DPS"]);
        assert_eq!(told(&settings, &mace("Physical Damage: 200-300")), ["Physical DPS: 330"]);
        assert_eq!(told(&settings, &both), ["Physical DPS: 330"]);
    }

    /// Of an item with something unrevealed nothing is chosen from the beginning, so it tells nothing new about the usual rows.
    #[test]
    fn a_habit_outlives_an_item_that_begins_otherwise() {
        let mut settings = Settings::default();
        let boots = gear("Boots", &[SPEED, LIFE]);
        choose(&mut settings, &boots, &["Speed"]);
        choose(&mut settings, &gear("Boots", &[SPEED, LIFE, "Desecrated Suffix"]), &["Speed"]);
        assert_eq!(told(&settings, &boots), [SPEED]);
    }
}
