//! Draws the panel with made-up data and saves a picture of it:
//! `cargo run --example preview -- list picture.png`
//!
//! The first argument is what to show: `list`, `compact`, `weaker`, `modifiers`, `limits`, `empty`, `problems`,
//! `settings-1` … `settings-5`, `inventory`, `stash` or `quad`. The options after the file name are
//! `ember`, `slate` or `abyss`, a height such as `h600`, a scale such as `s125`, and `orbs` for the
//! real pictures of the currencies, or `orbs=folder` for those saved as `chaos.png` and so on.
//!
//! `live picture.png stone1.txt stone2.txt` prices real waystones from text files first.

use eframe::egui::{self, Event, PointerButton, Pos2};
use std::sync::Arc;
use std::time::{Duration, Instant};
use waystone_pricer::{
    app::{run_worker, Shared, Status},
    connection::{Health, Network, RouteStatus},
    marks::{Area, Container, Label, Layout, Stamp, Tone},
    parser::Values,
    pricing::{estimate, Conditions, PriceResult, QuerySpec},
    ratelimit::Usage,
    rates::Rates,
    settings::{Choice, Settings, StashTab, ThemeName},
    trade::{unix_now, Icon, Listing, Market, TradeClient},
    ui::{draw_stamps, set_pictures, App},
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
fn cells(output: &str, height: i32, tab: StashTab) {
    let layout = Layout::of(Area { left: 0, top: 0, width: height * 16 / 9, height }, tab, false);
    let container = if tab == StashTab::Off { Container::Inventory } else { Container::Stash };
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

type Example = (&'static str, &'static str, i32, Values, &'static str, &'static [(f64, &'static str)]);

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

/// `weaker`: most of the listings are worse than the waystones.
fn fill(shared: &Shared, rates: &Rates, weaker: bool) {
    let mut state = shared.lock();
    let settings = state.settings.clone();
    let (percent, growth) = if weaker { (90, 1) } else { (100, 3) };
    for (rarity, name, tier, values, extra, prices) in STONES {
        assert!(state.add(&stone(rarity, name, tier, values, extra)));
        let listings: Vec<Listing> = prices
            .iter()
            .enumerate()
            .map(|(i, (amount, currency))| Listing {
                seller: format!("Seller#{:04}", 1000 + i * 77),
                amount: *amount,
                currency: currency.to_string(),
                indexed: Some(unix_now() - 700 * (i as i64 * i as i64 * 6 + 1)),
                instant: i % 3 != 2,
                corrupted: i % 2 == 0,
                values: values.map(|v| if v > 0 { v * percent / 100 + i as i32 * growth } else { 0 }),
            })
            .collect();
        let entry = &mut state.entries[0];
        let status = match name {
            "Hollow Path" => Status::Failed("trade answered 503".into()),
            "Destiny Remnant" => Status::Pending,
            _ => Status::Done,
        };
        if status == Status::Done {
            entry.result = Some(PriceResult {
                spec: QuerySpec::new(&entry.stone, percent, &settings),
                own: values,
                url: String::new(),
                total: Some(462),
                stage: weaker as usize,
                estimate: estimate(&listings.iter().collect::<Vec<_>>(), &values, rates, &settings, weaker as usize),
                listings,
                found_at: Instant::now(),
            });
            entry.conditions = Some(Conditions::new(&entry.stone, None, &settings));
            entry.priced_at = Some(Instant::now());
        }
        entry.status = status;
    }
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_else(|| "list".into());
    let output = args.get(1).cloned().unwrap_or_else(|| "preview.png".into());
    let options = args.get(2..).unwrap_or_default();
    let number = |prefix: &str| options.iter().find_map(|o| o.strip_prefix(prefix)?.parse::<i32>().ok());
    let height = number("h").unwrap_or(820) as f32;
    let mut settings = Settings { league: "Conquerors of Wraeclast".into(), scale: number("s").unwrap_or(100), ..Default::default() };
    settings.theme = ThemeName::ALL.iter().map(|(t, _)| *t).find(|t| options.iter().any(|o| o == t.id())).unwrap_or_default();
    settings.compact = mode == "compact";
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
            currency: file.file_stem().unwrap().to_string_lossy().into(),
            png: std::fs::read(&file).unwrap(),
        };
        set_pictures(pictures.map(icon).collect());
    }
    if options.iter().any(|o| o == "orbs") {
        let load = TradeClient::default().icons().expect("the own connection is always there");
        let (pictures, complete) = load();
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
        shared.lock().rates = Some(rates.clone());
        if mode != "empty" {
            fill(&shared, &rates, mode == "weaker");
        }
        let network = network(&shared.lock().settings.proxies);
        shared.lock().network = network;
        if mode == "problems" {
            let mut state = shared.lock();
            state.hotkey_problem = Some("Another program is using Ctrl+Q. Close it or choose another hotkey in the settings.".into());
            state.trade_problem = Some("Trying again: no connection (timeout: global)".into());
            state.waiting_until = Some(Instant::now() + Duration::from_secs(15));
            state.selected = Some(6);
        }
        if mode == "limits" {
            // Raises one limit and switches another one off; works with the usual size only.
            clicks = vec![Pos2::new(81.0, 508.0), Pos2::new(230.0, 488.0)];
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
