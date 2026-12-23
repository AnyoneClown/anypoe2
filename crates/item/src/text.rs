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

/// `"Monsters have 18(15-20)% chance… — Unscalable Value"` → `"Monsters have 18% chance…"`.
pub(super) fn without_ranges(line: &str) -> String {
    let line = line.split(" — ").next().unwrap_or(line);
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('(') {
        let after_number = rest[..open].ends_with(|c: char| c.is_ascii_digit());
        let close = rest[open..].find(')').map(|i| open + i);
        match close {
            Some(close) if after_number && rest[open + 1..close].chars().all(|c| c.is_ascii_digit() || "-+.".contains(c)) => {
                result.push_str(&rest[..open]);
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
    }

    #[test]
    fn links_in_texts_are_removed() {
        assert_eq!(without_links("Unstable [ContainsBreach|Breaches] spawn 3 [Rare] Monsters"), "Unstable Breaches spawn 3 Rare Monsters");
        assert_eq!(without_links("a [broken link"), "a [broken link");
    }
}
