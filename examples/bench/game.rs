//! The prices over the inventory and the stash.

use super::data::orb;
use super::gauge::measure;
use app::{Shared, State};
use marks::{Area, Container, Grid, Item, Known, Label, Layout, Marks, Stamp, Tab, Tabs, Tone};
use paint::{draw_loose, StampPainter};
use pictures::set_pictures;
use settings::{StashTab, ThemeName};
use std::time::Instant;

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

/// What happens in the game after every change of the list or of the marks.
pub fn stash(shared: &Shared, count: usize) {
    let game = Area { left: 0, top: 0, width: 2560, height: 1440 };
    let mut marks = Marks::default();
    let tab = Tab::new(StashTab::Quad, false);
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

/// Large cells: an inventory on a 4K screen.
pub fn large_inventory() {
    let layout = Layout::of(Area { left: 0, top: 0, width: 3840, height: 2160 }, Tab::new(StashTab::Off, false));
    let grid = layout.grid(Container::Inventory).unwrap();
    let stamps: Vec<Stamp> = (0..60)
        .map(|i| Stamp {
            area: grid.place((i % 12, i / 12)),
            label: Label {
                amount: (i * 7 % 90 + 1).to_string(),
                currency: ["exalted", "chaos", "divine"][i as usize % 3].into(),
                tone: Tone::Sure,
                ..Label::default()
            },
            taken: false,
        })
        .collect();
    draw("the prices over a 4K inventory", grid, stamps.clone());
    set_pictures(["exalted", "chaos", "divine"].map(orb).into());
    draw("the same with pictures", grid, stamps);
}

/// The tab of the currency on a 4K screen, where the prices hang on plates and are drawn anew every time.
pub fn currency_tab() {
    set_pictures(vec![orb("divine")]);
    let game = Area { left: 0, top: 0, width: 3840, height: 2160 };
    let (mut state, mut marks) = (State::default(), Marks::default());
    for (i, name) in (0..).zip(["Chaos Orb", "Divine Orb", "Exalted Orb", "Regal Orb", "Vaal Orb", "Orb of Chance"]) {
        assert!(state.add(&format!("Item Class: Stackable Currency\nRarity: Currency\n{name}\n--------\nStack Size: 7/20\n")));
        let point = (250 + i * 170, 400 + i * 7 % 5 * 230);
        // A price hangs only where the cell is not known.
        marks.answer_at(game, &Tabs::default(), point, Item::Known(Known { good: None, ..Known::of(&state.entries[0]) }));
        if i == 0 || i == 5 {
            let (area, mut stamps) = marks.loose_stamps(&state, game);
            for (stamp, amount) in stamps.iter_mut().zip(12..) {
                stamp.label = Label { amount: amount.to_string(), currency: "divine".into(), tone: Tone::Sure, ..Label::default() };
            }
            let mut canvas = vec![0; (area.width * area.height) as usize];
            measure(&format!("the prices over the tab of the currency, stacks: {}", stamps.len()), || {
                draw_loose(&mut canvas, area.width, &stamps, ThemeName::Ember)
            });
        }
    }
}
