//! The experience of a character, and what the game writes over its bar.

/// The experience a character has with every level when it has just reached it.
#[rustfmt::skip]
const LEVELS: [u64; 100] = [
    0, 525, 1760, 3781, 7184, 12186, 19324, 29377, 43181, 61693,
    85990, 117506, 157384, 207736, 269997, 346462, 439268, 551295, 685171, 843709,
    1030734, 1249629, 1504995, 1800847, 2142652, 2535122, 2984677, 3496798, 4080655, 4742836,
    5490247, 6334393, 7283446, 8348398, 9541110, 10874351, 12361842, 14018289, 15859432, 17905634,
    20171471, 22679999, 25456123, 28517857, 31897771, 35621447, 39721017, 44225461, 49176560, 54607467,
    60565335, 67094245, 74247659, 82075627, 90631041, 99984974, 110197515, 121340161, 133497202, 146749362,
    161191120, 176922628, 194049893, 212684946, 232956711, 255001620, 278952403, 304972236, 333233648, 363906163,
    397194041, 433312945, 472476370, 514937180, 560961898, 610815862, 664824416, 723298169, 786612664, 855129128,
    929261318, 1009443795, 1096169525, 1189918242, 1291270350, 1400795257, 1519130326, 1646943474, 1784977296, 1934009687,
    2094900291, 2268549086, 2455921256, 2658074992, 2876116901, 3111280300, 3364828162, 3638186694, 3932818530, 4250334444,
];

/// How far a character has come. Two of them are compared by all the experience they have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Experience(u64);

impl Experience {
    /// `None`: no character can have as much.
    pub fn new(points: u64) -> Option<Self> {
        (points <= LEVELS[99]).then_some(Self(points))
    }

    /// That of a character who has just reached this level.
    pub fn at(level: u32) -> Option<Self> {
        LEVELS.get((level as usize).checked_sub(1)?).copied().map(Self)
    }

    pub fn points(self) -> u64 {
        self.0
    }

    pub fn level(self) -> u32 {
        LEVELS.partition_point(|start| *start <= self.0) as u32
    }

    fn start(self) -> u64 {
        LEVELS[self.level() as usize - 1]
    }

    /// How much more it takes to the next level. Nothing for the last one.
    pub fn left(self) -> u64 {
        LEVELS.get(self.level() as usize).map_or(0, |next| next - self.0)
    }

    /// All the experience between this level and the next one.
    pub fn whole(self) -> u64 {
        self.0 - self.start() + self.left()
    }

    /// How much of the level is behind, from 0 to 1.
    pub fn share(self) -> f64 {
        (self.0 - self.start()) as f64 / self.whole().max(1) as f64
    }

    /// The level with the share in it, so that the difference of two is what has been gained.
    pub fn height(self) -> f64 {
        self.level() as f64 + self.share()
    }
}

/// A piece of text in a picture, and where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub text: String,
    pub left: f32,
    pub top: f32,
    pub height: f32,
}

/// Finds the experience in what stands over its bar, in the language and with the separators of the game:
///
/// ```text
/// Level 95 (35%)
/// Current Exp: 2,958,905,000 / Next Level: 3,111,280,300
/// Exp Per Hour: 73,120,400
/// ```
///
/// The words were recognized in a picture, so some of them may be wrong or missing. The experience has to be within the
/// level of the first line and to agree with the share beside it.
pub fn read(words: &[Words]) -> Option<Reading> {
    let rows = rows(words);
    let (above, below): (Vec<&String>, Vec<&String>) = rows.iter().partition(|row| row.contains('%'));
    let below: Vec<Vec<u64>> = below.into_iter().map(|row| numbers(row)).collect();
    let shown = above.first().map(|row| numbers(row));
    // Nobody can get any further, so there is nothing within this level.
    let last = LEVELS[99];
    if shown.as_deref().is_some_and(|numbers| numbers.first() == Some(&100)) {
        return below.iter().flatten().any(|number| *number == last).then_some(Reading { experience: Experience(last), is_sure: true });
    }
    let level = match shown.as_deref() {
        Some([level @ 1..=99, ..]) => *level as usize,
        // Its line could not be read, but the number of points that ends it belongs to no other level.
        _ => below.iter().flatten().find_map(|number| LEVELS[1..].binary_search(number).ok())? + 1,
    };
    let (start, end) = (LEVELS[level - 1], LEVELS[level]);
    let agrees = |experience: Experience| match shown.as_deref() {
        Some([_, share @ 0..=100, ..]) => (experience.share() * 100.0 - *share as f64).abs() < 1.5,
        _ => true,
    };
    // A slash may be read as a 1, and a key of a skill may stand there too, but none of them is within the level.
    let inside = below.iter().flatten().filter(|number| (start..end).contains(number)).map(|number| Experience(*number));
    let mut inside = inside.filter(|experience| agrees(*experience));
    let experience = inside.next()?;
    let is_only = inside.all(|other| other == experience);
    is_only.then(|| Reading { experience, is_sure: below.iter().flatten().any(|number| *number == end) })
}

/// What was found in one picture of the words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub experience: Experience,
    /// The number after it was read too, and it is right to the last digit.
    pub is_sure: bool,
}

/// The text of every line from top to bottom. One of them may have been cut in two.
fn rows(words: &[Words]) -> Vec<String> {
    let mut words: Vec<&Words> = words.iter().collect();
    words.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut rows: Vec<Vec<&Words>> = Vec::new();
    for word in words {
        let middle = word.top + word.height / 2.0;
        match rows.last_mut() {
            Some(row) if middle <= row[0].top + row[0].height => row.push(word),
            _ => rows.push(vec![word]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.left.total_cmp(&b.left));
    }
    rows.iter().map(|row| row.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ")).collect()
}

/// All the numbers in a text. Their groups of digits are separated as in the language of the game, and a separator may
/// have been overlooked. A space separates two numbers too, so only three digits after it belong to the one before.
fn numbers(text: &str) -> Vec<u64> {
    let letters: Vec<char> = text.chars().collect();
    let is_digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
    let is_group = |at: usize| (0..3).all(|next| is_digit(at + next)) && !is_digit(at + 3);
    let mut found = Vec::new();
    let mut at = 0;
    while at < letters.len() {
        if !is_digit(at) {
            at += 1;
            continue;
        }
        let mut number = 0u64;
        loop {
            while is_digit(at) {
                number = number.saturating_mul(10).saturating_add(letters[at] as u64 - '0' as u64);
                at += 1;
            }
            let goes_on = match letters.get(at) {
                Some('.' | ',' | '\'' | '’' | '\u{a0}' | '\u{202f}') => {
                    // It may stand apart from the digits after it.
                    at += (letters.get(at + 1) == Some(&' ') && is_group(at + 2)) as usize;
                    is_digit(at + 1)
                }
                Some(' ') => is_group(at + 1),
                _ => false,
            };
            if !goes_on {
                break;
            }
            at += 1;
        }
        found.push(number);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines below each other.
    fn lines(texts: &[&str]) -> Vec<Words> {
        let place = |(number, text): (usize, &&str)| Words { text: text.to_string(), left: 0.0, top: 24.0 * number as f32, height: 20.0 };
        texts.iter().enumerate().map(place).collect()
    }

    fn points(texts: &[&str]) -> Option<u64> {
        read(&lines(texts)).filter(|reading| reading.is_sure).map(|reading| reading.experience.points())
    }

    #[test]
    fn the_experience_is_read_with_the_separators_of_every_language() {
        for (texts, wanted) in [
            (["Level 99 (1%)", "Current Exp: 3.937.469.451 / Next Level: 4.250.334.444"], 3_937_469_451),
            (["Level 6 (2%)", "Current Exp: 12,345 / Next Level: 19,324"], 12_345),
            (["Уровень 99 (1%)", "Опыт: 3 937 469 451 / 4 250 334 444"], 3_937_469_451),
            (["Stufe 1 (99%)", "Erfahrung: 524 / Nächste Stufe: 525"], 524),
            (["Niveau 99 (1 %)", "3\u{202f}937\u{202f}469\u{202f}451 / 4\u{202f}250\u{202f}334\u{202f}444"], 3_937_469_451),
        ] {
            assert_eq!(points(&texts), Some(wanted), "{texts:?}");
        }
    }

    #[test]
    fn small_mistakes_of_the_recognition_do_no_harm() {
        let above = "Level 94 (17%)";
        for row in [
            "Current Exp: 2.694.647.785 1 Next Level: 2.876.116.901",
            "Current Exp: 2694.647785 / Next Level: 2.876116.901 M4",
            "Current Exp: 2. 694. 647. 785/ Next Level: 2 876, 116 901",
            "wtb 5 div Current Exp: 2.694.647.785 / Next Level: 2.876.116.901",
        ] {
            assert_eq!(points(&[above, row, "Exp Per Hour: 45.878.736"]), Some(2_694_647_785), "{row}");
        }
        // The line above it is of no use, and one is cut in two pieces.
        assert_eq!(points(&["Level 94 (160/0)", "Current Exp: 2.694.647.785 / Next Level: 2.876.116.901"]), Some(2_694_647_785));
        let mut words = lines(&["Level 94 (17%)", "Current Exp: 2.694.647.785 1 Next Level:"]);
        words.push(Words { text: "2.876.116.901".into(), left: 340.0, top: 27.0, height: 14.0 });
        words.rotate_left(1);
        assert_eq!(read(&words).map(|reading| reading.experience.points()), Some(2_694_647_785));
    }

    #[test]
    fn the_last_level_is_read_too() {
        assert_eq!(points(&["Level 100 (0%)", "Current Exp: 4,250,334,444"]), Some(4_250_334_444));
        assert_eq!(points(&["Level 100 (0%)", "Current Exp: 2,694,647,785 / Next Level: 2,876,116,901"]), None);
    }

    #[test]
    fn what_cannot_be_right_is_not_taken() {
        for texts in [
            ["Level 9 (55%)", "Current Exp:"],
            ["Highlight Items", ""],
            ["", "Current Exp: 2.694.647.785 / Next Level: 2.876.116.190"],
            ["Level 94 (17%)", "Current Exp: 2.694.647 / Next Level: 2.876.116.901"],
            ["Level 93 (17%)", "Current Exp: 2.694.647.785 / Next Level: 2.876.116.901"],
            // A 6 was read as a 7, and the share tells.
            ["Level 94 (17%)", "Current Exp: 2.794.647.785 / Next Level: 2.876.116.901"],
            ["Level 94 (17%)", "2.694.647.985 Current Exp: 2.694.647.785 / Next Level: 2.876.116.901"],
        ] {
            assert_eq!(points(&texts), None, "{texts:?}");
        }
        assert_eq!(read(&[]), None);
    }

    #[test]
    fn the_number_after_it_makes_it_sure() {
        let sure = |row: &str| read(&lines(&["Level 94 (17%)", row])).map(|reading| (reading.experience.points(), reading.is_sure));
        assert_eq!(sure("Current Exp: 2.694.647.785 / Next Level: 2.876.116.901"), Some((2_694_647_785, true)));
        for row in ["Current Exp: 2.694.647.785 / Next Level:", "Current Exp: 2.694.647.785 / Next Level: 2.876.116.190"] {
            assert_eq!(sure(row), Some((2_694_647_785, false)), "{row}");
        }
    }

    #[test]
    fn a_character_knows_how_far_the_next_level_is() {
        let at = |points| Experience::new(points).unwrap();
        assert_eq!((at(0).level(), at(524).level(), at(525).level()), (1, 1, 2));
        let half = at((LEVELS[94] + LEVELS[95]) / 2);
        assert!(half.level() == 95 && (half.share() - 0.5).abs() < 1e-6 && (half.height() - 95.5).abs() < 1e-6);
        assert_eq!(half.left() + (half.points() - LEVELS[94]), half.whole());
        let last = at(LEVELS[99]);
        assert_eq!((last.level(), last.left(), last.share()), (100, 0, 0.0));
        assert_eq!(Experience::new(LEVELS[99] + 1), None);
        assert!(LEVELS.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
