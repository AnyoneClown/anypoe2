//! What a similar item must have, as the player sees it: every row and every chip with its limits, chosen or not. A search
//! knows it only as a list of conditions, and here one becomes the other.

use item::gear::{trait_of, Check, Chip, Gear, Preset, Row};
use item::{Limits, Measure};
use settings::Settings;

/// A row or a chip, and what is asked for if it is chosen. The numbers are those of trade, in hundredths.
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    pub is_on: bool,
    /// Which of the ways to look at it.
    pub way: usize,
    pub least: Option<i32>,
    pub most: Option<i32>,
}

impl Picked {
    /// The usual limits of one of its ways.
    pub fn usual(row: &Row, way: usize, percent: i32) -> Self {
        let limits = row.ways[way].extent.map(|extent| extent.limits(row.slack.percent(percent)));
        let (least, most) = limits.unwrap_or_default();
        Self { is_on: row.is_on, way, least, most }
    }

    fn of_chip(chip: &Chip) -> Self {
        let is_most = Measure::Trait(chip.place).lower_is_better();
        let (least, most) = if is_most { (None, chip.value) } else { (chip.value, None) };
        Self { is_on: chip.is_on, way: 0, least, most }
    }

    /// As conditions of a search. One without numbers only has to be there.
    fn conditions(&self, place: usize) -> Limits {
        let (usual, far) = if Measure::Trait(place).lower_is_better() { (self.most, self.least) } else { (self.least, self.most) };
        let has_value = Measure::Trait(place).of_gear().is_some_and(|known| known.has_value);
        match (usual, far) {
            _ if !has_value => vec![(Measure::Trait(place), 100)],
            (None, None) => vec![(Measure::Present(place), 100)],
            _ => {
                let usual = usual.map(|limit| (Measure::Trait(place), limit));
                usual.into_iter().chain(far.map(|limit| (Measure::Far(place), limit))).collect()
            }
        }
    }

    /// Takes over what a search has asked for. Returns whether it has asked for this.
    fn read(&mut self, place: usize, limits: &[(Measure, i32)]) -> bool {
        let limit = |measure: Measure| limits.iter().find(|(known, _)| *known == measure).map(|(_, limit)| *limit);
        let (usual, far) = (limit(Measure::Trait(place)), limit(Measure::Far(place)));
        if usual.is_none() && far.is_none() && limit(Measure::Present(place)).is_none() {
            return false;
        }
        if Measure::Trait(place).of_gear().is_some_and(|known| known.has_value) {
            (self.least, self.most) = if Measure::Trait(place).lower_is_better() { (far, usual) } else { (usual, far) };
        }
        self.is_on = true;
        true
    }
}

/// One of the checks of an item, with what is chosen in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Picks {
    pub rows: Vec<Picked>,
    pub chips: Vec<Picked>,
    /// Only the same type will do.
    pub is_exact: bool,
}

/// How the sellers sell it, when it was listed, and what for. Empty: as the settings say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Terms {
    /// The names of the ways to search, without what they begin with: `securable`, `1day`, `exalted`.
    pub status: Option<&'static str>,
    pub listed: Option<&'static str>,
    pub currency: Option<&'static str>,
}

/// What their names begin with.
const STATUS: &str = "status_";
const LISTED: &str = "listed_";
const CURRENCY: &str = "price_";

impl Terms {
    /// Those that a search has asked for.
    pub fn of(limits: &[(Measure, i32)]) -> Self {
        let find = |start: &str| limits.iter().find_map(|(measure, _)| measure.id().strip_prefix(start));
        Self { status: find(STATUS), listed: find(LISTED), currency: find(CURRENCY) }
    }

    fn conditions(self) -> impl Iterator<Item = (Measure, i32)> {
        let all = [(STATUS, self.status), (LISTED, self.listed), (CURRENCY, self.currency)];
        all.into_iter().filter_map(|(start, name)| flag(&format!("{start}{}", name?)))
    }
}

fn flag(id: &str) -> Option<(Measure, i32)> {
    Some((Measure::Trait(trait_of(id)?), 100))
}

fn has(limits: &[(Measure, i32)], id: &str) -> bool {
    limits.iter().any(|(measure, _)| measure.id() == id)
}

/// Everything the player has chosen on one item.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// Which of the checks is open.
    pub check: usize,
    /// All of them: the player may go from one to the other and back.
    pub picks: Vec<Picks>,
    /// The label says the opposite of what the item is.
    pub other_corruption: bool,
    pub terms: Terms,
}

/// How much less than its own values the settings allow, in percent.
pub fn slack_of(settings: &Settings) -> i32 {
    100 - settings.similarity
}

impl Choice {
    /// What is chosen from the beginning: the usual things, apart from those the player has decided otherwise about on the
    /// last items of the class.
    pub fn usual(gear: &Gear, settings: &Settings) -> Self {
        let percent = slack_of(settings);
        let picks = |check: &Check| Picks {
            rows: check.rows.iter().map(|row| Picked::usual(row, row.way, percent)).collect(),
            chips: check.chips.iter().map(Picked::of_chip).collect(),
            // A type that is too new cannot be asked for.
            is_exact: check.is_exact && gear.kind.is_some(),
        };
        let mut choice =
            Self { check: 0, picks: gear.checks.iter().map(picks).collect(), other_corruption: false, terms: Terms::default() };
        for (row, is_on) in settings.habits(gear) {
            choice.picks[0].rows[row].is_on = is_on;
        }
        choice
    }

    /// What a search has asked for.
    pub fn of(gear: &Gear, limits: &[(Measure, i32)], settings: &Settings) -> Self {
        let mut choice = Self::usual(gear, settings);
        let is_base = |check: &Check| check.preset == Preset::Base;
        choice.check = gear.checks.iter().position(is_base).filter(|_| has(limits, "base_item")).unwrap_or(0);
        let (check, picks) = (&gear.checks[choice.check], &mut choice.picks[choice.check]);
        for (row, picked) in check.rows.iter().zip(&mut picks.rows) {
            picked.is_on = false;
            for (i, way) in row.ways.iter().enumerate() {
                if picked.read(way.place, limits) {
                    picked.way = i;
                }
            }
        }
        for (chip, picked) in check.chips.iter().zip(&mut picks.chips) {
            picked.is_on = false;
            picked.is_on = picked.read(chip.place, limits) != chip.counts_off;
        }
        picks.is_exact = has(limits, "exact_type");
        choice.other_corruption = has(limits, "other_corruption");
        choice.terms = Terms::of(limits);
        choice
    }

    pub fn picks(&self) -> &Picks {
        &self.picks[self.check]
    }

    pub fn picks_mut(&mut self) -> &mut Picks {
        &mut self.picks[self.check]
    }

    /// How many rows are chosen, also those that are hidden.
    pub fn count(&self) -> usize {
        self.picks().rows.iter().filter(|picked| picked.is_on).count()
    }

    /// The conditions of a search for it, always in the same order.
    pub fn limits(&self, gear: &Gear) -> Limits {
        let (check, picks) = (&gear.checks[self.check], self.picks());
        let rows = check.rows.iter().zip(&picks.rows).filter(|(_, picked)| picked.is_on);
        let rows = rows.flat_map(|(row, picked)| picked.conditions(row.ways[picked.way].place));
        let chips = check.chips.iter().zip(&picks.chips).filter(|(chip, picked)| picked.is_on != chip.counts_off);
        let chips = chips.flat_map(|(chip, picked)| picked.conditions(chip.place));
        let ways =
            [(check.preset == Preset::Base, "base_item"), (picks.is_exact, "exact_type"), (self.other_corruption, "other_corruption")];
        let ways = ways.into_iter().filter(|(on, _)| *on).filter_map(|(_, id)| flag(id));
        let mut all: Limits = rows.chain(chips).chain(ways).chain(self.terms.conditions()).collect();
        all.sort_unstable();
        all.dedup_by_key(|(measure, _)| *measure);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use item::testing::BOOTS;

    fn row(gear: &Gear, choice: &Choice, part: &str) -> usize {
        gear.checks[choice.check].rows.iter().position(|row| row.text.contains(part)).unwrap_or_else(|| panic!("{part}"))
    }

    #[test]
    fn a_choice_survives_the_way_through_a_search() {
        let settings = Settings::default();
        let boots = BOOTS.replace("Quality: +20% (augmented)\n", "");
        let item = item::parse(&boots).unwrap();
        let gear = item.gear().unwrap();
        let usual = Choice::usual(gear, &settings);
        assert_eq!((usual.count(), usual.check, usual.picks().is_exact), (4, 0, false));
        assert_eq!(Choice::of(gear, &usual.limits(gear), &settings), usual);

        let mut choice = usual.clone();
        let (life, speed, armour) = (row(gear, &choice, "Life"), row(gear, &choice, "Speed"), row(gear, &choice, "Armour"));
        let rows = &mut choice.picks_mut().rows;
        (rows[life].least, rows[life].most) = (Some(11_000), Some(13_000));
        (rows[speed].least, rows[speed].most) = (None, None);
        rows[armour].is_on = false;
        let level = choice.picks().chips.len() - 2;
        choice.picks_mut().chips[level] = Picked { is_on: true, way: 0, least: Some(8_000), most: None };
        choice.picks_mut().is_exact = true;
        choice.other_corruption = true;
        choice.terms = Terms { status: Some("any"), listed: Some("1week"), currency: Some("exalted_divine") };
        let limits = choice.limits(gear);
        assert_eq!(Choice::of(gear, &limits, &settings), choice);
        let keys: Vec<String> = limits.iter().map(|(measure, _)| measure.key()).collect();
        for key in
            ["pseudo.pseudo_total_life far", "pseudo.pseudo_increased_movement_speed any", "ilvl", "exact_type", "price_exalted_divine"]
        {
            assert!(keys.iter().any(|known| known == key), "{key}: {keys:?}");
        }

        // The other check is remembered too, and the first one stays as it was.
        let mut choice = usual.clone();
        choice.check = 1;
        let limits = choice.limits(gear);
        assert!(limits.iter().any(|(measure, _)| measure.key() == "base_item"));
        assert_eq!(Choice::of(gear, &limits, &settings), choice);
    }

    #[test]
    fn the_settings_tell_how_much_less_will_do() {
        let item = item::parse(BOOTS).unwrap();
        let gear = item.gear().unwrap();
        let least = |similarity: i32| {
            let choice = Choice::usual(gear, &Settings { similarity, ..Settings::default() });
            choice.picks().rows[row(gear, &choice, "total Elemental")].least
        };
        // A tenth less than 71 would be 63, but no two modifiers of these tiers give less than 67.
        assert_eq!((least(100), least(98), least(90)), (Some(7_100), Some(6_900), Some(6_700)));
    }

    /// "Mirrored" counts when it is switched off: then no mirrored one will do.
    #[test]
    fn a_chip_may_count_when_it_is_off() {
        let settings = Settings::default();
        let item = item::parse(&format!("{BOOTS}--------\nMirrored\n")).unwrap();
        let gear = item.gear().unwrap();
        let mut choice = Choice::usual(gear, &settings);
        let is_there = |choice: &Choice| choice.limits(gear).iter().any(|(measure, _)| measure.key() == "not_mirrored");
        assert!(!is_there(&choice));
        choice.picks_mut().chips.last_mut().unwrap().is_on = false;
        assert!(is_there(&choice));
        assert_eq!(Choice::of(gear, &choice.limits(gear), &settings), choice);
    }
}
