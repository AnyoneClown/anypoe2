//! Numbers, prices and times as people read them.

use item::gear::{digits, Source};
use item::Measure;
use pricing::Price;
use trade::{currency_names, Rates};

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
    if let Some(known) = measure.of_gear() {
        return format!("{}{}", digits(value).replace('-', "−"), if known.text.contains("#%") { "%" } else { "" });
    }
    let percent = measure.stat().is_some_and(|s| s.text.contains("#%"));
    format!("{}{}{}", if value < 0 { "−" } else { "" }, value.abs(), if percent { "%" } else { "" })
}

/// A value in hundredths for a narrow column: the larger it is, the less a part of it matters.
pub fn narrow(value: i32) -> String {
    let step = match value.abs() {
        10_000.. => 100,
        1_000.. => 10,
        _ => 1,
    };
    digits((value as f64 / step as f64).round() as i32 * step)
}

/// What the most wanted modifiers are called above a narrow column: a part of their text, and the word for it. The first
/// one that fits counts.
const CODES: [(&str, &str); 40] = [
    ("movement speed", "Speed"),
    ("total elemental resistance", "Res"),
    ("total resistance", "All"),
    ("all elemental resistances", "Elem."),
    ("fire resistance", "Fire"),
    ("cold resistance", "Cold"),
    ("lightning resistance", "Light."),
    ("chaos resistance", "Chaos"),
    ("maximum life", "Life"),
    ("maximum mana", "Mana"),
    ("to maximum energy shield", "+ES"),
    ("energy shield", "%ES"),
    ("to armour", "+AR"),
    ("increased armour", "%AR"),
    ("to evasion rating", "+EV"),
    ("increased evasion", "%EV"),
    ("rarity of items", "Rarity"),
    ("total to attributes", "Attr."),
    ("to strength", "Str"),
    ("to dexterity", "Dex"),
    ("to intelligence", "Int"),
    ("critical hit chance", "Crit"),
    ("critical damage", "Crit d."),
    ("attack speed", "Attack"),
    ("cast speed", "Cast"),
    ("leech", "Leech"),
    ("physical damage", "Phys"),
    ("to level of all", "Level"),
    ("accuracy rating", "Acc."),
    ("to spirit", "Spirit"),
    ("spell damage", "Spell"),
    // The resistances have the whole words.
    ("fire damage", "Fire d."),
    ("cold damage", "Cold d."),
    ("lightning damage", "Ltng d."),
    ("chaos damage", "Ch. d."),
    ("elemental damage", "El. d."),
    ("life regeneration", "Regen"),
    ("block chance", "Block"),
    ("stun threshold", "Stun"),
    ("grants skill", "Skill"),
];

/// A few letters for the head of a column.
pub fn code(measure: Measure) -> String {
    let Some(known) = measure.of_gear() else { return measure.code().into() };
    let short = match known.ids[0].as_str() {
        _ if known.source != Source::Property => None,
        "total_augment_sockets" => Some("Sock."),
        "reload_time" => Some("Reload"),
        "quality" => Some("Qual."),
        "ilvl" => Some("iLvl"),
        "block" => Some("Block"),
        "spirit" => Some("Spirit"),
        "ward" => Some("Ward"),
        "crit" => Some("Crit"),
        // DPS, AR, EV, ES
        id => return id.to_uppercase(),
    };
    let text = known.text.to_lowercase();
    let usual = CODES.iter().find(|(part, _)| text.contains(part)).map(|(_, code)| *code);
    // The first letters of the words that say something.
    let initials = || known.text.split(|c: char| !c.is_alphabetic()).filter(|word| word.len() > 3).filter_map(|word| word.chars().next());
    short.or(usual).map_or_else(|| initials().take(4).collect::<String>().to_uppercase(), String::from)
}

/// Large values are shown in Divine Orbs once their rate is known.
pub fn value(ex: f64, rates: Option<&Rates>) -> String {
    match rates.and_then(|r| r.get("divine")) {
        Some(div) if ex >= div => format!("{} div", number(ex / div)),
        _ if ex >= 10.0 => format!("{ex:.0} ex"),
        _ => format!("{} ex", number(ex)),
    }
}

/// A number that is not rounded away: `120`, `27.3`, `0.05`.
pub fn exact(value: f64) -> String {
    match value {
        10.0.. => number(value),
        0.1.. => format!("{value:.2}").trim_end_matches('0').trim_end_matches('.').into(),
        0.0001.. => format!("{value:.4}").trim_end_matches('0').into(),
        _ => "<0.0001".into(),
    }
}

/// What one thing of a stack is worth: that may be much less than an Exalted Orb.
pub fn each(ex: f64, rates: Option<&Rates>) -> String {
    if ex < 10.0 {
        format!("{} ex", exact(ex))
    } else {
        value(ex, rates)
    }
}

/// What the price of so many things is in another currency: Divine Orbs in Exalted Orbs and the other way round. Of
/// those that are worth very little it tells how many are needed for an Exalted Orb.
pub fn same(price: &Price, count: u32, rates: &Rates) -> Option<String> {
    if count == 1 && price.ex > 0.0 && price.ex < 0.7 {
        return Some(format!("{:.0} for 1 ex", 1.0 / price.ex));
    }
    price.other(rates).map(|other| format!("{} {}", other.text(), currency_names(&other.currency).0))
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

/// What the listings behind this price ask, in the same currency, so that both can be compared at a glance.
pub fn range_of(price: &Price, rates: Option<&Rates>) -> String {
    let Some(rate) = rates.and_then(|rates| rates.get(&price.currency)) else { return range(price.low, price.high, rates) };
    let [low, high] = [price.low, price.high].map(|ex| match ex / rate {
        units @ 10.0.. => format!("{units:.0}"),
        units @ 1.0.. => number(units),
        units => exact(units),
    });
    let unit = currency_names(&price.currency).0;
    if low == high {
        format!("{low} {unit}")
    } else {
        format!("{low} – {high} {unit}")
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

/// The beginning of a sentence. Some reasons are also written in the middle of one.
pub fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// A word for the class of a rare item, short enough for the place of its picture.
pub fn short_class(category: &str) -> &str {
    match category {
        "accessory.amulet" => "Amulet",
        "accessory.belt" => "Belt",
        "accessory.ring" => "Ring",
        "armour.chest" => "Body",
        "armour.boots" => "Boots",
        "armour.buckler" => "Buckler",
        "armour.crestshield" | "armour.towershield" => "Shield",
        "armour.targe" => "Targe",
        "armour.focus" => "Focus",
        "armour.gloves" => "Gloves",
        "armour.helmet" => "Helmet",
        "armour.quiver" => "Quiver",
        "flask.charm" => "Charm",
        "flask.life" | "flask.mana" => "Flask",
        "jewel" => "Jewel",
        "sanctum.relic" => "Relic",
        "weapon.bow" => "Bow",
        "weapon.claw" => "Claw",
        "weapon.crossbow" => "X-bow",
        "weapon.dagger" => "Dagger",
        "weapon.flail" => "Flail",
        "weapon.oneaxe" => "Axe",
        "weapon.onemace" => "Mace",
        "weapon.onesword" => "Sword",
        "weapon.rod" => "Rod",
        "weapon.sceptre" => "Sceptre",
        "weapon.spear" => "Spear",
        "weapon.staff" => "Staff",
        "weapon.talisman" => "Talism.",
        "weapon.trap" => "Trap",
        "weapon.wand" => "Wand",
        "weapon.warstaff" => "Q-staff",
        "weapon.twoaxe" => "2H Axe",
        "weapon.twomace" => "2H Mace",
        "weapon.twosword" => "2H Swd",
        _ => "Item",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_naturally() {
        let rates = Rates::fixed(&[("divine", 300.0)]);
        let price = |ex, currency: &str| Price { amount: 1, exact: None, currency: currency.into(), ex, low: ex, high: ex };
        let same = |ex, currency| same(&price(ex, currency), 1, &rates);
        assert_eq!((same(600.0, "divine").unwrap(), same(120.0, "exalted").unwrap()), ("600 ex".into(), "0.4 div".into()));
        assert_eq!((same(600.0, "chaos").unwrap(), same(1.0, "exalted")), ("600 ex".into(), None));
        assert_eq!(same(0.05, "exalted").unwrap(), "20 for 1 ex");
        assert_eq!(super::same(&price(0.05, "exalted"), 5, &rates), None, "this is the price of all of them");
        assert_eq!(
            (value(3.0, Some(&rates)), value(450.0, Some(&rates)), value(450.0, None)),
            ("3 ex".into(), "1.5 div".into(), "450 ex".into())
        );
        assert_eq!([0.05, 0.8, 1.0, 27.34, 0.00333].map(exact), ["0.05", "0.8", "1", "27.3", "0.0033"]);
        assert_eq!((each(0.05, None), each(600.0, Some(&rates))), ("0.05 ex".into(), "2 div".into()));
        assert_eq!(range(3.0, 3.0, None), "3 ex");
        assert_eq!(range(3.0, 12.4, None), "3 – 12 ex");
        assert_eq!(range(290.0, 600.0, Some(&rates)), "290 ex – 2 div");
        let asked = |low, high, currency: &str, rates| range_of(&Price { low, high, ..price(100.0, currency) }, rates);
        let known = Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]);
        assert_eq!(asked(320.0, 400.0, "chaos", Some(&known)), "32 – 40 chaos");
        assert_eq!(asked(230.0, 300.0, "exalted", Some(&known)), "230 – 300 ex");
        assert_eq!(asked(6.0, 375.0, "divine", Some(&known)), "0.02 – 1.2 div");
        assert_eq!(asked(300.0, 300.0, "divine", Some(&known)), "1 div");
        assert_eq!(asked(320.0, 400.0, "chaos", None), "320 – 400 ex", "nobody knows what it is in chaos");
        assert_eq!((ago(-5), ago(300), ago(7200)), ("just now".into(), "5 min ago".into(), "2 h ago".into()));
        assert_eq!((ago(200_000), countdown(154), countdown(5)), ("2 d ago".into(), "2:34".into(), "0:05".into()));
        assert_eq!((period(10), period(300), period(21600)), ("10 s".into(), "5 min".into(), "6 h".into()));
    }
}
