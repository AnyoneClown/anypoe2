//! Who speaks in the log: the bosses of the maps, and those who come with a mechanic.
//!
//! The words of a character stand in the log like those of a player who says something to everybody near. But the name of a
//! player has no spaces, so nobody can pretend to be one who has two names. Whoever has only one is known by the whole
//! sentence. The sentences themselves are not kept.

use super::Happened;
use std::collections::HashMap;
use std::sync::OnceLock;

/// What is known about somebody who has said something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Voice {
    /// As it is written in the table.
    name: &'static str,
    /// What the player has met with them, wherever that was.
    pub met: Option<Happened>,
    /// A boss says this only when he is killed.
    pub is_last: bool,
}

/// They wander from map to map. The game has changed how some of them are written, but only the case and the hyphens.
const EXILES: [&str; 12] = [
    "Taua, the Ruthless",
    "Raok, the Bloodthirsty",
    "Vasa, of the Death Akhara",
    "Sondar, the Stormbinder",
    "Ulfred, the Afflicted",
    "Drusian, the Artillerist",
    "Hesperia, the Arcane Tempest",
    "Adrienne, the Malignant Rose",
    "Nyassa, the Flaming Hand",
    "Bronnach, the Manhunter",
    "Ciara, the Curse Weaver",
    "Doran, the Deft",
];

/// Delwyn follows a wisp with the player. These few are enough: hardly ever does he come and say none of them.
const OF_DELWYN: [&str; 16] = [
    "Good timin'—the Spirit is near!",
    "Fancy seein' you here.",
    "That's the one—put it down!",
    "Spirit, guide us!",
    "You sensed it too, did ya? The Spirit is near.",
    "Up for another hunt, are ya?",
    "Ready to hunt?",
    "Look sharp—that beast is marked!",
    "We meet again!",
    "There's our target—strike fast!",
    "No time to tarry!",
    "We're losin' it!",
    "There it is—let's move!",
    "The Spirit's made its choice—time to finish this!",
    "Follow that wisp!",
    "Strike true!",
];

/// What some of the bosses say when they are killed. Most of them say nothing, so their death is not known.
const LAST_WORDS: [&str; 22] = [
    "The Mists remain...",
    "Ah! My flesh is unimportant...",
    "The Serpent Clan shall rise again...",
    "He'll flay you slow...",
    "The Thane will have your head...",
    "Argh... was I...?",
    "Argh... forgive me...",
    "Do not... believe his lies...",
    "Together... at last...",
    "Yama sees you. You are worthy.",
    "We could have been... so much more.",
    "A prince denied his throne...",
    "My empire... unborn...",
    "I will not yield!",
    "I'm too GORGEOUS to dieeee!",
    "You stand in the way of the truth...",
    "Damn you... and damn your foul gods!",
    "You... are a worthy adversary...",
    "Tha slabhraidhean an dorchadais gar cuairteachadh!",
    "If they obtain the Mother Soul... our civilization died... for nothing.",
    "It must be protected... at all costs...",
    "The Mother Soul... must prevail...",
];

struct Area {
    bosses: &'static [&'static str],
    /// Everybody whose words tell that the boss is there.
    voices: Vec<&'static str>,
}

struct Tables {
    areas: HashMap<&'static str, Area>,
    /// From the name as [`plain`] makes it.
    voices: HashMap<String, (&'static str, Option<Happened>)>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut areas = HashMap::new();
        for line in include_str!("bosses.txt").lines().filter(|line| !line.starts_with('#')) {
            let mut parts = line.split('\t');
            let mut names = || parts.next().unwrap_or_default().split(" & ").filter(|name| !name.is_empty()).collect::<Vec<_>>();
            let (id, bosses) = (names()[0], names());
            let voices = [bosses.clone(), names()].concat();
            areas.insert(id, Area { bosses: bosses.leak(), voices });
        }
        let mut voices: HashMap<_, _> =
            areas.values().flat_map(|area: &Area| &area.voices).map(|name| (plain(name), (*name, None))).collect();
        let others = [("The Raven", Happened::Delirium), ("The King in the Mists", Happened::Ritual), ("Delwyn", Happened::Wisp)];
        for (name, met) in others.into_iter().chain(EXILES.map(|name| (name, Happened::Exile(name)))) {
            voices.insert(plain(name), (name, Some(met)));
        }
        Tables { areas, voices }
    })
}

/// A name without what the game has written now this way and now that.
fn plain(name: &str) -> String {
    name.chars().filter(|sign| *sign != ',').map(|sign| if sign == '-' { ' ' } else { sign.to_ascii_lowercase() }).collect()
}

/// The bosses of this area. None of them for one that is not in the table, such as a new map.
pub(crate) fn of(id: &str) -> &'static [&'static str] {
    area(id).map_or(&[], |area| area.bosses)
}

fn area(id: &str) -> Option<&'static Area> {
    tables().areas.get(id.strip_suffix("_Quest").unwrap_or(id))
}

/// Who says this, if it is anybody the player wants to know about.
pub(crate) fn voice(who: &str, words: &str) -> Option<Voice> {
    let words = words.trim_end();
    if !who.contains(' ') && !(who == "Delwyn" && OF_DELWYN.contains(&words)) {
        return None;
    }
    let (name, met) = *tables().voices.get(&plain(who))?;
    Some(Voice { name, met, is_last: LAST_WORDS.iter().any(|last| words.contains(last)) })
}

impl Voice {
    /// It is the boss of this area, or one who speaks for him.
    pub fn is_boss_of(&self, id: &str) -> bool {
        area(id).is_some_and(|area| area.voices.contains(&self.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_area_has_its_bosses() {
        assert_eq!(tables().areas.len(), 116);
        assert!(tables().areas.values().all(|area| !area.bosses.is_empty() && area.voices.iter().all(|name| name.contains(' '))));
        assert_eq!(of("MapAugury"), ["Gressor-Kul, the Apex"]);
        assert_eq!(of("MapEpitaph"), ["Tycho, the Black Praetor", "Saphira, The Dread Consort"]);
        assert_eq!(of("MapUberBoss_IronCitadel_Quest"), of("MapUberBoss_IronCitadel"));
        assert!(of("MapOfTheNextPatch").is_empty() && of("HideoutFelled").is_empty());
    }

    #[test]
    fn a_boss_is_known_by_the_name_and_the_area() {
        let boss = voice("Thariel, the Umbral Wraith", "Leave this place.").unwrap();
        assert!(boss.is_boss_of("MapSnowfall") && !boss.is_boss_of("MapAugury"));
        assert_eq!((boss.met, boss.is_last), (None, false));
        assert!(voice("Thariel, the Umbral Wraith", "The Mists remain... ").unwrap().is_last);
        assert!(voice("Acheron, Priest of the Damned", "Ugh! No! <i>{Noo!} I will not yield!").unwrap().is_last);
        assert!(voice("Vel Anxa, of the Order", "Anything").unwrap().is_boss_of("MapPit"), "he speaks for the boss");
    }

    #[test]
    fn those_who_come_with_a_mechanic_are_known() {
        let met = |who: &str, words: &str| voice(who, words).and_then(|voice| voice.met);
        assert_eq!(met("The Raven", "Look!"), Some(Happened::Delirium));
        assert_eq!(met("The King in the Mists", "More."), Some(Happened::Ritual));
        assert_eq!(met("Delwyn", "Ready to hunt? "), Some(Happened::Wisp));
        for name in ["Ciara, the Curse-Weaver", "Ciara, The Curse Weaver", "Ciara the Curse-Weaver"] {
            assert_eq!(met(name, "Die!"), Some(Happened::Exile("Ciara, the Curse Weaver")), "{name}");
        }
    }

    #[test]
    fn a_player_cannot_pretend_to_be_a_character() {
        for (who, words) in [
            ("Raven", "Look!"),
            ("Delwyn", "sell me this"),
            ("Thariel", "The Mists remain..."),
            ("<The> Raven", "Look!"),
            ("<Guild> Somebody", "The Mists remain..."),
        ] {
            assert_eq!(voice(who, words), None, "{who}");
        }
    }
}
