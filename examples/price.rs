//! Prices waystones from text files, without the window and the game:
//! `cargo run --example price -- "League name" stone1.txt stone2.txt`

use std::thread::sleep;
use std::time::Instant;
use waystone_pricer::pricing::Engine;
use waystone_pricer::trade::{TradeClient, TradeError};
use waystone_pricer::{parser, settings::Settings};

fn main() {
    let mut args = std::env::args().skip(1);
    let settings = Settings { league: args.next().expect("the name of the league is missing"), ..Default::default() };
    let mut engine = Engine::new(TradeClient::default());
    for path in args {
        let stone = parser::parse(&std::fs::read_to_string(&path).expect("the file cannot be read")).expect("this is not a waystone");
        let start = Instant::now();
        println!("\n{} T{} {:?}, modifiers: {:?}", stone.name, stone.tier, stone.values, stone.mods);
        let result = loop {
            match engine.price(&stone, None, &settings) {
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
                println!("  limits {:?} (8+ modifiers: {}), {:?} found, {:?}", r.spec.mins, r.spec.eight_mods, r.total, e.confidence);
                println!("  price {:?} in {:.1} s", e.price, start.elapsed().as_secs_f64());
                for c in &e.comparables {
                    let l = &c.listing;
                    println!(
                        "    {:>8.1} ex | {} {} | {:?}{}",
                        c.ex,
                        l.amount,
                        l.currency,
                        l.values,
                        match () {
                            _ if c.outlier => " bait",
                            _ if c.weaker => " weaker",
                            _ => "",
                        }
                    );
                }
            }
        }
    }
}
