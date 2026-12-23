//! Prices waystones and tablets from text files with the same thread as the program, but without its window
//! and the game: `cargo run --example price -- "League name" stone.txt tablet.txt`
//!
//! It asks the real trade site from your own connection, and may have to wait for its limit.

use app::{run_worker, Entry, Shared, Status};
use item::Measure;
use settings::Settings;
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let settings = Settings { league: args.next().expect("the name of the league is missing"), ..Default::default() };
    let shared = Shared::new(settings);
    pictures::read_saved(); // they are loaded only once
    for path in args {
        let text = std::fs::read_to_string(&path).expect("the file cannot be read");
        assert!(shared.lock().add(&text), "{path} is neither a waystone nor a tablet");
    }
    let start = Instant::now();
    let worker = shared.clone();
    spawn(move || run_worker(worker));
    let mut waiting: Vec<u64> = shared.lock().entries.iter().map(|entry| entry.id).collect();
    while !waiting.is_empty() {
        sleep(Duration::from_millis(20));
        let state = shared.lock();
        waiting.retain(|id| {
            let entry = state.find(*id).expect("nobody removes it");
            if !entry.is_queued() {
                println!(
                    "\nafter {:.2} s: {} ({}), modifiers: {:?}",
                    start.elapsed().as_secs_f64(),
                    entry.item.name,
                    entry.item.title(),
                    entry.item.mods
                );
                show(entry);
            }
            entry.is_queued()
        });
    }
}

fn show(entry: &Entry) {
    println!("  {}", list(&entry.item.measures()));
    if let Status::Failed(why) = &entry.status {
        println!("  error: {why}");
    }
    let Some(result) = &entry.result else { return };
    let (estimate, missing) = (&result.estimate, result.spec.missing);
    println!("  limits {} (may lack {missing}), {:?} found, {:?}", list(&result.spec.limits), result.total, estimate.confidence);
    println!("  price {:?}", estimate.price);
    for c in &estimate.comparables {
        let l = &c.listing;
        let sign = match () {
            _ if c.outlier => " bait",
            _ if c.weaker => " weaker",
            _ => "",
        };
        println!("    {:>8.1} ex | {} {} | {}{sign}", c.ex, l.amount, l.currency, list(&l.values));
    }
}

fn list(values: &[(Measure, i32)]) -> String {
    values.iter().map(|(measure, value)| format!("{} {value}", measure.label())).collect::<Vec<_>>().join(", ")
}
