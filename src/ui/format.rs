//! Numbers, prices and times as people read them.

use crate::item::Measure;
use crate::trade::Rates;

/// At most one digit after the point, and none when it is zero.
pub fn number(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map(str::to_string).unwrap_or(text)
}

/// The value of a property or a modifier: `29`, `+7%` of something is `7%`, and 25% less is `−25%`.
pub fn measure(measure: Measure, value: i32) -> String {
    if measure.is_flag() {
        return "yes".into();
    }
    let percent = measure.stat().is_some_and(|s| s.text.contains("#%"));
    format!("{}{}{}", if value < 0 { "−" } else { "" }, value.abs(), if percent { "%" } else { "" })
}

/// Large values are shown in Divine Orbs once their rate is known.
pub fn value(ex: f64, rates: Option<&Rates>) -> String {
    match rates.and_then(|r| r.get("divine")) {
        Some(div) if ex >= div => format!("{} div", number(ex / div)),
        _ if ex >= 10.0 => format!("{ex:.0} ex"),
        _ => format!("{} ex", number(ex)),
    }
}

pub fn range(low: f64, high: f64, rates: Option<&Rates>) -> String {
    let (a, b) = (value(low, rates), value(high, rates));
    if a == b {
        return a;
    }
    // "3 – 12 ex" instead of "3 ex – 12 ex"
    match (a.rsplit_once(' '), b.rsplit_once(' ')) {
        (Some((low, a_unit)), Some((_, b_unit))) if a_unit == b_unit => format!("{low} – {b}"),
        _ => format!("{a} – {b}"),
    }
}

pub fn ago(seconds: i64) -> String {
    match seconds.max(0) / 60 {
        0 => "just now".into(),
        m @ 1..=59 => format!("{m} min ago"),
        m @ 60..=1439 => format!("{} h ago", m / 60),
        m => format!("{} d ago", m / 1440),
    }
}

pub fn countdown(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn period(seconds: u32) -> String {
    match seconds {
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

/// The name of a currency on trade → a short one for the lists and the full one.
pub fn currency_names(id: &str) -> (&str, &str) {
    match id {
        "exalted" => ("ex", "Exalted Orb"),
        "divine" => ("div", "Divine Orb"),
        "chaos" => ("chaos", "Chaos Orb"),
        "greater-exalted-orb" => ("g. ex", "Greater Exalted Orb"),
        "perfect-exalted-orb" => ("p. ex", "Perfect Exalted Orb"),
        "greater-chaos-orb" => ("g. chaos", "Greater Chaos Orb"),
        "perfect-chaos-orb" => ("p. chaos", "Perfect Chaos Orb"),
        "regal" => ("regal", "Regal Orb"),
        "greater-regal-orb" => ("g. regal", "Greater Regal Orb"),
        "perfect-regal-orb" => ("p. regal", "Perfect Regal Orb"),
        "alch" => ("alch", "Orb of Alchemy"),
        "vaal" => ("vaal", "Vaal Orb"),
        "annul" => ("annul", "Orb of Annulment"),
        "chance" => ("chance", "Orb of Chance"),
        "aug" => ("aug", "Orb of Augmentation"),
        "greater-orb-of-augmentation" => ("g. aug", "Greater Orb of Augmentation"),
        "perfect-orb-of-augmentation" => ("p. aug", "Perfect Orb of Augmentation"),
        "transmute" => ("trans", "Orb of Transmutation"),
        "greater-orb-of-transmutation" => ("g. trans", "Greater Orb of Transmutation"),
        "perfect-orb-of-transmutation" => ("p. trans", "Perfect Orb of Transmutation"),
        "mirror" => ("mirror", "Mirror of Kalandra"),
        other => (other, other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_naturally() {
        let rates = Rates::fixed(&[("divine", 300.0)]);
        assert_eq!(
            (value(3.0, Some(&rates)), value(450.0, Some(&rates)), value(450.0, None)),
            ("3 ex".into(), "1.5 div".into(), "450 ex".into())
        );
        assert_eq!(range(3.0, 3.0, None), "3 ex");
        assert_eq!(range(3.0, 12.4, None), "3 – 12 ex");
        assert_eq!(range(290.0, 600.0, Some(&rates)), "290 ex – 2 div");
        assert_eq!((ago(-5), ago(300), ago(7200)), ("just now".into(), "5 min ago".into(), "2 h ago".into()));
        assert_eq!((ago(200_000), countdown(154), countdown(5)), ("2 d ago".into(), "2:34".into(), "0:05".into()));
        assert_eq!((period(10), period(300), period(21600)), ("10 s".into(), "5 min".into(), "6 h".into()));
    }
}
