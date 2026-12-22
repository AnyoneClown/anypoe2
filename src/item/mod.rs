//! What is priced: waystones and tablets.
//!
//! What differs from one kind of items to another is behind [`Rules`]. A new kind is a struct with its
//! rules, one more variant of [`Kind`] and a line in `Kind::recognise`. The compiler then points at most
//! of what has to be drawn for it, but not at the rest of what knows only these two kinds:
//!
//! - how its listings are read: `values_of` in `trade/listings.rs`;
//! - what a search asks for, if there is a new [`Measure`]: `to_json` in `pricing/query.rs`;
//! - how many listings are enough: `Engine::price` in `pricing/engine.rs`;
//! - which tab of the stash it lies in: `is_tablet` in `marks`, and the settings of the tabs;
//! - the texts and hints of `ui` and `win/input.rs`.

mod measure;
mod parser;
pub mod table;
mod tablet;
mod text;
mod waystone;

pub use measure::{Limits, Measure};
pub use parser::parse;
pub use tablet::Tablet;
pub use text::first_int;
pub use waystone::{PropDef, Values, Waystone, PROPS, PROP_COUNT};

use text::{mod_template, Inside, Line};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
}

/// Something to put a price on.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The copied text without the price note: the same item stays the same after it is listed.
    pub identity: String,
    pub name: String,
    pub rarity: Rarity,
    pub corrupted: bool,
    pub unidentified: bool,
    /// `None` when the game did not copy modifier headers, so they cannot be counted exactly.
    pub mods: Option<u32>,
    pub mod_lines: Vec<ModLine>,
    /// The price the item is already listed for, e.g. `~b/o 3 exalted`.
    pub note: Option<String>,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Waystone(Waystone),
    Tablet(Tablet),
}

/// What every kind of items has to tell about itself.
trait Rules {
    /// The word for one of them.
    fn noun(&self) -> &'static str;
    /// Its place in the filter of the list.
    fn group(&self) -> Group;
    /// The name of the type in the language of the client, if it says more than the name of the item.
    fn title(&self) -> Option<&'static str> {
        None
    }
    /// The own name of a unique item.
    fn set_unique_name(&mut self, _: &str) {}
    /// Everything the item can be compared by, always in the same order.
    fn measures(&self, mod_lines: &[ModLine]) -> Limits;
    /// Reads a line of the copied text. `next` is the line after it, if they are in one section.
    fn read(&mut self, line: &str, next: Option<&str>, inside: Inside) -> Line;
    /// Where trade keeps such items.
    fn target(&self, item: &Item) -> Target;
}

impl Kind {
    /// What the line with the type of the item says.
    fn recognise(line: &str) -> Option<Self> {
        Waystone::recognise(line).map(Self::Waystone).or_else(|| Tablet::recognise(line).map(Self::Tablet))
    }

    fn rules(&self) -> &dyn Rules {
        match self {
            Self::Waystone(stone) => stone,
            Self::Tablet(tablet) => tablet,
        }
    }

    fn rules_mut(&mut self) -> &mut dyn Rules {
        match self {
            Self::Waystone(stone) => stone,
            Self::Tablet(tablet) => tablet,
        }
    }
}

/// How trade tells the items of one kind from all others. The names are English, because trade knows
/// only those.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub category: &'static str,
    pub tier: Option<i32>,
    pub base: Option<&'static str>,
    pub unique: Option<&'static str>,
    pub rarity: &'static str,
    /// It has 8 modifiers or more. Such items are worth more than their numbers say.
    pub eight_mods: bool,
}

/// What the list can be narrowed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Waystones,
    /// The English name of the type.
    Tablets(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModLine {
    /// Without the roll range: `Monsters have 18% chance to Poison on Hit`.
    pub text: String,
    /// The same for any roll: `Monsters have #% chance to Poison on Hit`.
    pub template: String,
    /// What it is on trade: the index in `table::stats` and the value. Only for tablets.
    pub stat: Option<(usize, i32)>,
}

impl ModLine {
    fn new(text: String, stat: Option<(usize, i32)>) -> Self {
        Self { template: mod_template(&text), text, stat }
    }
}

impl Item {
    pub fn waystone(&self) -> Option<&Waystone> {
        match &self.kind {
            Kind::Waystone(stone) => Some(stone),
            Kind::Tablet(_) => None,
        }
    }

    pub fn tablet(&self) -> Option<&Tablet> {
        match &self.kind {
            Kind::Waystone(_) => None,
            Kind::Tablet(tablet) => Some(tablet),
        }
    }

    pub fn noun(&self) -> &'static str {
        self.kind.rules().noun()
    }

    pub fn group(&self) -> Group {
        self.kind.rules().group()
    }

    /// What the list shows.
    pub fn title(&self) -> &str {
        self.kind.rules().title().filter(|_| self.rarity != Rarity::Unique).unwrap_or(&self.name)
    }

    /// Everything the item can be compared by, always in the same order.
    pub fn measures(&self) -> Limits {
        self.kind.rules().measures(&self.mod_lines)
    }

    pub fn target(&self) -> Target {
        self.kind.rules().target(self)
    }
}
