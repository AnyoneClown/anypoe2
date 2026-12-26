//! The cards beside the cursor: what a stack of currency is worth, and what the whole inventory is.
//!
//! All sizes are those for a game that is 1440 pixels high, and grow with it.

use crate::stamps::{named, scaled, write, Picture, Weight};
use crate::Theme;
use epaint::Color32;
use marks::{Card, Chart, Course, Detail, Headline, Note, Sum, Tone, Total, Worth};
use settings::ThemeName;
use trade::currency_names;

const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 190.0;
pub(crate) const TOTAL_HEIGHT: f32 = 162.0;
const ROUND: f32 = 8.0;
/// How far the shadow reaches.
const SHADOW: f32 = 16.0;
/// The part above the chart, with the price.
const PRICED: f32 = 93.0;
/// How wide the chart is, and between which heights below its words the line runs.
const CHART: f32 = 288.0;
const LINE: [f32; 2] = [6.0, 35.0];
/// The last line, with how sure the price is.
const STRIP: f32 = 28.0;
const TILE: f32 = 64.0;
pub(crate) const SIDE: f32 = 12.0;
/// In a small window the letters would be too small to read, so there the card does not shrink any more.
const SMALLEST: f32 = 0.9;

pub(crate) fn size_of(game_height: i32) -> f32 {
    (game_height as f32 / 1440.0).max(SMALLEST)
}

/// How far a point is outside a rectangle with round corners, or inside it when it is less than zero.
fn distance([left, top, right, bottom]: [f32; 4], round: f32, x: f32, y: f32) -> f32 {
    let from = |value: f32, low: f32, high: f32| (low + round - value).max(value - high + round);
    let (dx, dy) = (from(x, left, right), from(y, top, bottom));
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round
}

/// Fills a rectangle with round corners, but only the part of it below this line.
pub(crate) fn rounded(picture: &mut Picture, rect: [f32; 4], round: f32, below: f32, color: Color32) {
    for y in below.max(rect[1]).floor() as i32..rect[3].ceil() as i32 {
        for x in rect[0].floor() as i32..rect[2].ceil() as i32 {
            let far = distance(rect, round, x as f32 + 0.5, y as f32 + 0.5);
            picture.blend(x, y, color, (0.5 - far).clamp(0.0, 1.0));
        }
    }
}

/// A dark plate with a thin quiet edge and a soft shadow, which sets it off from whatever the game shows there.
/// The picture is larger than the plate by its margin on every side.
pub(crate) fn plate(width: i32, height: i32, s: f32, t: &Theme) -> (Picture, [f32; 4]) {
    let margin = (SHADOW * s).round() as i32;
    let mut picture = Picture::with_margin(width, height, margin);
    let near = margin as f32;
    let whole = [near, near, near + width as f32, near + height as f32];
    let drop = 4.0 * s;
    let shade = [whole[0], whole[1] + drop, whole[2], whole[3] + drop];
    for y in 0..picture.height {
        for x in 0..picture.width {
            let far = distance(shade, ROUND * s, x as f32 + 0.5, y as f32 + 0.5);
            let near = (1.0 - far.max(0.0) / (near - drop)).max(0.0);
            picture.blend(x, y, Color32::BLACK, 0.5 * near * near);
        }
    }
    let edge = s.round().max(1.0);
    let inside = [whole[0] + edge, whole[1] + edge, whole[2] - edge, whole[3] - edge];
    rounded(&mut picture, whole, ROUND * s, 0.0, t.line);
    rounded(&mut picture, inside, ROUND * s - edge, 0.0, t.background);
    (picture, inside)
}

/// Writes in the middle of this height and returns where the text ends.
pub(crate) fn line(picture: &mut Picture, weight: Weight, size: f32, (x, middle): (f32, f32), text: &str, ink: Color32) -> f32 {
    write(picture, weight, text, size, (x, (middle + size * 0.355).round()), ink)
}

fn width(weight: Weight, size: f32, text: &str) -> f32 {
    crate::stamps::width(weight, text, size)
}

/// As much of the text as there is room for.
fn elided(weight: Weight, size: f32, text: &str, room: f32) -> String {
    if width(weight, size, text) <= room {
        return text.into();
    }
    let mut kept = text.to_string();
    while kept.pop().is_some() {
        let short = format!("{}…", kept.trim_end());
        if width(weight, size, &short) <= room {
            return short;
        }
    }
    kept
}

/// The same height, but the text ends here.
pub(crate) fn line_to(picture: &mut Picture, size: f32, (end, middle): (f32, f32), text: &str, ink: Color32) {
    line(picture, Weight::Regular, size, (end - width(Weight::Regular, size, text), middle), text, ink);
}

fn unit(currency: &str) -> &str {
    currency_names(currency).0
}

/// An empty card of this height, the space inside its edge, and where its last line begins.
pub(crate) fn blank(height: f32, s: f32, t: &Theme) -> (Picture, [f32; 4], f32) {
    let (mut picture, inside) = plate((WIDTH * s).round() as i32, (height * s).round() as i32, s, t);
    let strip = (inside[3] - (STRIP - 1.0) * s).round();
    rounded(&mut picture, inside, ROUND * s - 1.0, strip, t.chrome);
    rule(&mut picture, inside, strip, s, t);
    (picture, inside, strip)
}

/// A quiet line from edge to edge, just above this height.
fn rule(picture: &mut Picture, [left, _, right, _]: [f32; 4], y: f32, s: f32, t: &Theme) {
    let border = s.round().max(1.0) as i32;
    picture.fill([left as i32, y as i32 - border, right as i32, y as i32], t.line.gamma_multiply(0.7));
}

/// The card for a game that is this high.
pub fn draw_card(card: &Card, game_height: i32, theme: ThemeName) -> Picture {
    let (t, s) = (named(theme), size_of(game_height));
    let (mut picture, [left, top, right, bottom], strip) = blank(HEIGHT, s, t);

    // The picture of the item, in the middle of the part above the chart.
    let below = (top + (PRICED - 1.0) * s).round();
    let middle = (top + below) / 2.0;
    let tile = [left + SIDE * s, middle - TILE * s / 2.0, left + (SIDE + TILE) * s, middle + TILE * s / 2.0].map(f32::round);
    rounded(&mut picture, tile, 6.0 * s, 0.0, t.inset);
    if let Some(image) = pictures::picture(card.trade) {
        let side = (54.0 * s).round();
        let at = |low: f32, high: f32| ((low + high - side) / 2.0).round() as i32;
        picture.put(&scaled(&image, side as i32), at(tile[0], tile[2]), at(tile[1], tile[3]));
    } else {
        // A faint sign until the picture is loaded, like in the panel.
        let center = ((tile[0] + tile[2]) / 2.0, middle);
        picture.shape(center, 14.0 * s, 1.1, t.line, |x, y| (0.88..1.0).contains(&(x.abs() + y.abs())));
    }

    let x = tile[2] + 14.0 * s;
    let end = right - SIDE * s;
    let name = elided(Weight::Regular, 14.0 * s, card.name, end - x);
    line(&mut picture, Weight::Regular, 14.0 * s, (x, middle - 26.0 * s), &name, t.dim);
    headline(&mut picture, &card.headline, (x, middle), s, t);
    let detail = match &card.detail {
        Detail::Each(count, Worth { amount, currency }) => format!("{count} × {amount} {}", unit(currency)),
        Detail::Same(Worth { amount, currency }) => format!("≈ {amount} {}", unit(currency)),
        Detail::ForOne(count) => format!("{count} for 1 ex"),
        Detail::Count(count) => format!("{count} in the stack"),
    };
    line(&mut picture, Weight::Regular, 14.0 * s, (x, middle + 26.0 * s), &detail, t.dim);

    rule(&mut picture, [left, top, right, bottom], below + s.round().max(1.0), s, t);
    match &card.chart {
        Chart::Nothing => {}
        Chart::Words(words) => {
            let x = (left + right - width(Weight::Regular, 13.0 * s, words)) / 2.0;
            line(&mut picture, Weight::Regular, 13.0 * s, (x, (below + strip) / 2.0), words, t.faint);
        }
        Chart::Course(course) => {
            let middle = below + 15.5 * s;
            let after = line(&mut picture, Weight::Regular, 13.0 * s, (tile[0], middle), &course.days, t.faint);
            line(&mut picture, Weight::Semibold, 13.0 * s, (after + 7.0 * s, middle), &course.change, t.text);
            let Worth { amount, currency } = &course.range;
            line_to(&mut picture, 13.0 * s, (end, middle), &format!("{amount} {}", unit(currency)), t.faint);
            draw_course(&mut picture, course, (tile[0], below + 25.0 * s, strip), s, t);
        }
    }

    state(&mut picture, card, (tile[0], end, (strip + bottom) / 2.0), s, t);
    picture
}

/// The line of the price with a faint area below it, from this corner down to the last line of the card. Where nothing is
/// known there is a gap, and a point that stands alone is a dot.
fn draw_course(picture: &mut Picture, course: &Course, (left, top, bottom): (f32, f32, f32), s: f32, t: &Theme) {
    let step = CHART / (course.heights.len().max(2) - 1) as f32;
    let place = |(i, height): (usize, &Option<u16>)| {
        let y = LINE[1] - (LINE[1] - LINE[0]) * (*height)? as f32 / 1000.0;
        Some((left + (1.0 + i as f32 * step) * s, top + y * s))
    };
    let points: Vec<Option<(f32, f32)>> = course.heights.iter().enumerate().map(place).collect();
    let border = s.round().max(1.0) as i32;
    let pairs = points.windows(2).filter_map(|pair| Some((pair[0]?, pair[1]?)));
    let pairs: Vec<_> = pairs.collect();
    for x in (left - s) as i32..(left + (CHART + 4.0) * s) as i32 {
        let at = x as f32 + 0.5;
        // How far a pixel is from the nearest part of the line decides, so the joints are not drawn twice.
        let near: Vec<_> = pairs.iter().filter(|(a, b)| a.0 - 2.0 * s <= at && at <= b.0 + 2.0 * s).collect();
        let edge = pairs.iter().find(|(a, b)| a.0 <= at && at < b.0).map(|(a, b)| a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0));
        for y in top as i32..bottom as i32 - border {
            let middle = y as f32 + 0.5;
            if let Some(edge) = edge {
                picture.blend(x, y, t.accent, 0.1 * (middle - edge + 0.5).clamp(0.0, 1.0));
            }
            let far = near.iter().map(|((ax, ay), (bx, by))| {
                let (dx, dy) = (bx - ax, by - ay);
                let part = (((at - ax) * dx + (middle - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (at - ax - part * dx).hypot(middle - ay - part * dy)
            });
            let far = far.fold(f32::MAX, f32::min);
            picture.blend(x, y, t.accent, (s + 0.5 - far).clamp(0.0, 1.0));
        }
    }
    let is_known = |i: Option<usize>| i.and_then(|i| *points.get(i)?).is_some();
    let (last, before) = points.split_last().map_or((None, &[][..]), |(last, before)| (*last, before));
    for (i, point) in before.iter().enumerate() {
        if let Some(point) = point.filter(|_| !is_known(i.checked_sub(1)) && !is_known(Some(i + 1))) {
            dot(picture, point, 2.5 * s, t.accent);
        }
    }
    if let Some(now) = last {
        dot(picture, now, 5.0 * s, t.background);
        dot(picture, now, 3.0 * s, t.accent);
    }
}

fn dot(picture: &mut Picture, (x, y): (f32, f32), r: f32, color: Color32) {
    rounded(picture, [x - r, y - r, x + r, y + r], r, 0.0, color);
}

/// The card with the sum of the inventory, for a game that is this high.
pub fn draw_total(total: &Total, game_height: i32, theme: ThemeName) -> Picture {
    let (t, s) = (named(theme), size_of(game_height));
    let (mut picture, inside, strip) = blank(TOTAL_HEIGHT, s, t);
    let [left, top, right, bottom] = inside;
    let (from, to) = (left + (SIDE + 2.0) * s, right - (SIDE + 2.0) * s);

    line(&mut picture, Weight::Regular, 14.0 * s, (from, top + 19.0 * s), "Your inventory", t.dim);
    headline(&mut picture, &total.headline, (from, top + 47.0 * s), s, t);
    if let Some(Worth { amount, currency }) = &total.same {
        line_to(&mut picture, 14.0 * s, (to, top + 47.0 * s), &format!("≈ {amount} {}", unit(currency)), t.dim);
    }
    rule(&mut picture, inside, (top + 74.0 * s).round(), s, t);
    for (Sum { what, worth }, middle) in [(&total.waystones, 91.0), (&total.tablets, 115.0)] {
        let (text, ink) = match worth {
            Headline::Worth(Worth { amount, currency }) => (format!("{amount} {}", unit(currency)), t.text),
            Headline::Waiting => ("…".into(), t.dim),
            Headline::Words(words) => (words.to_string(), t.warn),
        };
        let middle = top + middle * s;
        line(&mut picture, Weight::Regular, 14.0 * s, (from, middle), what, t.dim);
        line_to(&mut picture, 14.0 * s, (to, middle), &text, ink);
    }

    let ink = match total.tone {
        Tone::Sure => t.good,
        Tone::Unsure => t.warn,
        Tone::Waiting | Tone::Unknown => t.dim,
    };
    let middle = (strip + bottom) / 2.0;
    line(&mut picture, Weight::Regular, 13.0 * s, (from, middle), &total.state, ink);
    line_to(&mut picture, 13.0 * s, (to, middle), &total.note, t.faint);
    picture
}

fn headline(picture: &mut Picture, headline: &Headline, (x, middle): (f32, f32), s: f32, t: &Theme) {
    let Worth { amount, currency } = match headline {
        Headline::Worth(worth) => worth,
        Headline::Waiting => {
            line(picture, Weight::Semibold, 26.0 * s, (x, middle), "…", t.dim);
            return;
        }
        Headline::Words(words) => {
            line(picture, Weight::Semibold, 18.0 * s, (x, middle), words, t.text);
            return;
        }
    };
    // Mixing the two up would be expensive, so Divine Orbs stand out.
    let ink = if currency == "divine" { t.accent } else { t.text };
    let after = line(picture, Weight::Semibold, 28.0 * s, (x, middle), amount, ink);
    // It stands on the same line as the number.
    let baseline = (middle + 28.0 * s * 0.355).round();
    let after = write(picture, Weight::Regular, unit(currency), 18.0 * s, (after + 6.0 * s, baseline), ink);
    if let Some(orb) = pictures::picture(currency) {
        let side = (32.0 * s).round();
        picture.put(&scaled(&orb, side as i32), (after + 6.0 * s).round() as i32, (middle - side / 2.0).round() as i32);
    }
}

/// How sure the price is, and what else is worth knowing.
fn state(picture: &mut Picture, card: &Card, (left, right, middle): (f32, f32, f32), s: f32, t: &Theme) {
    let size = 13.0 * s;
    let ink = match card.bars {
        3 => t.good,
        2 => t.warn,
        1 => t.bad,
        _ if card.is_failed => t.bad,
        _ => t.dim,
    };
    let mut x = left;
    if card.bars > 0 {
        // Three bars like a signal meter: the state is visible even without telling the colours apart.
        let bottom = (middle + 5.0 * s).round();
        for i in 0..3u8 {
            let (from, high) = ((x + i as f32 * 4.5 * s).round(), 10.0 * s * [0.45, 0.72, 1.0][i as usize]);
            let bar = [from, (bottom - high).round(), from + (3.0 * s).round(), bottom];
            rounded(picture, bar, s, 0.0, if i < card.bars { ink } else { t.line });
        }
        x += 20.0 * s;
    }
    line(picture, Weight::Regular, size, (x, middle), &card.state, ink);
    let (note, ink) = match &card.note {
        Note::Nothing => return,
        Note::Best(currency) => (format!("Best for {}", unit(currency)), t.good),
        Note::Few(words) => (words.clone(), t.faint),
    };
    line_to(picture, size, (right, middle), &note, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(headline: Headline, detail: Detail, bars: u8, state: &str, note: Note) -> Card {
        let name = "Omen of Sinistral Annulment";
        Card { name, trade: "unknown", headline, detail, chart: Chart::Nothing, bars, state: state.into(), is_failed: false, note }
    }

    fn course(heights: Vec<Option<u16>>) -> Chart {
        let range = worth("10000 – 99999", "greater-chaos-orb");
        Chart::Course(Course { days: "7 days".into(), change: "+99999%".into(), range, heights })
    }

    fn worth(amount: &str, currency: &str) -> Worth {
        Worth { amount: amount.into(), currency: currency.into() }
    }

    #[test]
    fn a_card_is_as_large_in_every_state() {
        let few = Note::Few("4 traded in 12 hours".into());
        let long = Headline::Worth(worth("~99999", "greater-chaos-orb"));
        let cards = [
            card(Headline::Waiting, Detail::Count(4), 0, "Looking at the exchange", Note::Nothing),
            card(Headline::Worth(worth("2", "divine")), Detail::Each(5, worth("120", "exalted")), 3, "Reliable", Note::Best("divine")),
            card(long, Detail::Each(5000, worth("9999", "greater-chaos-orb")), 1, "Rough guess", few),
            card(Headline::Words("Could not be priced"), Detail::Count(40), 0, "The exchange did not answer", Note::Nothing),
        ];
        let gaps = |i: u16| (i < 9 || i.is_multiple_of(5)).then_some(i * 24);
        let charts = [
            Chart::Words("The history is on its way"),
            course((0..43).map(gaps).collect()),
            course(vec![Some(1000); 43]),
            course(vec![Some(500), None]),
        ];
        let cards: Vec<Card> = cards.into_iter().zip(charts).flat_map(|(card, chart)| [Card { chart, ..card.clone() }, card]).collect();
        for (height, wide, high) in [(1440, 320, 190), (2160, 480, 285), (1080, 288, 171), (600, 288, 171)] {
            for card in &cards {
                let picture = draw_card(card, height, ThemeName::Ember);
                let edge = picture.margin;
                assert_eq!((picture.width - 2 * edge, picture.height - 2 * edge), (wide, high), "{:?} at {height}", card.headline);
                // Windows adds the colours to the background, so none may be larger than the alpha.
                assert!(picture.pixels.iter().all(|p| (0..3).all(|i| (p >> (i * 8)) & 0xff <= p >> 24)));
                // The shadow ends before the picture does, and nothing is written up to the right edge.
                let at = |x: i32, y: i32| picture.pixels[(y * picture.width + x) as usize];
                assert!((0..picture.height).all(|y| at(0, y) >> 24 < 8 && at(picture.width - 1, y) >> 24 < 8));
                let right = edge + wide - 6;
                for part in [12..high * 9 / 20, high * 11 / 20..high * 4 / 5] {
                    assert!(part.into_iter().all(|y| at(right, edge + y) == at(right, edge + 12)), "{:?} at {height}", card.headline);
                }
            }
        }
    }

    #[test]
    fn a_line_ends_at_the_price_now_and_has_gaps() {
        let empty = card(Headline::Waiting, Detail::Count(4), 0, "", Note::Nothing);
        let heights = [Some(0), Some(0), None, None, None, None, Some(1000), None, None, Some(500)].to_vec();
        let picture = draw_card(&Card { chart: course(heights), ..empty }, 1440, ThemeName::Ember);
        let plain = named(ThemeName::Ember).accent;
        let is_drawn = |x: f32, y: f32| {
            let at = (picture.margin as f32 + y) as i32 * picture.width + (picture.margin as f32 + x) as i32;
            let [r, g, b] = [16, 8, 0].map(|shift| (picture.pixels[at as usize] >> shift & 0xff) as i32);
            (r - plain.r() as i32).abs() + (g - plain.g() as i32).abs() + (b - plain.b() as i32).abs() < 40
        };
        // The chart begins 14 to the right, and its points are 32 apart.
        let row = |x: f32| (118..158).filter(|y| is_drawn(x, *y as f32)).collect::<Vec<_>>();
        assert_eq!(row(14.0 + 16.0), [152, 153], "the lowest price");
        assert!(row(14.0 + 100.0).is_empty(), "a gap");
        assert_eq!(row(14.0 + 192.0).first(), Some(&122), "a point alone, and the highest one");
        assert!(row(14.0 + 230.0).is_empty());
        assert!(row(14.0 + 288.0).contains(&138), "the price now");
    }

    #[test]
    fn the_card_of_the_inventory_is_as_large_in_every_state() {
        let sum = |what: &str, worth| Sum { what: what.into(), worth };
        let total = |headline, same, waystones, tablets, note: &str| Total {
            headline,
            same,
            waystones,
            tablets,
            waiting: 0,
            state: "60 without a price".into(),
            tone: Tone::Unsure,
            note: note.into(),
        };
        let much = || Headline::Worth(worth("99999", "greater-chaos-orb"));
        let totals = [
            total(Headline::Waiting, None, sum("1 waystone", Headline::Waiting), sum("No tablets", Headline::Words("")), ""),
            total(much(), Some(worth("9999999", "exalted")), sum("60 waystones", much()), sum("60 tablets", much()), "60 are guesses"),
        ];
        for (height, wide, high) in [(1440, 320, 162), (2160, 480, 243), (1080, 288, 146), (600, 288, 146)] {
            for total in &totals {
                let picture = draw_total(total, height, ThemeName::Ember);
                let edge = picture.margin;
                assert_eq!((picture.width - 2 * edge, picture.height - 2 * edge), (wide, high), "{:?} at {height}", total.headline);
                assert!(picture.pixels.iter().all(|p| (0..3).all(|i| (p >> (i * 8)) & 0xff <= p >> 24)));
            }
        }
    }

    #[test]
    fn a_long_name_ends_with_dots() {
        let short = |room: f32| elided(Weight::Regular, 14.0, "Uncut Skill Gem (Level 20)", room);
        assert_eq!(short(400.0), "Uncut Skill Gem (Level 20)");
        let cut = short(100.0);
        assert!(cut.ends_with('…') && cut.starts_with("Uncut") && width(Weight::Regular, 14.0, &cut) <= 100.0, "{cut}");
    }
}
