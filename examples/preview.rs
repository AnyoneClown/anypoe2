//! Draws the panel with made-up data and saves a picture of it:
//! `cargo run --example preview -- list picture.png`
//!
//! The first argument is what to show: `list`, `compact`, `weaker`, `modifiers`, `limits`, `empty`,
//! `problems`, `settings-1` … `settings-5`, `inventory`, `stash` or `quad`. After `tablets-`, the
//! first five of them show tablets, and `tablets-only` shows a list without waystones. The options
//! after the file name are `ember`, `slate` or `abyss`, a height such as `h600`, a scale such as
//! `s125`, `n2` to select the second item, `closed` to show it without its details, and `orbs` for
//! the real pictures, or `orbs=folder` for those saved as `chaos.png`, `Breach_Tablet.png` and so on.
//!
//! `live picture.png stone.txt tablet.txt` prices real items from text files first.

use eframe::egui::{self, Event, PointerButton, Pos2};
use std::sync::Arc;
use std::time::{Duration, Instant};
use waystone_pricer::{
    app::{run_worker, Shared, Status},
    item::{Limits, Measure, Values},
    marks::{Area, Container, Label, Layout, Stamp, Tab, Tone},
    net::{Health, Network, RouteStatus, Usage},
    pictures::{set_pictures, stop_waiting},
    pricing::{estimate, Conditions, PriceResult, QuerySpec},
    settings::{Choice, Settings, StashTab, ThemeName},
    trade::{unix_now, Icon, Listing, Market, Rates, TradeClient},
    ui::{draw_stamps, App},
    win::PANEL_WIDTH,
};

struct Preview {
    shared: Arc<Shared>,
    app: App,
    mode: String,
    output: String,
    frame: u32,
    /// Where to click, frame by frame.
    clicks: Vec<Pos2>,
}

impl eframe::App for Preview {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        // Every click takes three frames: move, press, release.
        let step = self.frame.saturating_sub(4);
        let Some(&pos) = self.clicks.get(step as usize / 3) else { return };
        match step % 3 {
            0 => input.events.push(Event::PointerMoved(pos)),
            n => input.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: n == 1,
                modifiers: Default::default(),
            }),
        }
    }

    fn update(&mut self, context: &egui::Context, frame: &mut eframe::Frame) {
        self.app.update(context, frame);
        if self.mode == "live" && self.shared.lock().entries.iter().any(|e| e.is_queued()) {
            return;
        }
        self.frame += 1;
        if self.frame == 24 {
            context.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let shot = context
            .input(|i| i.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(image) = shot {
            let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            save(&self.output, image.width() as u32, image.height() as u32, &bytes);
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        context.request_repaint();
    }
}

fn save(path: &str, width: u32, height: u32, rgba: &[u8]) {
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(rgba).unwrap();
}

/// The prices over an inventory or a tab of the stash. The one in the game belongs to Grinding Gear Games, so this one is
/// only a plain grid with stones.
fn cells(output: &str, height: i32, kind: StashTab) {
    let layout = Layout::of(Area { left: 0, top: 0, width: height * 16 / 9, height }, Tab::new(kind, false));
    let container = if kind == StashTab::Off { Container::Inventory } else { Container::Stash };
    let grid = layout.grid(container).unwrap();
    let whole = grid.whole();
    let price = |amount: &str, currency: &str, tone| (Label { amount: amount.into(), currency: currency.into(), tone }, false);
    let stones = [
        ((0, 0), (price("3", "divine", Tone::Sure).0, true)),
        ((1, 0), price("85", "exalted", Tone::Sure)),
        ((2, 0), price("120", "exalted", Tone::Sure)),
        ((0, 1), price("35", "chaos", Tone::Sure)),
        ((1, 1), price("~12", "exalted", Tone::Unsure)),
        ((2, 1), price("1", "divine", Tone::Sure)),
        ((0, 2), price("…", "", Tone::Waiting)),
        ((1, 2), price("?", "", Tone::Unknown)),
        ((2, 2), price("~150", "chaos", Tone::Unsure)),
        ((3, 0), price("6", "exalted", Tone::Sure)),
        ((4, 0), price("2", "divine", Tone::Sure)),
        ((5, 0), price("48", "exalted", Tone::Sure)),
        ((3, 1), price("18", "chaos", Tone::Sure)),
        ((4, 1), price("90", "exalted", Tone::Sure)),
        ((5, 1), price("…", "", Tone::Waiting)),
    ];
    let mut colors = vec![[0x12u8, 0x10, 0x0f]; (whole.width * whole.height) as usize];
    let (columns, rows) = grid.size();
    for cell in (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row))) {
        let a = grid.place(cell);
        let stone = stones.iter().any(|(c, _)| *c == cell);
        for (x, y) in (1..a.height).flat_map(|y| (1..a.width).map(move |x| (x, y))) {
            // A leaning oval with the light from above.
            let (u, v) = (x as f32 / a.width as f32 * 2.0 - 1.0, y as f32 / a.height as f32 * 2.0 - 1.0);
            let far = ((u * 1.45 + v * 0.3).powi(2) + (v * 1.15).powi(2)).sqrt();
            let light = (1.25 - v * 0.6 - u * 0.4 - far * 0.5).clamp(0.3, 1.6);
            let color = if stone && far < 0.92 { [96.0, 84.0, 74.0].map(|c| (c * light) as u8) } else { [0x1c, 0x19, 0x17] };
            colors[((a.top + y) * whole.width + a.left + x) as usize] = color;
        }
    }
    let stamps: Vec<Stamp> = stones.into_iter().map(|(cell, (label, taken))| Stamp { area: grid.place(cell), label, taken }).collect();
    let picture = draw_stamps(whole.width, whole.height, &stamps, ThemeName::Ember);
    let over = |(below, pixel): (&[u8; 3], &u32)| {
        let left = 255 - (pixel >> 24);
        let mix = |i: usize| (below[i] as u32 * left / 255 + (pixel >> (16 - 8 * i) & 0xff)).min(255) as u8;
        [mix(0), mix(1), mix(2), 255]
    };
    let bytes: Vec<u8> = colors.iter().zip(&picture.pixels).flat_map(over).collect();
    save(output, whole.width as u32, whole.height as u32, &bytes);
}

const MODS: [&str; 6] = [
    "Monsters deal 28(25-30)% of Damage as Extra Cold",
    "Monsters have 412(400-450)% increased Critical Hit Chance",
    "Area is overrun by the Abyssal",
    "Players are periodically Cursed with Elemental Weakness",
    "Monsters are Armoured",
    "Players have 27(30-25)% less Recovery Rate of Life and Energy Shield",
];

/// These have the modifier that is marked as dangerous.
const DANGEROUS: [&str; 2] = ["Tranquil Progression", "Dire Expedition"];

fn stone(rarity: &str, name: &str, tier: i32, v: Values, extra: &str) -> String {
    let labels = ["Item Rarity", "Pack Size", "Monster Rarity", "Monster Effectiveness", "Waystone Drop Chance"];
    let props: String = labels.iter().zip(v).filter(|(_, v)| *v > 0).map(|(l, v)| format!("{l}: +{v}% (augmented)\n")).collect();
    let mods = match rarity {
        "Normal" => &MODS[..0],
        "Magic" => &MODS[..2],
        _ if DANGEROUS.contains(&name) => &MODS[..],
        _ => &MODS[..3],
    };
    let mods: String = mods.iter().map(|m| format!("{{ Prefix Modifier \"X\" (Tier: 1) }}\n{m}\n")).collect();
    let name =
        if rarity == "Magic" { format!("{name} Waystone (Tier {tier}) of Evasion") } else { format!("{name}\nWaystone (Tier {tier})") };
    format!("Item Class: Waystones\nRarity: {rarity}\n{name}\n--------\nRevives Available: 1\n{props}--------\nItem Level: 81\n--------\n{mods}{extra}")
}

type Prices = &'static [(f64, &'static str)];
type Example = (&'static str, &'static str, i32, Values, &'static str, Prices);

const STONES: [Example; 9] = [
    ("Magic", "Fleeting", 12, [0, 11, 0, 0, 30], "", &[]),
    ("Rare", "Ancestral Progression", 15, [0, 22, 0, 13, 60], "", &[(3.0, "exalted"); 6]),
    ("Rare", "Dire Expedition", 15, [31, 9, 18, 0, 80], "", &[(1.0, "chaos"), (2.0, "chaos"), (25.0, "exalted")]),
    (
        "Rare",
        "Terror Edge with a Very Long Generated Name",
        16,
        [64, 31, 55, 22, 120],
        "--------\nCorrupted\n",
        &[(1.0, "divine"), (1.0, "divine"), (1.0, "divine"), (340.0, "exalted"), (2.0, "divine")],
    ),
    (
        "Rare",
        "Blasted Control",
        15,
        [17, 20, 32, 45, 90],
        "",
        &[(9.0, "chaos"), (10.0, "chaos"), (12.0, "chaos"), (18.0, "chaos"), (20.0, "chaos")],
    ),
    ("Rare", "Hollow Path", 14, [0, 14, 0, 0, 70], "", &[]),
    ("Rare", "Destiny Remnant", 15, [27, 16, 36, 0, 100], "--------\nCorrupted\n", &[]),
    ("Normal", "Waystone", 13, [0, 0, 0, 0, 0], "", &[(1.0, "alch"), (1.0, "exalted"), (1.0, "exalted"), (1.0, "exalted")]),
    (
        "Rare",
        "Tranquil Progression",
        15,
        [52, 29, 41, 26, 100],
        "--------\nCorrupted\n--------\nNote: ~b/o 20 chaos\n",
        &[
            (1.0, "chaos"),
            (32.0, "chaos"),
            (35.0, "chaos"),
            (1.0, "perfect-orb-of-transmutation"),
            (35.0, "chaos"),
            (38.0, "chaos"),
            (40.0, "chaos"),
            (1.5, "divine"),
            (2.0, "divine"),
            (3.0, "divine"),
            (6.0, "divine"),
        ],
    ),
];

/// Rarity, name, type, uses, modifiers, the rest of the text, prices.
type ExampleTablet = (&'static str, &'static str, &'static str, i32, &'static [&'static str], &'static str, Prices);

const TABLETS: [ExampleTablet; 9] = [
    ("Normal", "", "Temple Tablet", 10, &[], "", &[(1.0, "exalted"); 5]),
    (
        "Magic",
        "Teeming Overseer Tablet of Hunting",
        "Overseer Tablet",
        10,
        &["Map has 36(30-40)% increased Magic Monsters", "Map Bosses are Hunted by Azmeri Spirits"],
        "",
        &[(2.0, "exalted"), (3.0, "exalted"), (3.0, "exalted"), (5.0, "exalted")],
    ),
    (
        "Unique",
        "Season of the Hunt",
        "Irradiated Tablet",
        5,
        &["Map Bosses are Hunted by Azmeri Spirits", "Map contains 3 additional Azmeri Spirits"],
        "",
        &[(3.0, "divine"), (3.0, "divine"), (4.0, "divine"), (4.0, "divine"), (5.0, "divine")],
    ),
    (
        "Rare",
        "Runic Monolith",
        "Expedition Tablet",
        8,
        &["30(25-35)% increased Quantity of Expedition Logbooks dropped by Runic Monsters in Map", "Expeditions in Map have 3 Remnants"],
        "",
        &[],
    ),
    (
        "Rare",
        "Tainted Writ",
        "Abyss Tablet",
        10,
        &["Abysses in Map spawn 25(20-30)% increased Monsters", "Map contains an additional Strongbox"],
        "",
        &[(40.0, "exalted"), (45.0, "exalted"), (45.0, "exalted"), (50.0, "exalted")],
    ),
    (
        "Rare",
        "Sacred Offering",
        "Ritual Tablet",
        3,
        &[
            "Rerolling Favours at Ritual Altars in Map costs 25(30-20)% reduced Tribute",
            "Deferring Favours at Ritual Altars in Map costs 25(30-20)% reduced Tribute",
        ],
        "--------\nCorrupted\n",
        &[(1.0, "chaos"), (4.0, "chaos"), (6.0, "chaos"), (15.0, "chaos")],
    ),
    (
        "Rare",
        "Planar Challenge",
        "Delirium Tablet",
        10,
        &["7(5-7)% increased Pack Size in Map", "Delirium Fog in Map dissipates 25(30-20)% slower"],
        "",
        &[(20.0, "exalted"), (22.0, "exalted"), (25.0, "exalted"), (25.0, "exalted")],
    ),
    (
        "Unique",
        "Visions of Paradise",
        "Ritual Tablet",
        5,
        &["Can Reroll Favours at Ritual Altars in your Maps twice as many times"],
        "",
        &[(1.0, "divine"); 5],
    ),
    (
        "Rare",
        "Otherworldly Passage",
        "Breach Tablet",
        7,
        &[
            "7(5-7)% increased Pack Size in Map",
            "Map has 36(30-40)% increased Magic Monsters",
            "Breach Hives in Map have 3 additional waves of Hiveborn Monsters",
            "45% increased Quantity of Hiveblood found in Map",
        ],
        "--------\nNote: ~b/o 1 divine\n",
        &[
            (1.0, "exalted"),
            (230.0, "exalted"),
            (250.0, "exalted"),
            (260.0, "exalted"),
            (1.0, "divine"),
            (1.0, "divine"),
            (30.0, "chaos"),
            (1.5, "divine"),
            (2.0, "divine"),
        ],
    ),
];

fn tablet((rarity, name, base, uses, mods, extra, _): ExampleTablet) -> String {
    let mods: String = mods.iter().map(|m| format!("{{ Prefix Modifier \"X\" (Tier: 1) }}\n{m}\n")).collect();
    let name = if matches!(rarity, "Normal" | "Magic") { [name, base][name.is_empty() as usize].into() } else { format!("{name}\n{base}") };
    format!("Item Class: Tablet\nRarity: {rarity}\n{name}\n--------\nItem Level: 81\n--------\n{{ Implicit Modifier }}\nAdds something to a Map\n{uses} uses remaining\n--------\n{mods}{extra}")
}

/// Adds an item. Most of its listings are worse than it if `weaker`, and none of them otherwise.
fn add(shared: &Shared, rates: &Rates, text: &str, prices: Prices, weaker: bool) {
    let mut state = shared.lock();
    let settings = state.settings.clone();
    assert!(state.add(text), "{text}");
    let entry = &mut state.entries[0];
    let missing = (weaker && entry.item.mod_lines.len() == 4) as usize;
    let measures = entry.item.measures();
    let value = |i: usize, (measure, value): &(Measure, i32)| {
        let i = i as i32;
        let near = match measure {
            _ if *value == 0 || measure.is_flag() => *value,
            Measure::Property(_) if weaker => value * 9 / 10 + i,
            Measure::Property(_) => value + i * 3,
            Measure::Uses => (value + i % 4).min(10),
            Measure::Modifier(_) => {
                let by = (i % 3 - weaker as i32) * (value.abs() / 10).min(3);
                if measure.is_within(value + 1, *value) {
                    value + by
                } else {
                    value - by
                }
            }
        };
        (*measure, near)
    };
    let listing = |(i, (amount, currency)): (usize, &(f64, &str))| Listing {
        seller: format!("Seller#{:04}", 1000 + i * 77),
        amount: *amount,
        currency: currency.to_string(),
        indexed: Some(unix_now() - 700 * (i as i64 * i as i64 * 6 + 1)),
        instant: i % 3 != 2,
        corrupted: i % 2 == 0,
        // Some of them lack a modifier.
        values: measures
            .iter()
            .filter(|(m, _)| missing == 0 || i % 3 != 1 || m.stat().is_none_or(|s| s.code != "MM"))
            .map(|own| value(i, own))
            .collect(),
    };
    let listings: Vec<Arc<Listing>> = prices.iter().enumerate().map(listing).map(Arc::new).collect();
    let spec = QuerySpec::new(&entry.item, if weaker { 90 } else { 100 }, missing, &settings);
    let own: Limits = measures.iter().copied().filter(|(measure, _)| spec.limit(*measure).is_some()).collect();
    let stage = weaker as usize * (1 + missing);
    let conditions = Conditions::new(&entry.item, None, &settings);
    let result = PriceResult {
        spec,
        url: String::new(),
        total: Some(462),
        stage,
        estimate: estimate(&listings, &own, rates, &settings, stage),
        own,
        listings,
        found_at: Instant::now(),
    };
    entry.set_result(result, conditions, &settings);
    entry.status = Status::Done;
}

fn fill(shared: &Shared, rates: &Rates, stones: &[Example], tablets: &[ExampleTablet], weaker: bool) {
    for (rarity, name, tier, values, extra, prices) in stones {
        add(shared, rates, &stone(rarity, name, *tier, *values, extra), prices, weaker);
        let entry = &mut shared.lock().entries[0];
        match *name {
            "Hollow Path" => (entry.status, entry.result) = (Status::Failed("trade answered 503".into()), None),
            "Destiny Remnant" => (entry.status, entry.result) = (Status::Pending, None),
            _ => {}
        }
    }
    for example in tablets {
        add(shared, rates, &tablet(*example), example.6, weaker || example.4.len() == 4);
    }
    let mut state = shared.lock();
    state.waiting_until = Some(Instant::now() + Duration::from_secs(154));
    state.network = network(&[]);
}

/// The user's own connection and invented proxies in every state there is.
fn network(proxies: &[String]) -> Network {
    let now = Instant::now();
    let later = now + Duration::from_secs(60);
    let usage = |used| [(used % 5, 5, 10), (used, 30, 300)].map(|(used, max, period)| Usage { max, period, ends: vec![later; used] });
    let route = |source: &str, name: &str, health, used: usize| RouteStatus {
        source: source.into(),
        name: name.into(),
        health,
        limited_until: (used >= 29).then(|| now + Duration::from_secs(154)),
        usage: if used > 0 { usage(used).to_vec() } else { Vec::new() },
    };
    let down = Health::Down { until: now + Duration::from_secs(48), why: "no connection (no answer in time)".into() };
    let states = [(Health::Works, 11), (Health::Works, 29), (Health::Checking, 0), (down, 4), (Health::Works, 0)];
    let mut routes = vec![route("", "Your own connection", Health::Works, 12)];
    for (proxy, (health, used)) in proxies.iter().zip(states) {
        routes.push(route(proxy, proxy.rsplit(['/', '@']).next().unwrap(), health, used));
    }
    Network { routes, failed_lists: Vec::new(), unused: Vec::new() }
}

fn main() -> eframe::Result {
    stop_waiting(); // for those that are not given here
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map_or("list", |s| s.as_str());
    let (tablets, mode) = mode.strip_prefix("tablets-").map_or((false, mode), |mode| (true, mode));
    let mode = mode.to_string();
    let output = args.get(1).cloned().unwrap_or_else(|| "preview.png".into());
    let options = args.get(2..).unwrap_or_default();
    let number = |prefix: &str| options.iter().find_map(|o| o.strip_prefix(prefix)?.parse::<i32>().ok());
    let height = number("h").unwrap_or(820) as f32;
    let mut settings = Settings { league: "Conquerors of Wraeclast".into(), scale: number("s").unwrap_or(100), ..Default::default() };
    settings.theme = ThemeName::ALL.iter().map(|(t, _)| *t).find(|t| options.iter().any(|o| o == t.id())).unwrap_or_default();
    settings.compact = mode == "compact";
    settings.details_open = !options.iter().any(|o| o == "closed");
    if mode == "settings-5" {
        // Addresses that are reserved for documentation.
        settings.proxies = [21, 48, 77, 102].map(|n| format!("http://203.0.113.{n}:8080")).to_vec();
        settings.proxies.push("socks5://198.51.100.14:1080".into());
    }
    settings.warn_mods.insert("Players are periodically Cursed with Elemental Weakness".into());
    let scale = settings.scale as f32 / 100.0;
    if let Some(folder) = options.iter().find_map(|o| o.strip_prefix("orbs=")) {
        let files = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
        let pictures = files.filter(|file| file.extension().is_some_and(|e| e == "png"));
        let icon = |file: std::path::PathBuf| Icon {
            name: file.file_stem().unwrap().to_string_lossy().replace('_', " "),
            png: std::fs::read(&file).unwrap(),
        };
        set_pictures(pictures.map(icon).collect());
    }
    if options.iter().any(|o| o == "orbs") {
        let load = TradeClient::default().icons().expect("the own connection is always there");
        let (pictures, complete) = load(&|_| false);
        assert!(complete, "the pictures could not be loaded");
        set_pictures(pictures);
    }
    let tab = match mode.as_str() {
        "inventory" => Some(StashTab::Off),
        "stash" => Some(StashTab::Waystones),
        "quad" => Some(StashTab::Quad),
        _ => None,
    };
    if let Some(tab) = tab {
        cells(&output, number("h").unwrap_or(1440), tab);
        return Ok(());
    }
    let shared = Shared::new(settings.clone());
    let rates = Rates::fixed(&[("divine", 294.0), ("chaos", 10.7), ("alch", 0.4), ("perfect-orb-of-transmutation", 34.0)]);
    let mut clicks = Vec::new();
    if mode == "live" {
        for path in options {
            assert!(shared.lock().add(&std::fs::read_to_string(path).unwrap()));
        }
        let shared = shared.clone();
        std::thread::spawn(move || run_worker(shared));
    } else {
        shared.lock().leagues = vec![settings.league.clone(), "Standard".into()];
        shared.lock().rates = Some(rates);
        if mode != "empty" {
            match (tablets, mode.as_str()) {
                (true, "only") => fill(&shared, &rates, &[], &TABLETS, false),
                (true, _) => fill(&shared, &rates, &STONES[4..], &TABLETS[2..], mode == "weaker"),
                _ => fill(&shared, &rates, &STONES, &[], mode == "weaker"),
            }
        }
        let network = network(&shared.lock().settings.proxies);
        shared.lock().network = network;
        if mode == "problems" {
            let mut state = shared.lock();
            state.hotkey_problem = Some("Another program is using Ctrl+Q. Close it or choose another hotkey in the settings.".into());
            state.trade_problem = Some("no connection (timeout: global)".into());
            state.waiting_until = Some(Instant::now() + Duration::from_secs(15));
            state.selected = Some(6);
        }
        if let Some(n) = number("n") {
            let mut state = shared.lock();
            state.selected = state.entries.get(n as usize - 1).map(|entry| entry.id);
        }
        if mode == "limits" {
            // Raises one limit and switches another one off; works with the usual size only.
            clicks = if tablets {
                vec![Pos2::new(258.0, 532.0), Pos2::new(400.0, 464.0)]
            } else {
                vec![Pos2::new(81.0, 481.0), Pos2::new(230.0, 461.0)]
            };
        }
    }
    let viewport =
        egui::ViewportBuilder::default().with_inner_size([PANEL_WIDTH * scale, height * scale]).with_decorations(false).with_active(false);
    let native = eframe::NativeOptions { viewport, ..Default::default() };
    let create = move |cc: &eframe::CreationContext| {
        let mut app = App::new(shared.clone(), &cc.egui_ctx);
        if mode == "modifiers" {
            app.open_modifiers();
        }
        if let Some(tab) = mode.strip_prefix("settings-").and_then(|n| n.parse::<usize>().ok()) {
            app.open_settings(tab - 1);
        }
        Ok(Box::new(Preview { shared, app, mode, output, frame: 0, clicks }) as Box<dyn eframe::App>)
    };
    eframe::run_native("preview", native, Box::new(create))
}
