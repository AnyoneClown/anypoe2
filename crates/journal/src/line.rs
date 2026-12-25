//! What one line of the log says.

use super::bosses::{voice, Voice};
use super::when;

/// What the game writes about the player. Everything else is `Other`, and above all what people say to each other.
#[derive(Debug, PartialEq)]
pub(crate) enum Event<'a> {
    /// The game has been started, and the last time it may have ended without a word.
    Start,
    /// The game makes an area for the player, or finds it again. The seed is a number of this very one.
    Area {
        id: &'a str,
        level: u32,
        seed: u32,
    },
    /// The loading screen is gone.
    Loaded,
    /// What the area is called in the language of the game.
    Name(&'a str),
    /// The player is on the way to another area.
    Leaving,
    /// The player has left the game, or lost it.
    Gone,
    /// This one comes or goes, and the player sees it. So it is somebody else, and what happens to them does not matter.
    Seen(&'a str),
    Died(&'a str),
    /// This one has reached a level.
    Grown(&'a str, u32),
    /// A character of the game says something. Who it is matters, and the words do not.
    Speaks(Voice),
    /// The game has seen no key and no click for a quarter of an hour, or it sees them again.
    Idle(bool),
    Other,
}

/// The moment of a line and what it says. `None`: it only goes on with the line before it.
pub(crate) fn read(line: &str) -> Option<(i64, Event<'_>)> {
    let at = when::read(line.get(..19)?)?;
    Some((at, event(line.get(20..).unwrap_or_default()).unwrap_or(Event::Other)))
}

fn event(line: &str) -> Option<Event<'_>> {
    if line.starts_with("***** LOG FILE OPENING") {
        return Some(Event::Start);
    }
    // `23239562 bdfe0c38 [INFO Client 14168] ` comes before the words of the game. The words of people never come right
    // after it: the name of who says them does, or a sign for the channel.
    let (_, words) = line.split_once(" Client ")?;
    let (process, words) = words.split_once("] ")?;
    if process.bytes().any(|byte| !byte.is_ascii_digit()) {
        return None;
    }
    let between = |from: &str, to: &str| words.strip_prefix(from)?.strip_suffix(to);
    if let Some(words) = words.strip_prefix(": ") {
        return about_somebody(words);
    }
    if let Some(name) = between("[SCENE] Set Source [", "]") {
        return (name != "(null)" && name != "(unknown)").then_some(Event::Name(name));
    }
    if let Some(words) = words.strip_prefix("Generating level ") {
        let (level, words) = words.split_once(" area \"")?;
        let (id, seed) = words.split_once("\" with seed ")?;
        return Some(Event::Area { id, level: level.parse().ok()?, seed: seed.parse().ok()? });
    }
    if words.starts_with("Got Instance Details") {
        return Some(Event::Leaving);
    }
    if words.starts_with("[LOADING SCREEN]") {
        return Some(Event::Loaded);
    }
    if let Some(voice) = words.split_once(": ").and_then(|(who, words)| voice(who, words)) {
        return Some(Event::Speaks(voice));
    }
    let is_login = words.strip_prefix("Async connecting to ").is_some_and(|place| place.contains(".login"));
    (is_login || words.starts_with("Closing game") || words.starts_with("Abnormal disconnect")).then_some(Event::Gone)
}

/// Only an English game writes these words.
fn about_somebody(words: &str) -> Option<Event<'_>> {
    if let Some(mode) = words.strip_prefix("AFK mode is now ") {
        return Some(Event::Idle(mode.starts_with("ON")));
    }
    // A name has no spaces, so it cannot pretend to be one of these sentences.
    let (name, words) = words.split_once(' ')?;
    match words {
        "has been slain." | "has committed suicide." => Some(Event::Died(name)),
        "has joined the area." | "has left the area." => Some(Event::Seen(name)),
        // The class stands between them, and it may have two words.
        _ => {
            let (_, level) = words.strip_prefix('(')?.split_once(") is now level ")?;
            Some(Event::Grown(name, level.parse().ok()?))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(words: &str) -> Event<'_> {
        // The words come from the test, so they live as long as it does.
        let line = format!("2026/12/24 19:11:52 34936593 2caa061b [DEBUG Client 13192] {words}").leak();
        read(line).unwrap().1
    }

    #[test]
    fn the_words_of_the_game_are_understood() {
        for (words, event) in [
            ("Generating level 80 area \"MapAugury\" with seed 2871217369", Event::Area { id: "MapAugury", level: 80, seed: 2871217369 }),
            ("[LOADING SCREEN] (Felled Hideout) Duration = 1.17848 seconds", Event::Loaded),
            ("[SCENE] Set Source [Augury]", Event::Name("Augury")),
            ("[SCENE] Set Source [(null)]", Event::Other),
            ("[SCENE] Set Source [(unknown)]", Event::Other),
            ("Got Instance Details from login server", Event::Leaving),
            ("Closing game gracefully", Event::Gone),
            ("Abnormal disconnect: An unexpected disconnection occurred.", Event::Gone),
            ("Async connecting to fra02.login.pathofexile2.com:20481", Event::Gone),
            ("Async connecting to somewhere else", Event::Other),
            (": Somebody has been slain.", Event::Died("Somebody")),
            (": Somebody has committed suicide.", Event::Died("Somebody")),
            (": Somebody has joined the area.", Event::Seen("Somebody")),
            (": Somebody has left the area.", Event::Seen("Somebody")),
            (": Somebody (Blood Mage) is now level 95", Event::Grown("Somebody", 95)),
            ("The Raven: Look!", Event::Speaks(voice("The Raven", "Look!").unwrap())),
            (": AFK mode is now ON. Autoreply \"This player is AFK.\"", Event::Idle(true)),
            (": AFK mode is now OFF.", Event::Idle(false)),
        ] {
            assert_eq!(says(words), event, "{words}");
        }
        assert_eq!(read("2026/12/24 17:09:47 ***** LOG FILE OPENING *****").unwrap().1, Event::Start);
    }

    #[test]
    fn nobody_can_pretend_to_be_the_game() {
        for words in [
            "Somebody: : Player has been slain.",
            "#Somebody: Generating level 80 area \"MapAugury\" with seed 1",
            "@From Somebody: Client 1] Generating level 80 area \"MapAugury\" with seed 1",
            "$Somebody: [SCENE] Set Source [Augury]",
            "Somebody: Got Instance Details from login server",
            ": Somebody else has been slain.",
            "Somebody: : Player (Witch) is now level 95",
            "Somebody: The Raven: Look!",
            "<Guild> Somebody: The Raven: Look!",
            "#Somebody: The Raven: Look!",
            "Raven: Look!",
        ] {
            assert_eq!(says(words), Event::Other, "{words}");
        }
        // A message of several lines.
        assert_eq!(read("Generating level 80 area \"MapAugury\" with seed 1"), None);
        assert_eq!(read(""), None);
        assert_eq!(read("ключ до карти та ще кілька слів після нього"), None);
    }
}
