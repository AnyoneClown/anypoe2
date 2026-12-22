//! Prices waystones and tablets from text files, without the window and the game:
//! `cargo run --example price -- "League name" stone.txt tablet.txt`

use std::thread::sleep;
use std::time::Instant;
use waystone_pricer::item::{self, Measure};
use waystone_pricer::pricing::Engine;
use waystone_pricer::settings::Settings;
use waystone_pricer::trade::{TradeClient, TradeError};

fn list(values: &[(Measure, i32)]) -> String {
    values.iter().map(|(measure, value)| format!("{} {value}", measure.label())).collect::<Vec<_>>().join(", ")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let settings = Settings { league: args.next().expect("the name of the league is missing"), ..Default::default() };
    let mut engine = Engine::new(TradeClient::default());
    for path in args {
        let text = std::fs::read_to_string(&path).expect("the file cannot be read");
        let item = item::parse(&text).expect("this is neither a waystone nor a tablet");
        let start = Instant::now();
        println!("\n{} ({}), modifiers: {:?}", item.name, item.title(), item.mods);
        println!("  {}", list(&item.measures()));
        let result = loop {
            match engine.price(&item, None, &settings) {
                Err(stop) => match stop.error {
                    TradeError::Limited(until) => {
                        let time = until.saturating_duration_since(Instant::now());
                        println!("  waiting {:.0} s for the trade limit", time.as_secs_f64());
                        sleep(time);
                    }
                    error => break Err(error),
                },
                Ok(result) => break Ok(result),
            }
        };
        match result {
            Err(error) => println!("  error: {error:?}"),
            Ok(r) => {
                let e = &r.estimate;
                let missing = r.spec.missing;
                println!("  limits {} (may lack {missing}), {:?} found, {:?}", list(&r.spec.limits), r.total, e.confidence);
                println!("  price {:?} in {:.1} s", e.price, start.elapsed().as_secs_f64());
                for c in &e.comparables {
                    let l = &c.listing;
                    let sign = match () {
                        _ if c.outlier => " bait",
                        _ if c.weaker => " weaker",
                        _ => "",
                    };
                    println!("    {:>8.1} ex | {} {} | {}{sign}", c.ex, l.amount, l.currency, list(&l.values));
                }
            }
        }
    }
}
