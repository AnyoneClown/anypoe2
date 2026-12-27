//! What is drawn without egui and without a window: the prices over the cells of the game, and the answers beside the
//! cursor.

use super::save;
use app::State;
use eframe::egui::ColorImage;
use marks::{
    Area, Card, Chart, Container, Course, Detail, Headline, Hint, Item, Known, Label, Layout, Marks, Note, Stamp, Sum, Tab, Tabs, Tip,
    Tone, Total, Worth,
};
use paint::{draw_card, draw_loose, draw_stamps, draw_tip, draw_total, Picture};
use settings::{StashTab, ThemeName};
use std::time::Instant;

/// The prices over an inventory or a tab of the stash. The one in the game belongs to Grinding Gear Games, so this one is
/// only a plain grid. The items have their real pictures when the folder of `orbs` has them, and `Waystone.png` for the
/// waystones; otherwise there are plain stones.
pub(super) fn cells(output: &str, height: i32, kind: StashTab) {
    let layout = Layout::of(Area { left: 0, top: 0, width: height * 16 / 9, height }, Tab::new(kind, false));
    let container = if kind == StashTab::Off { Container::Inventory } else { Container::Stash };
    let grid = layout.grid(container).unwrap();
    let whole = grid.whole();
    let price = |amount: &str, currency: &str, tone| {
        // Some of the waystones have a modifier the player has marked.
        let danger = matches!(amount, "85" | "2" | "…" | "18");
        (Label { amount: amount.into(), currency: currency.into(), tone, danger }, false)
    };
    let waystone = "Waystone";
    let stones = [
        ((0, 0), waystone, (price("3", "divine", Tone::Sure).0, true)),
        ((1, 0), waystone, price("85", "exalted", Tone::Sure)),
        ((2, 0), waystone, price("120", "exalted", Tone::Sure)),
        ((0, 1), "Breach Tablet", price("35", "chaos", Tone::Sure)),
        ((1, 1), "Overseer Tablet", price("~12", "exalted", Tone::Unsure)),
        ((2, 1), "Visions of Paradise", price("1", "divine", Tone::Sure)),
        ((0, 2), waystone, price("…", "", Tone::Waiting)),
        ((1, 2), "Temple Tablet", price("?", "", Tone::Unknown)),
        ((2, 2), "Abyss Tablet", price("~150", "chaos", Tone::Unsure)),
        ((3, 0), waystone, price("6", "exalted", Tone::Sure)),
        ((4, 0), waystone, price("2", "divine", Tone::Sure)),
        ((5, 0), waystone, price("48", "exalted", Tone::Sure)),
        ((3, 1), waystone, price("18", "chaos", Tone::Sure)),
        ((4, 1), "Ritual Tablet", price("90", "exalted", Tone::Sure)),
        ((5, 1), waystone, price("…", "", Tone::Waiting)),
    ];
    let mut colors = vec![[0x12u8, 0x10, 0x0f]; (whole.width * whole.height) as usize];
    let (columns, rows) = grid.size();
    for cell in (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row))) {
        let a = grid.place(cell);
        let item = stones.iter().find(|(c, ..)| *c == cell).map(|(_, name, _)| *name);
        let image = item.and_then(pictures::picture).map(|image| resized(&image, a.width, a.height));
        for (x, y) in (1..a.height).flat_map(|y| (1..a.width).map(move |x| (x, y))) {
            // A leaning oval with the light from above.
            let (u, v) = (x as f32 / a.width as f32 * 2.0 - 1.0, y as f32 / a.height as f32 * 2.0 - 1.0);
            let far = ((u * 1.45 + v * 0.3).powi(2) + (v * 1.15).powi(2)).sqrt();
            let light = (1.25 - v * 0.6 - u * 0.4 - far * 0.5).clamp(0.3, 1.6);
            let empty = [0x1c, 0x19, 0x17];
            let color = match &image {
                Some(image) => over(&empty, image[(y * a.width + x) as usize]),
                None if item.is_some() && far < 0.92 => [96.0, 84.0, 74.0].map(|c| (c * light) as u8),
                None => empty,
            };
            colors[((a.top + y) * whole.width + a.left + x) as usize] = color;
        }
    }
    let stamps: Vec<Stamp> = stones.into_iter().map(|(cell, _, (label, taken))| Stamp { area: grid.place(cell), label, taken }).collect();
    let picture = draw_stamps(whole.width, whole.height, &stamps, ThemeName::Ember);
    let shown = |(below, pixel): (&[u8; 3], &u32)| {
        let [r, g, b] = over(below, *pixel);
        [r, g, b, 255]
    };
    let bytes: Vec<u8> = colors.iter().zip(&picture.pixels).flat_map(shown).collect();
    save(output, whole.width as u32, whole.height as u32, &bytes);
}

/// What is seen when a pixel is drawn over this colour.
fn over(below: &[u8; 3], pixel: u32) -> [u8; 3] {
    let left = 255 - (pixel >> 24);
    std::array::from_fn(|c| (below[c] as u32 * left / 255 + (pixel >> (16 - 8 * c) & 0xff)).min(255) as u8)
}

/// A picture of an item in the size of its cell.
fn resized(image: &ColorImage, width: i32, height: i32) -> Vec<u32> {
    let [wide, high] = image.resolution();
    let pixel = |i: i32| {
        // The average of four points is good enough here.
        let parts = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].map(|(dx, dy)| {
            let part = |at: i32, d: f32, side: i32, size: usize| ((at as f32 + d) / side as f32 * size as f32) as usize;
            image.pixels()[part(i / width, dy, height, high) * wide + part(i % width, dx, width, wide)].to_array()
        });
        let [r, g, b, a] = std::array::from_fn(|c| parts.iter().map(|part| part[c] as u32).sum::<u32>() / 4);
        a << 24 | r << 16 | g << 8 | b
    };
    (0..width * height).map(pixel).collect()
}

/// The sum of the inventory while its prices come, when some are missing, and when all of them are there.
fn totals() -> [Total; 4] {
    let worth = |amount: &str, currency: &str| Worth { amount: amount.into(), currency: currency.into() };
    let priced = |amount, currency| Headline::Worth(worth(amount, currency));
    let sum = |what: &str, worth| Sum { what: what.into(), worth };
    let total = |headline, same, waystones, tablets, tone, state: &str, note: &str| Total {
        headline,
        same,
        waystones,
        tablets,
        waiting: 0,
        state: state.into(),
        tone,
        note: note.into(),
    };
    let (stones, tablets) = (sum("12 waystones", priced("1.93", "divine")), sum("5 tablets", priced("270", "exalted")));
    let without = "2 without a price";
    [
        total(
            Headline::Waiting,
            None,
            sum("3 waystones", Headline::Waiting),
            sum("No tablets", Headline::Words("")),
            Tone::Waiting,
            "3 still to come",
            "",
        ),
        total(
            priced("240", "exalted"),
            Some(worth("0.82", "divine")),
            sum("12 waystones", priced("240", "exalted")),
            sum("2 tablets", Headline::Words("?")),
            Tone::Waiting,
            "4 still to come",
            without,
        ),
        total(
            priced("2.85", "divine"),
            Some(worth("838", "exalted")),
            stones.clone(),
            tablets.clone(),
            Tone::Unsure,
            without,
            "3 are guesses",
        ),
        total(priced("2.85", "divine"), Some(worth("838", "exalted")), stones, tablets, Tone::Sure, "All are priced", "1 is a guess"),
    ]
}

/// What one Fracturing Orb and one Expedition Logbook were worth in the days before 25 December 2026.
const RISEN: [f64; 43] = [
    1.76, 1.643, 1.577, 1.63, 1.642, 1.796, 1.742, 1.653, 1.54, 1.612, 1.691, 1.812, 1.821, 1.814, 2.035, 2.208, 2.304, 2.468, 2.6, 2.465,
    2.321, 2.388, 2.461, 2.582, 2.619, 2.492, 2.276, 2.478, 2.612, 2.745, 2.661, 2.638, 2.622, 2.623, 2.643, 2.687, 2.638, 2.547, 2.553,
    2.561, 2.534, 2.584, 2.623,
];
const FALLEN: [f64; 43] = [
    47.3, 47.0, 42.9, 40.3, 42.6, 45.8, 45.8, 46.4, 43.7, 42.4, 38.9, 37.1, 37.7, 34.8, 29.1, 26.9, 28.6, 29.4, 30.1, 30.5, 28.0, 30.0,
    30.1, 31.5, 31.6, 32.5, 30.9, 30.2, 31.7, 32.6, 32.2, 31.0, 25.5, 23.4, 24.4, 23.1, 23.6, 25.1, 21.1, 22.1, 24.7, 24.8, 24.4,
];

/// Of some things only a few are exchanged in a whole week.
fn few() -> Vec<Option<u16>> {
    let mut heights = vec![None; 43];
    for (i, height) in [(7, 0), (8, 180), (9, 420), (16, 300), (42, 1000)] {
        heights[i] = Some(height);
    }
    heights
}

/// What stands beside the cursor: the card of a stack in every state, that of the inventory, and the plate for everything
/// else.
pub(super) fn tips(output: &str, height: i32, theme: ThemeName) {
    let worth = |amount: &str, currency: &str| Worth { amount: amount.into(), currency: currency.into() };
    let card = |name, trade, headline, detail, bars, state: &str, note| Card {
        name,
        trade,
        headline,
        detail,
        chart: Chart::Nothing,
        bars,
        state: state.into(),
        is_failed: false,
        note,
    };
    let priced = |amount, currency| Headline::Worth(worth(amount, currency));
    let (omen, omen_id) = ("Omen of Greater Exaltation", "omen-of-greater-exaltation");
    let cards = [
        card(omen, omen_id, Headline::Waiting, Detail::Count(4), 0, "Looking at the exchange", Note::Nothing),
        card(omen, omen_id, priced("1.64", "divine"), Detail::Each(4, worth("120", "exalted")), 3, "Reliable", Note::Best("divine")),
        card("Chaos Orb", "chaos", priced("44.4", "exalted"), Detail::Each(24, worth("1.85", "exalted")), 3, "Reliable", Note::Nothing),
        card("Divine Orb", "divine", priced("1", "divine"), Detail::Same(worth("294", "exalted")), 2, "Approximate", Note::Best("chaos")),
        card(
            "Omen of Dextral Exaltation",
            "omen-of-dextral-exaltation",
            priced("~3638", "exalted"),
            Detail::Each(3, worth("1190", "exalted")),
            1,
            "Rough guess",
            Note::Few("3 traded in 12 hours".into()),
        ),
        card("Omen of Gambling", "omen-of-gambling", priced("0.05", "exalted"), Detail::ForOne("20".into()), 3, "Reliable", Note::Nothing),
        card(
            "Omen of Resurgence",
            "omen-of-resurgence",
            Headline::Words("Nobody exchanges it"),
            Detail::Count(1),
            0,
            "No trades in 12 hours",
            Note::Nothing,
        ),
        Card {
            is_failed: true,
            ..card(omen, omen_id, Headline::Words("Could not be priced"), Detail::Count(5), 0, "The exchange did not answer", Note::Nothing)
        },
    ];
    let course = |change: &str, range: Worth, prices: &[f64]| {
        let low = prices.iter().copied().fold(f64::MAX, f64::min);
        let high = prices.iter().copied().fold(0.0, f64::max);
        // Less than nothing stands for too few trades.
        let height = |price: &f64| Some(*price).filter(|price| *price >= 0.0).map(|price| ((price - low) / (high - low) * 1000.0) as u16);
        Chart::Course(Course { days: "7 days".into(), change: change.into(), range, heights: prices.iter().map(height).collect() })
    };
    let charts = [
        Chart::Nothing,
        course("+49%", worth("1.54 – 2.75", "divine"), &RISEN),
        course("−48%", worth("21.1 – 47.3", "exalted"), &FALLEN),
        Chart::Words("The history is on its way"),
        Chart::Course(Course {
            days: "6 days".into(),
            change: "few trades".into(),
            range: worth("1062 – 3110", "exalted"),
            heights: few(),
        }),
        course("no change", worth("0.04 – 0.06", "exalted"), &[5.0, 5.0, 4.0, 5.0, 6.0, 5.0, 5.0, 4.0, 4.0, 5.0, 5.0, 6.0, 5.0]),
        Chart::Words("Too few trades for a chart"),
        Chart::Nothing,
    ];
    let cards = cards.into_iter().zip(charts).map(|(card, chart)| Card { chart, ..card }).collect::<Vec<_>>();
    let label = |amount: &str, currency: &str, tone| Label { amount: amount.into(), currency: currency.into(), tone, ..Label::default() };
    let labels = [label("1", "divine", Tone::Sure), label("~12", "exalted", Tone::Unsure), label("Nothing copied", "", Tone::Unsure)];
    let cards = cards.iter().map(|card| draw_card(card, height, theme));
    let totals = totals();
    let cards = cards.chain(totals.iter().map(|total| draw_total(total, height, theme)));
    let mut pictures: Vec<Picture> = cards.chain(labels.iter().map(|label| draw_tip(label, height / 36, theme))).collect();

    let third = pictures.split_off(8);
    let second = pictures.split_off(4);
    columns(output, height, &[pictures, second, third]);
}

/// The pictures in these columns, over something that is neither black nor plain.
pub(super) fn columns(output: &str, height: i32, columns: &[Vec<Picture>]) {
    let gap = height / 90;
    let wide = columns.iter().flatten().map(|p| p.width).max().unwrap() + gap;
    let high = columns.iter().map(|c| c.iter().map(|p| p.height + gap).sum::<i32>()).max().unwrap() + gap;
    let width = columns.len() as i32 * wide + gap;
    let mut bytes: Vec<u8> = (0..width * high)
        .flat_map(|i| {
            let (x, y) = ((i % width) as f32 / 37.0, (i / width) as f32 / 23.0);
            let light = 62.0 + 26.0 * (x.sin() * y.cos());
            [light as u8, (light * 0.86) as u8, (light * 0.72) as u8, 255]
        })
        .collect();
    for (column, pictures) in (0..).zip(columns) {
        let mut top = gap;
        for picture in pictures {
            for (i, pixel) in (0..).zip(&picture.pixels) {
                let at = (((top + i / picture.width) * width + gap + column * wide + i % picture.width) * 4) as usize;
                let left = 255 - (pixel >> 24);
                for c in 0..3 {
                    bytes[at + c] = (bytes[at + c] as u32 * left / 255 + (pixel >> (16 - 8 * c) & 0xff)).min(255) as u8;
                }
            }
            top += picture.height + gap;
        }
    }
    save(output, width as u32, high as u32, &bytes);
}

/// Prices on the stacks in the tab of the currency, and the card of the one under the cursor. The tab in the game belongs
/// to Grinding Gear Games, so this one is plain: only the cells are where they are there.
pub(super) fn goods_tab(output: &str, height: i32, state: &State) {
    let game = Area { left: 0, top: 0, width: height * 16 / 9, height };
    let unit = height as f32 / 1600.0;
    // The left and the upper edge of what is shown.
    let (left, top) = ((10.0 * unit) as i32, (186.7 * unit).round() as i32);
    let (width, shown) = ((960.0 * unit).round() as i32, (930.0 * unit) as i32);
    let table = include_str!("../../crates/marks/src/slots.txt").lines().filter_map(|line| {
        let fields: Vec<&str> = line.strip_prefix("Currency\t")?.split('\t').collect();
        let [x, y, width, ..] = [0, 1, 2].map(|i| fields[i].parse::<f32>().unwrap());
        let at = |from: f32, value: f32| ((from + value) * unit).round() as i32;
        Some((Area { left: at(25.0, x), top: at(186.7, y), width: at(0.0, width), height: at(0.0, width) }, fields[4]))
    });
    let mut places: Vec<(Area, &str)> = table.collect();
    let mut marks = Marks::default();
    let middle = |area: &Area| (area.left + area.width / 2, area.top + area.height / 2);
    let mut priced = Vec::new();
    for entry in &state.entries {
        let Some(trade) = entry.item.good().map(|good| good.what().trade) else { continue };
        // What has no cell of its own in this tab lies in one of those for anything.
        let own = places.iter().position(|(_, what)| *what == trade);
        let Some(place) = own.or_else(|| places.iter().position(|(_, what)| *what == "*")) else { continue };
        places[place].1 = trade;
        marks.answer_at(game, &Tabs::default(), middle(&places[place].0), Item::Known(Known::of(entry)));
        priced.push((middle(&places[place].0), entry.id));
    }

    let mut colors = vec![[0x17u8, 0x13, 0x11]; (width * shown) as usize];
    let mut put = |picture: &Picture, x: i32, y: i32| {
        for (i, pixel) in (0..).zip(&picture.pixels) {
            let (x, y) = (x - left + i % picture.width, y - top + i / picture.width);
            if (0..width).contains(&x) && (0..shown).contains(&y) {
                let below = &mut colors[(y * width + x) as usize];
                *below = over(below, *pixel);
            }
        }
    };
    for (area, what) in &places {
        let inside = |i: i32| (1..area.width - 1).contains(&(i % area.width)) && (1..area.height - 1).contains(&(i / area.width));
        let cell = (0..area.width * area.height).map(|i| if inside(i) { 0xff0c_0a09 } else { 0xff3a_3027 }).collect();
        put(&Picture { width: area.width, height: area.height, margin: 0, pixels: cell }, area.left, area.top);
        if let Some(image) = pictures::picture(what) {
            let pixels = resized(&image, area.width, area.height);
            put(&Picture { width: area.width, height: area.height, margin: 0, pixels }, area.left, area.top);
        }
    }
    let (area, stamps) = marks.stack_stamps(state);
    put(&draw_stamps(area.width, area.height, &stamps, state.settings.theme), area.left, area.top);
    let (area, stamps) = marks.loose_stamps(state, game);
    let mut hanging = Picture { width: area.width, height: area.height, margin: 0, pixels: vec![0; (area.width * area.height) as usize] };
    draw_loose(&mut hanging.pixels, area.width, &stamps, state.settings.theme);
    put(&hanging, area.left, area.top);
    let mut tip = Tip::price(priced[0].0, priced[0].1, true, Instant::now());
    if let Some(Hint::Card(card)) = tip.hint(state, Instant::now()) {
        let picture = draw_card(&card, height, state.settings.theme);
        let gap = height / 45 - picture.margin;
        put(&picture, tip.point.0 + gap, tip.point.1 + gap);
    }
    let bytes: Vec<u8> = colors.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect();
    save(output, width as u32, shown as u32, &bytes);
}
