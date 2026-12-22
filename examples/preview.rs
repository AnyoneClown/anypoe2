//! Малює панель із вигаданими даними та зберігає знімок:
//! `cargo run --example preview -- list|empty|settings знімок.png`
//! або справді оцінює камені з файлів: `-- live знімок.png камінь1.txt камінь2.txt`|empty|settings знімок.png`

use eframe::egui::{self, Event, PointerButton, Pos2};
use std::sync::Arc;
use std::time::{Duration, Instant};
use waystone_pricer::{
    app::{run_worker, Shared, Status},
    parser::Values,
    pricing::{estimate, PriceResult, QuerySpec},
    settings::Settings,
    trade::{unix_now, Listing, Rates},
    ui::App,
    win::PANEL_WIDTH,
};

struct Preview {
    shared: Arc<Shared>,
    app: App,
    mode: String,
    output: String,
    frame: u32,
}

impl eframe::App for Preview {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        // Відкриваємо налаштування справжнім кліком по значку.
        if self.mode == "settings" && (3..=5).contains(&self.frame) {
            let pos = Pos2::new(PANEL_WIDTH - 80.0, 14.0);
            input.events.push(Event::PointerMoved(pos));
            if self.frame > 3 {
                input.events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed: self.frame == 4, modifiers: Default::default() });
            }
        }
    }

    fn update(&mut self, context: &egui::Context, frame: &mut eframe::Frame) {
        self.app.update(context, frame);
        let working = self.mode == "live" && self.shared.lock().entries.iter().any(|e| matches!(e.status, Status::Pending | Status::Working));
        if working {
            context.request_repaint();
            return;
        }
        self.frame += 1;
        if self.frame == 12 {
            context.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let shot = context.input(|i| i.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(image) = shot {
            let file = std::fs::File::create(&self.output).unwrap();
            let mut encoder = png::Encoder::new(file, image.width() as u32, image.height() as u32);
            encoder.set_color(png::ColorType::Rgba);
            let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        context.request_repaint();
    }
}

fn stone(rarity: &str, name: &str, tier: i32, v: Values, extra: &str) -> String {
    let labels = ["Item Rarity", "Pack Size", "Monster Rarity", "Monster Effectiveness", "Waystone Drop Chance"];
    let props: String = labels.iter().zip(v).filter(|(_, v)| *v > 0).map(|(l, v)| format!("{l}: +{v}% (augmented)\n")).collect();
    let mods = "{ Prefix Modifier \"X\" (Tier: 1) }\nMonsters are Evasive\n".repeat(6);
    format!("Item Class: Waystones\nRarity: {rarity}\n{name}\nWaystone (Tier {tier})\n--------\nRevives Available: 1\n{props}--------\nItem Level: 81\n--------\n{mods}{extra}")
}

fn main() -> eframe::Result {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "list".into());
    let output = std::env::args().nth(2).unwrap_or_else(|| "preview.png".into());
    let settings = Settings { league: "Conquerors of Wraeclast".into(), ..Default::default() };
    let shared = Shared::new(settings.clone());
    let rates = Rates::fixed(&[("divine", 294.0), ("chaos", 10.7)]);
    {
        let mut state = shared.lock();
        state.leagues = vec![settings.league.clone(), "Standard".into()];
        state.rates = Some(rates.clone());
        if mode == "live" {
            state.leagues.clear();
            state.rates = None;
            for path in std::env::args().skip(3) {
                assert!(state.add(&std::fs::read_to_string(path).unwrap()));
            }
        } else if mode != "empty" {
            let stones: [(&str, &str, i32, Values, &str, &[(f64, &str)]); 8] = [
                ("Magic", "Fleeting Waystone of Evasion", 12, [0, 11, 0, 0, 30], "", &[]),
                ("Rare", "Ancestral Progression", 15, [0, 22, 0, 13, 60], "", &[(3.0, "exalted"); 6]),
                ("Rare", "Dire Expedition", 15, [31, 9, 18, 0, 80], "", &[(1.0, "chaos"), (2.0, "chaos"), (25.0, "exalted")]),
                ("Rare", "Terror Edge with a Very Long Generated Name", 16, [64, 31, 55, 22, 120], "--------\nCorrupted\n", &[(1.0, "divine"), (1.0, "divine"), (1.0, "divine"), (340.0, "exalted"), (2.0, "divine")]),
                ("Rare", "Blasted Control", 15, [17, 20, 32, 45, 90], "", &[(9.0, "chaos"), (10.0, "chaos"), (12.0, "chaos"), (18.0, "chaos"), (20.0, "chaos")]),
                ("Rare", "Hollow Path", 14, [0, 14, 0, 0, 70], "", &[]),
                ("Rare", "Destiny Remnant", 15, [27, 16, 36, 0, 100], "--------\nCorrupted\n", &[]),
                ("Rare", "Tranquil Progression", 15, [52, 29, 41, 26, 100], "--------\nCorrupted\n--------\nNote: ~b/o 20 chaos\n", &[(1.0, "chaos"), (32.0, "chaos"), (35.0, "chaos"), (1.0, "greater-exalted-orb"), (35.0, "chaos"), (38.0, "chaos"), (40.0, "chaos"), (1.5, "divine"), (2.0, "divine")]),
            ];
            for (rarity, name, tier, values, extra, prices) in stones {
                assert!(state.add(&stone(rarity, name, tier, values, extra)));
                let listings: Vec<Listing> = prices
                    .iter()
                    .enumerate()
                    .map(|(i, (amount, currency))| Listing {
                        seller: format!("s{i}"),
                        amount: *amount,
                        currency: currency.to_string(),
                        indexed: Some(unix_now() - 700 * (i as i64 * i as i64 * 6 + 1)),
                        values: values.map(|v| if v > 0 { v + i as i32 } else { 0 }),
                    })
                    .collect();
                let (comparables, price, confidence) = estimate(&listings, &rates, "", 0);
                let entry = &mut state.entries[0];
                let spec = QuerySpec::new(&entry.stone, 0.9, &settings);
                entry.status = match name {
                    "Hollow Path" => Status::Failed("trade відповів 503".into()),
                    "Destiny Remnant" => Status::Pending,
                    _ => Status::Done(PriceResult { spec, search_id: "x".into(), total: Some(462), comparables, price, confidence }),
                };
            }
            state.waiting_until = Some(Instant::now() + Duration::from_secs(154));
        }
    }
    if mode == "live" {
        let shared = shared.clone();
        std::thread::spawn(move || run_worker(shared));
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([PANEL_WIDTH, 820.0]).with_decorations(false).with_active(false),
        ..Default::default()
    };
    eframe::run_native("preview", options, Box::new(move |cc| Ok(Box::new(Preview { shared: shared.clone(), app: App::new(shared, &cc.egui_ctx), mode, output, frame: 0 }))))
}
