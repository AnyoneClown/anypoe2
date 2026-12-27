//! Draws the panel with made-up data and saves a picture of it:
//! `cargo run --example preview -- list picture.png`
//!
//! The first argument is what to show: `list`, `compact`, `weaker`, `modifiers`, `limits`, `empty`,
//! `problems`, `gear`, `gear-bow`, `gear-boots`, `gear-amulet`, `gear-found`, `settings-1` … `settings-5`,
//! `shop`, `shop-details`, `sales`, `regexes`, `regexes-none`, `regex-form`, `maps`, `maps-one`, `maps-days`, `maps-first`, `maps-none`, `xp`, `xp-first`, `over-game`, `experience`, `currency`, `currency-tab`, `tips`, `inventory`, `stash` or `quad`. After
//! `tablets-`, the first five of them show tablets, and `tablets-only` shows a list without waystones. The options
//! after the file name are `ember`, `slate` or `abyss`, a height such as `h600`, a scale such as
//! `s125`, `n2` to select the second item, `closed` to show it without its details, `at=200,300` for a
//! click at this place, `over=200,300` to leave the mouse there, and `orbs` for the real pictures, or
//! `orbs=folder` for those saved as `chaos.png`, `Breach_Tablet.png` and so on.
//!
//! `live picture.png stone.txt tablet.txt` prices real items from text files first.

mod cells;
mod gear;
mod items;
mod maps;
mod network;
mod stacks;

use app::{run_worker, Desktop, Shared};
use cells::{cells, goods_tab, tips};
use eframe::egui::{self, Event, PointerButton, Pos2};
use gear::fill_gear;
use items::{fill, fill_shop, STONES, TABLETS};
use maps::{fill_maps, over_game, with_death};
use network::network;
use pictures::{set_pictures, stop_waiting};
use settings::{Choice, SavedRegex, Settings, StashTab, ThemeName};
use stacks::fill_stacks;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trade::{Icon, Market, Rates, TradeClient};
use ui::App;
use win::PANEL_WIDTH;

struct Preview {
    shared: Arc<Shared>,
    app: App,
    mode: String,
    output: String,
    frame: u32,
    /// Where to click, frame by frame.
    clicks: Vec<Pos2>,
    /// Where the mouse rests after that, until its hint is there.
    rest: Option<Pos2>,
}

/// Whatever the player copies here is not really on the clipboard.
struct NoSystem;

impl Desktop for NoSystem {
    fn copy(&self, _: &str) -> bool {
        true
    }
}

impl eframe::App for Preview {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        // Every click takes three frames: move, press, release.
        let step = self.frame.saturating_sub(4);
        let Some(&pos) = self.clicks.get(step as usize / 3) else {
            input.events.extend(self.rest.map(Event::PointerMoved).filter(|_| step as usize == 3 * self.clicks.len()));
            return;
        };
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
        if self.frame == if self.rest.is_some() { 90 } else { 24.max(3 * self.clicks.len() as u32 + 12) } {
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

/// Texts for the search field of the stash, as players write them. The last one has no name.
const REGEXES: [(&str, &str); 4] = [
    ("Safe waystones", r#""!mage p|imum p|with t" "tier 1[56]""#),
    ("Rarity from 40%", r#""item r.*([4-9]\d|\d\d\d)%" "!corrupted""#),
    ("Breach tablets to sell", r#""breach tablet" "y of h|of wom""#),
    ("", r#""chaining|eater of worlds""#),
];

fn main() -> eframe::Result {
    stop_waiting(); // for those that are not given here
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map_or("list", |s| s.as_str());
    let (tablets, mode) = mode.strip_prefix("tablets-").map_or((false, mode), |mode| (true, mode));
    let mode = mode.to_string();
    let is_shop = mode.starts_with("shop") || mode == "sales";
    let output = args.get(1).cloned().unwrap_or_else(|| "preview.png".into());
    let options = args.get(2..).unwrap_or_default();
    let number = |prefix: &str| options.iter().find_map(|o| o.strip_prefix(prefix)?.parse::<i32>().ok());
    let height = number("h").unwrap_or(820) as f32;
    let mut settings = Settings { league: "Conquerors of Wraeclast".into(), scale: number("s").unwrap_or(100), ..Default::default() };
    settings.theme = ThemeName::ALL.iter().map(|(t, _)| *t).find(|t| options.iter().any(|o| o == t.id())).unwrap_or_default();
    settings.compact = mode == "compact";
    settings.clock = mode == "maps";
    // Only the pictures of the beginning have the dots of what is new.
    if mode != "empty" {
        settings.seen_pages = ["maps", "xp", "regex"].map(String::from).into();
    }
    settings.details_open = !options.iter().any(|o| o == "closed");
    if mode == "settings-5" {
        // Addresses that are reserved for documentation.
        settings.proxies = [21, 48, 77, 102].map(|n| format!("http://203.0.113.{n}:8080")).to_vec();
        settings.proxies.push("socks5://198.51.100.14:1080".into());
    }
    settings.warn_mods.insert("Players are periodically Cursed with Elemental Weakness".into());
    if mode.starts_with("regex") && mode != "regexes-none" {
        settings.regexes = REGEXES.iter().filter_map(|(name, text)| SavedRegex::new(name, text)).collect();
    }
    let scale = settings.scale as f32 / 100.0;
    let mut orbs = None;
    if let Some(folder) = options.iter().find_map(|o| o.strip_prefix("orbs=")) {
        let files = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
        let pictures = files.filter(|file| file.extension().is_some_and(|e| e == "png"));
        let icon = |file: std::path::PathBuf| Icon {
            name: file.file_stem().unwrap().to_string_lossy().replace('_', " "),
            png: std::fs::read(&file).unwrap(),
        };
        set_pictures(pictures.map(icon).collect());
        orbs = Some(folder.to_string());
    }
    if options.iter().any(|o| o == "orbs") {
        let load = TradeClient::default().icons(Vec::new()).expect("the own connection is always there");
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
    if mode == "tips" {
        tips(&output, number("h").unwrap_or(1440), settings.theme);
        return Ok(());
    }
    if mode == "over-game" || mode == "experience" {
        over_game(&output, number("h").unwrap_or(1440), settings.theme, mode == "over-game");
        return Ok(());
    }
    let shared = Shared::new(settings.clone());
    let rates = Rates::fixed(&[("divine", 294.0), ("chaos", 10.7), ("alch", 0.4), ("perfect-orb-of-transmutation", 34.0)]);
    let mut clicks = Vec::new();
    if mode == "live" {
        for path in options {
            let mut state = shared.lock();
            assert!(state.add(&std::fs::read_to_string(path).unwrap()));
            let id = state.entries[0].id;
            if state.has_popup(id) {
                state.open_popup(id, false);
            }
        }
        let shared = shared.clone();
        std::thread::spawn(move || run_worker(shared));
    } else {
        shared.lock().leagues = vec![settings.league.clone(), "Standard".into()];
        shared.lock().rates = Some(rates);
        if is_shop {
            shared.lock().settings.account = "Exile#1234".into();
            fill_shop(&shared, &rates);
        }
        if mode == "shop-details" {
            clicks = vec![Pos2::new(200.0, 543.0)]; // a row that the details would hide
        }
        if mode.starts_with("currency") {
            fill_stacks(&shared, &rates);
        } else if mode.starts_with("gear") {
            fill_gear(&shared, &rates, &mode);
            if !settings.details_open {
                shared.lock().popup = None;
            }
            // Theirs are in folders inside that one.
            let names: Vec<_> = shared.lock().entries.iter().filter_map(|entry| entry.item.picture()).collect();
            let file = |name: &&str| std::fs::read(format!("{}/{name}.png", orbs.as_ref()?)).ok();
            set_pictures(names.iter().filter_map(|name| Some(Icon { name: name.to_string(), png: file(name)? })).collect());
        } else if mode != "empty" {
            match (tablets, mode.as_str()) {
                (true, "only") => fill(&shared, &rates, &[], &TABLETS, false),
                (true, _) => fill(&shared, &rates, &STONES[4..], &TABLETS[2..], mode == "weaker"),
                _ => fill(&shared, &rates, &STONES, &[], mode == "weaker"),
            }
        }
        if mode != "maps-none" && mode != "empty" {
            fill_maps(&mut shared.lock().maps, mode == "maps-first" || mode == "xp-first");
        }
        if mode == "currency-tab" {
            goods_tab(&output, number("h").unwrap_or(1440), &shared.lock());
            return Ok(());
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
                vec![Pos2::new(258.0, 557.0), Pos2::new(400.0, 489.0)]
            } else {
                vec![Pos2::new(81.0, 506.0), Pos2::new(230.0, 486.0)]
            };
        }
    }
    if mode == "regexes" {
        // The first one is copied, and then the mouse is away.
        clicks = vec![Pos2::new(200.0, 110.0), Pos2::new(200.0, height - 90.0)];
    }
    let place = |text: &str| text.split_once(',').and_then(|(x, y)| Some(Pos2::new(x.parse().ok()?, y.parse().ok()?)));
    clicks.extend(options.iter().filter_map(|o| place(o.strip_prefix("at=")?)));
    let rest = options.iter().find_map(|o| place(o.strip_prefix("over=")?));
    let viewport =
        egui::ViewportBuilder::default().with_inner_size([PANEL_WIDTH * scale, height * scale]).with_decorations(false).with_active(false);
    let native = eframe::NativeOptions { viewport, ..Default::default() };
    let create = move |cc: &eframe::CreationContext| {
        let mut app = App::new(shared.clone(), &cc.egui_ctx, NoSystem);
        if mode == "modifiers" {
            app.open_modifiers();
        }
        if is_shop {
            app.open_shop(mode == "sales");
        }
        if mode.starts_with("regexes") {
            app.open_regexes();
        }
        if mode == "regex-form" {
            app.edit_regex(0);
        }
        if mode.starts_with("maps") {
            let map = with_death(&shared.lock().maps).filter(|_| mode == "maps-one");
            app.open_maps(mode == "maps-days", map);
        }
        if mode.starts_with("xp") {
            app.open_levels();
        }
        if let Some(tab) = mode.strip_prefix("settings-").and_then(|n| n.parse::<usize>().ok()) {
            app.open_settings(tab - 1);
        }
        Ok(Box::new(Preview { shared, app, mode, output, frame: 0, clicks, rest }) as Box<dyn eframe::App>)
    };
    eframe::run_native("preview", native, Box::new(create))
}
