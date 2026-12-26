//! Writes `crates/marks/src/slots.txt`: where everything that is exchanged lies in the special tabs of the stash, such as
//! those of the currency and of the essences. The places come from the game itself, from its tables
//! `data/balance/<name>StashTabLayout.datc64` and `data/balance/BaseItemTypes.datc64`, taken out of its files as they are.
//! Run it again when a new league moves something:
//!
//! `cargo run --example slots_data -- <the folder with these tables>`

use item::good;
use std::path::Path;

/// The name of a tab, and where its table has the item, the left edge, the upper one, the side of a cell, the columns and
/// the rows, in bytes from the start of a row.
const TABS: [(&str, [usize; 6]); 9] = [
    ("Currency", [8, 24, 28, 49, 36, 40]),
    ("Essence", [8, 24, 28, 45, 36, 40]),
    ("Socketable", [8, 24, 28, 45, 36, 40]),
    ("Ritual", [8, 24, 28, 45, 36, 40]),
    ("Breach", [8, 24, 28, 32, 44, 48]),
    ("Delirium", [8, 24, 28, 44, 36, 40]),
    ("Expedition", [8, 24, 28, 32, 45, 49]),
    ("Abyss", [8, 24, 28, 32, 61, 65]),
    ("Fragment", [37, 8, 12, 29, 20, 24]),
];
/// What separates the rows from the texts.
const MIDDLE: [u8; 8] = [0xbb; 8];

struct Table {
    rows: Vec<Vec<u8>>,
    texts: Vec<u8>,
}

fn number<const N: usize>(row: &[u8], at: usize) -> [u8; N] {
    row[at..at + N].try_into().unwrap()
}

impl Table {
    fn read(folder: &Path, name: &str) -> Self {
        let path = folder.join(format!("{name}.datc64"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let count = u32::from_le_bytes(number(&bytes, 0)) as usize;
        let middle = bytes.windows(8).position(|part| part == MIDDLE).expect("the table has no texts");
        let rows = bytes[4..middle].chunks_exact((middle - 4) / count).map(<[u8]>::to_vec).collect();
        Self { rows, texts: bytes[middle..].to_vec() }
    }

    /// The text that a row begins with.
    fn name(&self, row: &[u8]) -> String {
        let start = u64::from_le_bytes(number(row, 0)) as usize;
        let (letters, _) = self.texts[start..].as_chunks();
        let letters = letters.iter().map(|two| u16::from_le_bytes(*two));
        String::from_utf16(&letters.take_while(|letter| *letter != 0).collect::<Vec<_>>()).unwrap()
    }
}

fn main() {
    let folder = std::env::args().nth(1).expect("the folder is missing");
    let folder = Path::new(&folder);
    let bases = Table::read(folder, "BaseItemTypes");
    let mut out = String::from(
        "# Written by examples/slots_data.rs from the tables of the game.\n\
         # The tab, then the left edge, the upper one, the width and the height of a cell in units of the layout, from the\n\
         # corner where the content of a tab begins, and what lies there: its name on trade, or * for anything.\n",
    );
    let mut count = 0;
    for (tab, places) in TABS {
        let table = Table::read(folder, &format!("{tab}StashTabLayout"));
        for row in &table.rows {
            let base = u64::from_le_bytes(number(row, places[0])) as usize;
            let what = match bases.rows.get(base) {
                Some(base) => good::place_of(&bases.name(base)).map(|place| good::all()[place].trade),
                None => table.name(row).starts_with("Generic").then_some("*"),
            };
            let Some(what) = what else { continue };
            let [left, top, side, columns, rows] = [1, 2, 3, 4, 5].map(|i| i32::from_le_bytes(number(row, places[i])));
            let (width, height) = (columns * side, rows * side);
            let is_inside = left >= 0 && top >= 0 && left + width <= 940 && top + height <= 1110;
            assert!(is_inside && (50..=80).contains(&side), "the columns of {tab} are others now: {what} {left} {top} {side}");
            out += &format!("{tab}\t{left}\t{top}\t{width}\t{height}\t{what}\n");
            count += 1;
        }
    }
    std::fs::write("crates/marks/src/slots.txt", &out).unwrap();
    println!("{count} cells, {} KB", out.len() / 1024);
}
