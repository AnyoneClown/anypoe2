//! Prices Path of Exile 2 waystones and tablets from similar trade listings.
//!
//! The modules, from the ones that depend on nothing to the ones that depend on everything:
//!
//! - `item`: what is copied from the game, and the rules of every kind of item;
//! - `retry`: the pauses after failed requests;
//! - `net`: the addresses requests are sent from, and their limits;
//! - `trade`: listings, rates and pictures from the trade site, behind the `Market` trait;
//! - `pictures`: those of the currencies and tablets, for the panel and for the prices over the cells;
//! - `settings`, `hotkey`: what the player has chosen;
//! - `pricing`: an item becomes a search, and its listings a price;
//! - `app`: the list of items and the thread that prices them;
//! - `marks`: which price is shown over which cell of the game;
//! - `ui`: the panel; `win`: everything that needs Windows.

pub mod app;
pub mod hotkey;
pub mod item;
pub mod marks;
pub mod net;
pub mod pictures;
pub mod pricing;
pub mod retry;
pub mod settings;
pub mod trade;
pub mod ui;
pub mod win;
