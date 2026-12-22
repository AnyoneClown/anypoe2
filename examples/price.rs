//! Оцінює waystones із текстових файлів без вікна й гри:
//! `cargo run --example price -- "Назва ліги" камінь1.txt камінь2.txt`

use std::time::{Duration, Instant};
use waystone_pricer::{parser, pricing::Engine, settings::Settings, trade::Waiter};

struct Console;
impl Waiter for Console {
    fn waiting(&self, left: Option<Duration>) {
        if let Some(left) = left {
            eprint!("\rчекаю ліміт: {:.0} с   ", left.as_secs_f64());
        }
    }
    fn cancelled(&self) -> bool {
        false
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let settings = Settings { league: args.next().expect("потрібна назва ліги"), ..Default::default() };
    let mut engine = Engine::default();
    for path in args {
        let stone = parser::parse(&std::fs::read_to_string(&path).expect("файл не читається")).expect("це не waystone");
        let start = Instant::now();
        println!("\n{} T{} {:?} модів {:?}", stone.name, stone.tier, stone.values, stone.mods);
        match engine.price(&stone, &settings, &Console) {
            Err(e) => println!("  помилка: {e:?}"),
            Ok(r) => {
                println!("  умови {:?} (8+ модів: {}), усього {:?}, {:?}", r.spec.mins, r.spec.eight_mods, r.total, r.confidence);
                println!("  ціна {:?} за {:.1} с", r.price, start.elapsed().as_secs_f64());
                for c in &r.comparables {
                    println!("    {:>8.1} ex | {} {} | {:?}{}", c.ex, c.listing.amount, c.listing.currency, c.listing.values, if c.outlier { " приманка" } else { "" });
                }
            }
        }
    }
}
