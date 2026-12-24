//! Measures what the program does most often, and what the player waits for at the start and after a click,
//! without a window, the game or the network:
//! `cargo run --release --example bench`, or only the lines with one of these words: `… --example bench -- frame`
//!
//! Every line is the median time of one run and how many times it asks for memory. The numbers are only good
//! for comparing two versions on the same computer.

mod data;
mod game;
mod gauge;
mod items;
mod panel;

fn main() {
    gauge::measure_once("the table of tablets, once", item::table::types);
    items::run();
    for count in [20, 300] {
        let shared = data::full(count);
        panel::list(&shared, count);
        game::stash(&shared, count);
    }
    game::large_inventory();
    game::currency_tab();
    panel::pages();
    panel::start();
}
