//! Small tools for the text the game copies.

/// What the lines after a header are.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Inside {
    Nothing,
    Implicit,
    Modifier,
}

/// What a line turned out to be.
pub(super) enum Line {
    /// Nothing that is known for this kind of items.
    Unknown,
    Known,
    /// A modifier, which takes this many lines. `stat` is what it is on trade.
    Modifier {
        text: String,
        stat: Option<(usize, i32)>,
        lines: usize,
    },
}

/// Which end of a range.
#[derive(Clone, Copy)]
pub(super) enum End {
    First,
    Last,
}

/// `"Monsters have 18(15-20)% chance… — Unscalable Value"` → `"Monsters have 18% chance…"`.
pub(super) fn without_ranges(line: &str) -> String {
    replace_ranges(line, |own, _| own.to_string())
}

/// The same with one end of every range in place of the value: `"Monsters have 15% chance…"`.
pub(super) fn with_ranges(line: &str, end: End) -> String {
    replace_ranges(line, |own, range| {
        // The first letter may be the sign of the number.
        let middle = range.char_indices().skip(1).find(|(_, c)| *c == '-').map(|(at, _)| at);
        let (first, last) = middle.map_or((range, range), |at| (&range[..at], &range[at + 1..]));
        let chosen = match end {
            End::First => first,
            End::Last => last,
        };
        let has_sign = |text: &str| text.starts_with(['+', '-']);
        let sign = if own.starts_with('+') && !has_sign(chosen) { "+" } else { "" };
        if chosen.contains(|c: char| c.is_ascii_digit()) {
            format!("{sign}{chosen}")
        } else {
            own.to_string()
        }
    })
}

/// The same without brackets that stand right behind a word: `Legacy of Gold(Amethyst-Topaz)` → `Legacy of Gold`. `None`: there
/// are none.
pub(super) fn without_notes(text: &str) -> Option<String> {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find(['(', '（']) {
        let Some((close, bracket)) = rest[open..].char_indices().find(|(_, c)| matches!(c, ')' | '）')) else { break };
        let end = open + close + bracket.len_utf8();
        let is_behind_word = rest[..open].ends_with(|c: char| !c.is_whitespace());
        result += &rest[..if is_behind_word { open } else { end }];
        rest = &rest[end..];
    }
    result += rest;
    (result != text).then_some(result)
}

/// `change` gets every number that has a range, with its sign, and the range.
fn replace_ranges(line: &str, change: impl Fn(&str, &str) -> String) -> String {
    let line = line.split(" — ").next().unwrap_or(line);
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('(') {
        let before = &rest[..open];
        let words = before.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ','));
        let words = words.strip_suffix(['+', '-']).unwrap_or(words);
        let close = rest[open..].find(')').map(|i| open + i);
        match close {
            Some(close)
                if before.ends_with(|c: char| c.is_ascii_digit())
                    && rest[open + 1..close].chars().all(|c| c.is_ascii_digit() || "-+.".contains(c)) =>
            {
                result += words;
                result += &change(&before[words.len()..], &rest[open + 1..close]);
                rest = &rest[close + 1..];
            }
            _ => {
                result.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    result + rest
}

pub(super) fn mod_template(line: &str) -> String {
    let mut template = String::with_capacity(line.len());
    let mut in_number = false;
    for c in line.chars() {
        let digit = c.is_ascii_digit() || (in_number && c == '.');
        if !digit {
            template.push(c);
        } else if !in_number {
            template.push('#');
        }
        in_number = digit;
    }
    template
}

/// `"Pack Size: +29% (augmented)"` → `("Pack Size", "+29% (augmented)")`.
/// Clients differ in the colon and in the spaces around it (French has a non-breaking one).
pub(super) fn split_label(line: &str) -> Option<(&str, &str)> {
    let (label, value) = line.split_once([':', '：'])?;
    Some((label.trim(), value.trim()))
}

pub(super) fn labelled<'a>(line: &'a str, labels: &[&str]) -> Option<&'a str> {
    split_label(line).filter(|(label, _)| labels.contains(label)).map(|(_, value)| value)
}

/// `[ContainsBreach|Breaches] in Map have 4% reduced [Pack] Size` → `Breaches in Map have 4% reduced Pack Size`
pub(super) fn without_links(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, link)) = rest.split_once('[') {
        let Some((link, after)) = link.split_once(']') else { break };
        result += before;
        result += link.rsplit_once('|').map_or(link, |(_, shown)| shown);
        rest = after;
    }
    result + rest
}

/// The first whole number in a string: `"+52% (augmented)"` → 52.
pub fn first_int(s: &str) -> Option<i32> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let digits = &s[start..];
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let value: i32 = digits[..end].parse().ok()?;
    Some(if s[..start].ends_with('-') { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_templates_ignore_rolls() {
        assert_eq!(mod_template("Monsters have 18% chance to Poison on Hit"), "Monsters have #% chance to Poison on Hit");
        assert_eq!(mod_template("+1.5% to (hidden) 20"), "+#% to (hidden) #");
        assert_eq!(without_ranges("Players have -12(-10--15)% to X (Y) 3(2.5-4)"), "Players have -12% to X (Y) 3");
        let ends = |line| [End::First, End::Last].map(|end| with_ranges(line, end));
        assert_eq!(ends("+38(36-40)% to X"), ["+36% to X", "+40% to X"]);
        assert_eq!(ends("have -12(-10--15)% to X (Y) 3(2.5-4), 7(7)"), ["have -10% to X (Y) 2.5, 7", "have -15% to X (Y) 4, 7"]);
        assert_eq!(ends("Adds 54(37-55) to 94(63-94) Y — Unscalable Value"), ["Adds 37 to 63 Y", "Adds 55 to 94 Y"]);
        assert_eq!(ends("5% increased Light Radius"), ["5% increased Light Radius"; 2]);
    }

    #[test]
    fn what_stands_right_behind_a_word_is_a_note() {
        assert_eq!(without_notes("Legacy of Gold(Amethyst-Topaz)").as_deref(), Some("Legacy of Gold"));
        assert_eq!(without_notes("Radius of Wicked Ward() can (X) be").as_deref(), Some("Radius of Wicked Ward can (X) be"));
        assert_eq!(without_notes("獻祭給柯戈（阿姆納姆-烏拉曼）以示").as_deref(), Some("獻祭給柯戈以示"));
        assert_eq!((without_notes("5% to (X) Y"), without_notes("broken(")), (None, None));
    }

    #[test]
    fn links_in_texts_are_removed() {
        assert_eq!(without_links("Unstable [ContainsBreach|Breaches] spawn 3 [Rare] Monsters"), "Unstable Breaches spawn 3 Rare Monsters");
        assert_eq!(without_links("a [broken link"), "a [broken link");
    }
}
