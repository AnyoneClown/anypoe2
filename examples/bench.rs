//! Measures what the program does most often, without a window, the game or the network:
//! `cargo run --release --example bench`
//!
//! Every line is the median time of one run and how many times it asks for memory. The numbers are
//! only good for comparing two versions on the same computer.

use eframe::egui::{self, pos2, vec2, Rect};
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout as Memory, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use waystone_pricer::{
    app::{Shared, Status},
    item::{self, table, Measure},
    marks::{Area, Container, Grid, Known, Label, Layout, Marks, Stamp, Tab, Tone},
    pictures::set_pictures,
    pricing::{Conditions, Engine},
    settings::{Settings, StashTab, ThemeName},
    trade::{parse_listings, unix_now, Icon, Listing, Market, Rates, SearchResult, TradeError},
    ui::{App, StampPainter},
};

struct Counting;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Memory) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Memory) {
        System.dealloc(pointer, layout)
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Memory, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        System.realloc(pointer, layout, size)
    }
}

#[global_allocator]
static MEMORY: Counting = Counting;

/// Runs it for about a second, but at least five times.
fn measure<R>(name: &str, mut run: impl FnMut() -> R) {
    black_box(run());
    let (start, before) = (Instant::now(), ALLOCATIONS.load(Relaxed));
    let mut times = Vec::with_capacity(1 << 20);
    while times.len() < 5 || (start.elapsed() < Duration::from_millis(900) && times.len() < times.capacity()) {
        let one = Instant::now();
        black_box(run());
        times.push(one.elapsed());
    }
    let allocations = (ALLOCATIONS.load(Relaxed) - before) / times.len() as u64;
    times.sort_unstable();
    println!("{name:<58}{:>12.2} µs{allocations:>10} allocations", times[times.len() / 2].as_secs_f64() * 1e6);
}

/// Sellers who ask for more and more.
struct Fair;

fn listing(i: usize) -> Listing {
    Listing {
        seller: format!("Seller#{i:04}"),
        amount: 10.0 + i as f64,
        currency: if i.is_multiple_of(3) { "chaos" } else { "exalted" }.into(),
        indexed: Some(unix_now() - 60 * i as i64),
        instant: true,
        corrupted: false,
        values: (0..5).map(|p| (Measure::Property(p), 90)).collect(),
    }
}

impl Market for Fair {
    fn leagues(&mut self) -> Result<Vec<String>, TradeError> {
        Ok(vec!["Standard".into()])
    }
    fn search(&mut self, _: &str, _: &Value) -> Result<SearchResult, TradeError> {
        Ok(SearchResult { id: "id".into(), ids: (0..100).map(|n| n.to_string()).collect(), total: 100 })
    }
    fn fetch(&mut self, _: &str, ids: &[String]) -> Result<Vec<Listing>, TradeError> {
        Ok(ids.iter().map(|id| listing(id.parse().unwrap())).collect())
    }
    fn rates(&mut self, _: &str) -> Result<Rates, TradeError> {
        Ok(Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]))
    }
}

fn stone(i: usize) -> String {
    let (rarity, pack, monsters) = (16 + i % 40, 10 + i % 17, 15 + i % 23);
    format!(
        "Item Class: Waystones\nRarity: Rare\nStone Number {i}\nWaystone (Tier {})\n--------\nMonster Level: 79\nRevives Available: 0 (augmented)\nItem Rarity: +{rarity}% (augmented)\nPack Size: +{pack}% (augmented)\nMonster Rarity: +{monsters}% (augmented)\nWaystone Drop Chance: +100% (augmented)\n--------\nItem Level: 81\n--------\n{{ Prefix Modifier \"Puncturing\" (Tier: 1) }}\nMonsters have 18(15-20)% chance to inflict Bleeding on Hit\n{{ Prefix Modifier \"Venomous\" (Tier: 1) }}\nMonsters have 30(27-33)% chance to Poison on Hit\n{{ Suffix Modifier \"of Fatigue\" (Tier: 1) }}\nPlayers have 27(30-25)% less Cooldown Recovery Rate\n--------\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\n",
        11 + i % 6
    )
}

fn tablet(i: usize) -> String {
    let base = table::types()[i % table::types().len()].name();
    format!(
        "Item Class: Tablet\nRarity: Rare\nPlanar Challenge {i}\n{base}\n--------\nItem Level: 81\n--------\n{{ Implicit Modifier }}\nAdds something to a Map\n{} uses remaining\n--------\n{{ Prefix Modifier }}\n{}(5-7)% increased Pack Size in Map\n{{ Prefix Modifier }}\nMap has {}(30-40)% increased Magic Monsters\n{{ Suffix Modifier }}\nMap contains 2 additional Shrines\n",
        1 + i % 10,
        5 + i % 3,
        30 + i % 11
    )
}

/// A list where everything has its price.
fn full(count: usize) -> Arc<Shared> {
    let settings = Settings { league: "Standard".into(), price_marks: true, ..Settings::default() };
    let shared = Shared::new(settings.clone());
    let mut engine = Engine::new(Fair);
    let mut state = shared.lock();
    state.rates = Some(Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]));
    for i in 0..count {
        assert!(state.add(&if i % 3 == 2 { tablet(i) } else { stone(i) }));
        let entry = &mut state.entries[0];
        let result = engine.price(&entry.item, None, &settings).unwrap();
        let conditions = Conditions::new(&entry.item, None, &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
    }
    drop(state);
    shared
}

/// The whole window at once, and then the same after one more price has arrived.
fn draw(name: &str, grid: &Grid, mut stamps: Vec<Stamp>) {
    let Area { width, height, .. } = grid.whole();
    let mut canvas = vec![0; (width * height) as usize];
    measure(&format!("drawing {name}"), || StampPainter::default().draw(&mut canvas, width, &stamps, ThemeName::Ember));
    let mut painter = StampPainter::default();
    let mut price = 100;
    measure(&format!("one new price in {name}"), || {
        price += 1;
        stamps[0].label.amount = price.to_string();
        painter.draw(&mut canvas, width, &stamps, ThemeName::Ember)
    });
}

/// A picture as large as the real ones.
fn orb(name: &str) -> Icon {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 64, 64);
    encoder.set_color(png::ColorType::Rgba);
    let pixels: Vec<u8> = (0..64 * 64).flat_map(|i| [i as u8, (i / 64 * 4) as u8, 90, if i % 64 > 8 { 255 } else { 0 }]).collect();
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    Icon { name: name.into(), png }
}

fn main() {
    let start = Instant::now();
    black_box(table::types());
    println!("{:<58}{:>12.2} µs", "the table of tablets, once", start.elapsed().as_secs_f64() * 1e6);

    let (one_stone, one_tablet) = (stone(1), tablet(2));
    measure("reading a waystone", || item::parse(&one_stone));
    measure("reading a tablet", || item::parse(&one_tablet));
    let settings = Settings { league: "Standard".into(), ..Settings::default() };
    let json = include_str!("../tests/tablet_listings.json");
    let json: Value = serde_json::from_str(json).unwrap();
    measure("listings of 8 tablets from their JSON", || parse_listings(&json));

    // The hourly history of the exchange: many leagues and many things that are not currencies.
    let markets: Vec<Value> = (0..9000)
        .map(|i| {
            let (a, b) = (format!("Metadata/Items/Currency/Currency{}", i % 700), "Metadata/Items/Currency/CurrencyAddModToRare");
            json!({"league": format!("League {}", i % 5), "market_id": format!("{a}|{b}"), "market_pair": [a, b], "volume_traded": {a.clone(): i, b: 7},
                "lowest_stock": {a.clone(): 1, b: 2}, "highest_stock": {a.clone(): 1, b: 2}, "lowest_ratio": {a.clone(): 1, b: 2}})
        })
        .collect();
    let feed = json!({"next_change_id": 1, "markets": markets}).to_string();
    measure(&format!("an hour of the exchange, {:.1} MB", feed.len() as f64 / 1e6), || Rates::parse(&feed, "League 1").unwrap());

    let mut engine = Engine::new(Fair);
    let item = item::parse(&one_stone).unwrap();
    engine.price(&item, None, &settings).unwrap();
    measure("a price from listings that are known already", || engine.price(&item, None, &settings).unwrap());

    for count in [20, 300] {
        let shared = full(count);
        let context = egui::Context::default();
        let mut app = App::new(shared.clone(), &context);
        let mut frame = eframe::Frame::_new_kittest();
        let mut time = 0.0;
        measure(&format!("a frame of the panel, {count} items"), || {
            time += 0.05;
            let screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(460.0, 1080.0)));
            let input = egui::RawInput { screen_rect, time: Some(time), ..Default::default() };
            context.run(input, |context| eframe::App::update(&mut app, context, &mut frame))
        });
        let mut undercut = 0;
        measure(&format!("another undercut, {count} items"), || {
            undercut = (undercut + 1) % 20;
            let mut state = shared.lock();
            let settings = Settings { undercut, ..state.settings.clone() };
            state.apply_settings(settings);
        });

        // What happens 33 times a second during the game.
        let game = Area { left: 0, top: 0, width: 2560, height: 1440 };
        let mut marks = Marks::default();
        let tab = Tab { kind: StashTab::Quad, in_folder: false };
        marks.open_tab(tab);
        for (i, entry) in shared.lock().entries.iter().enumerate() {
            marks.put(Container::Stash, (i as i32 % 24, i as i32 / 24), (0, 0), Known::of(entry));
        }
        measure(&format!("the prices over the stash are still right, {count} items"), || {
            let layout = Layout::of(game, tab);
            let state = shared.lock();
            marks.tidy(&state, Instant::now());
            [Container::Inventory, Container::Stash].map(|c| layout.grid(c).map(|grid| (grid.whole(), marks.stamps(&state, c, grid))))
        });
        let layout = Layout::of(game, tab);
        let grid = layout.grid(Container::Stash).unwrap();
        let mut stamps: Vec<Stamp> = marks.stamps(&shared.lock(), Container::Stash, grid);
        stamps.iter_mut().enumerate().for_each(|(i, stamp)| stamp.label.amount = (i * 7 % 90 + 1).to_string());
        assert_eq!(stamps.len(), count);
        draw(&format!("the prices over the stash, {count} items"), grid, stamps);
    }
    // Large cells: an inventory on a 4K screen.
    let layout = Layout::of(Area { left: 0, top: 0, width: 3840, height: 2160 }, Tab { kind: StashTab::Off, in_folder: false });
    let grid = layout.grid(Container::Inventory).unwrap();
    let stamps: Vec<Stamp> = (0..60)
        .map(|i| Stamp {
            area: grid.place((i % 12, i / 12)),
            label: Label {
                amount: (i * 7 % 90 + 1).to_string(),
                currency: ["exalted", "chaos", "divine"][i as usize % 3].into(),
                tone: Tone::Sure,
            },
            taken: false,
        })
        .collect();
    draw("the prices over a 4K inventory", grid, stamps.clone());
    set_pictures(["exalted", "chaos", "divine"].map(orb).into());
    draw("the same with pictures", grid, stamps);
}
