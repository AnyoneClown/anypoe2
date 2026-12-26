//! What the player looks for on rare items: whatever was chosen on one of them is chosen on the next one of its class
//! too.

use super::Settings;
use item::gear::Gear;
use item::{Item, Limits, Measure};

impl Settings {
    /// What was chosen on the last items of this class, as far as this one has it: what it is, and how much this one has
    /// of it.
    pub fn remembered(&self, item: &Item) -> Limits {
        let Some(gear) = item.gear() else { return Limits::new() };
        let mut all = Limits::new();
        for (_, what) in self.standing(gear) {
            let own = gear.own.iter().find(|own| own.what == Some(what));
            if let Some(own) = own.filter(|_| all.iter().all(|(known, _)| *known != what)) {
                all.push((what, own.value));
            }
        }
        all
    }

    /// The player has searched for these on this item. What it does not have at all may still be wanted on the next one.
    pub fn remember_choice(&mut self, item: &Item, chosen: &[(Measure, i32)]) {
        let Some(gear) = item.gear() else { return };
        let is_chosen = |what: Measure| chosen.iter().any(|(measure, _)| *measure == what);
        let standing = self.standing(gear);
        let mut wanted = self.choices.get(gear.class.category).cloned().unwrap_or_default();
        wanted.retain(|key| standing.iter().find(|(known, _)| known == key).is_none_or(|(_, what)| is_chosen(*what)));
        let is_new = |what: &Measure| standing.iter().all(|(_, known)| known != what);
        wanted.extend(chosen.iter().map(|(what, _)| *what).filter(is_new).map(Measure::key));
        self.choices.insert(gear.class.category.into(), wanted);
    }

    /// What is wanted on this class, and what this item has of it.
    fn standing(&self, gear: &Gear) -> Vec<(String, Measure)> {
        let wanted = self.choices.get(gear.class.category).into_iter().flatten();
        wanted.filter_map(|key| Some((key.clone(), gear.like(key)?.what?))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use item::parse;

    fn gear(class: &str, mods: &[&str]) -> Item {
        let mods: String = mods.iter().map(|text| format!("{{ Prefix Modifier }}\n{text}\n")).collect();
        parse(&format!("Item Class: {class}\nRarity: Rare\nX\nY\n--------\nItem Level: 80\n--------\n{mods}")).unwrap()
    }

    /// The lines of this item that are chosen from the beginning.
    fn told(settings: &Settings, item: &Item) -> Vec<String> {
        let own = &item.gear().unwrap().own;
        let text = |(what, _): (Measure, i32)| own.iter().find(|own| own.what == Some(what)).unwrap().text.clone();
        let mut all: Vec<String> = settings.remembered(item).into_iter().map(text).collect();
        all.sort();
        all
    }

    fn choose(settings: &mut Settings, item: &Item, texts: &[&str]) {
        let own = item.gear().unwrap().own.iter().filter(|own| texts.contains(&own.text.as_str()));
        let chosen: Limits = own.map(|own| (own.what.unwrap(), own.value)).collect();
        assert_eq!(chosen.len(), texts.len());
        settings.remember_choice(item, &chosen);
    }

    const SPEED: &str = "30% increased Movement Speed";
    const LIFE: &str = "+124 to maximum Life";
    const FIRE: &str = "+38% to Fire Resistance";

    #[test]
    fn every_class_has_a_choice_of_its_own() {
        let mut settings = Settings::default();
        let boots = gear("Boots", &[SPEED, LIFE, FIRE]);
        assert!(settings.remembered(&boots).is_empty());
        choose(&mut settings, &boots, &[SPEED, LIFE]);
        let next = gear("Boots", &["25% increased Movement Speed", "+90 to maximum Life", "+20 to Strength"]);
        assert_eq!(told(&settings, &next), ["+90 to maximum Life", "25% increased Movement Speed"]);
        assert!(settings.remembered(&gear("Gloves", &[LIFE])).is_empty());
        assert!(settings.remembered(&item::testing::stone([20; 5])).is_empty(), "a waystone has nothing to choose");
        // It is still there after a restart, and nothing has to be searched for again because of it.
        let saved = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap(), settings);
        assert!(settings.searches_like(&Settings::default()));
    }

    #[test]
    fn only_what_the_player_leaves_out_is_forgotten() {
        let mut settings = Settings::default();
        choose(&mut settings, &gear("Boots", &[SPEED, LIFE, FIRE]), &[SPEED, LIFE]);
        // These have no Life, so nobody can tell whether it is still wanted.
        choose(&mut settings, &gear("Boots", &[SPEED, FIRE]), &[FIRE]);
        assert_eq!(told(&settings, &gear("Boots", &[SPEED, LIFE, FIRE])), [LIFE, FIRE].map(String::from));
        // A modifier that this version does not know is not lost either.
        settings.choices.get_mut("armour.boots").unwrap().insert("explicit.stat_1".into());
        choose(&mut settings, &gear("Boots", &[LIFE]), &[LIFE]);
        assert!(settings.choices["armour.boots"].contains("explicit.stat_1"));
    }

    /// Where a sum has only one part, that part is the same thing.
    #[test]
    fn a_sum_is_known_by_its_only_part() {
        let mut settings = Settings::default();
        let strong = gear("Rings", &[LIFE, "+20 to Strength", FIRE, "+20% to Chaos Resistance"]);
        choose(&mut settings, &strong, &["+164 total maximum Life", "+58% total Resistance"]);
        let weak = gear("Rings", &[LIFE, FIRE]);
        assert_eq!(told(&settings, &weak), [LIFE, "+38% total Elemental Resistance"]);
        // Searching for them changes nothing for the next one,
        choose(&mut settings, &weak, &[LIFE, "+38% total Elemental Resistance"]);
        assert_eq!(told(&settings, &strong), ["+164 total maximum Life", "+58% total Resistance"]);
        // and whoever leaves out the part does not want the sum either.
        choose(&mut settings, &weak, &["+38% total Elemental Resistance"]);
        assert_eq!(told(&settings, &strong), ["+58% total Resistance"]);
    }
}
