//! What is priced: waystones, tablets, what is worn, everything that is exchanged, and the few things sold only on trade.
//!
//! What differs from one kind of items to another is behind `Rules`. A new kind is a struct with its
//! rules, one more variant of [`Kind`] and of [`Class`], a line in `Kind::recognise` and one in
//! [`listed`]. The compiler then points at what has to be drawn for it and at its tab of the stash, but
//! not at:
//!
//! - its place in `Class::WITH_TAB`, if it has a tab of its own in the stash;
//! - what a search asks for, if there is a new [`Measure`]: `to_json` in `query.rs` of `pricing`;
//! - the texts and hints of `ui`, of `input/copy.rs` in `win` and of `command.rs` in `settings`, that name
//!   both kinds.

mod copied;
pub mod gear;
pub mod good;
mod measure;
mod parser;
pub mod piece;
pub mod table;
mod tablet;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod text;
mod waystone;
mod worth;

pub use copied::copied;
pub use gear::Gear;
pub use good::Good;
pub use measure::{Limits, Measure};
pub use parser::parse;
pub use piece::Piece;
pub use tablet::Tablet;
pub use waystone::{PropDef, Values, Waystone, PROPS, PROP_COUNT};
pub use worth::Role;

use serde_json::Value;
use std::borrow::Cow;
use text::{mod_template, Inside, Line};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
    /// What the game writes instead of a rarity on everything that is exchanged.
    Currency,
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
    Good(Good),
    Gear(Box<Gear>),
    Piece(Piece),
}

/// The kinds without anything that belongs to one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Waystone,
    Tablet,
    Good,
    /// What is worn or held. The player chooses what a similar one must have.
    Gear,
    /// The keys of some bosses and trials, wombgifts and the like: they are sold only on trade.
    Piece,
}

impl Class {
    /// Those the player keeps in a tab of the stash that the program is told about.
    pub const WITH_TAB: [Self; 2] = [Self::Waystone, Self::Tablet];

    /// The word for one of them.
    pub fn noun(self) -> &'static str {
        match self {
            Self::Waystone => "waystone",
            Self::Tablet => "tablet",
            Self::Good => "currency item",
            Self::Gear | Self::Piece => "item",
        }
    }
}

/// What every kind of items has to tell about itself.
trait Rules {
    fn class(&self) -> Class;
    /// Such items are compared by the modifiers themselves, not by the properties these give. There are
    /// so many modifiers that hardly any two items are alike.
    fn has_own_modifiers(&self) -> bool {
        false
    }
    /// Its place in the sorted list.
    fn group(&self) -> Group;
    /// The name of the type in the language of the client, if it says more than the name of the item.
    fn title(&self) -> Option<&'static str> {
        None
    }
    /// The own name of a unique item, and the line with its type.
    fn set_unique_name(&mut self, _name: &str, _line: &str) {}
    /// Everything the item can be compared by, always in the same order.
    fn measures(&self, mod_lines: &[ModLine]) -> Limits;
    /// What one of those values means for the price.
    fn role(&self, _: Measure, _: &Item) -> Role {
        Role::Key
    }
    /// The header of the modifier whose lines come next.
    fn header(&mut self, _: &str) {}
    /// Reads a line of the copied text. `rest` are the lines after it in the same section.
    fn read(&mut self, line: &str, rest: &[&str], inside: Inside) -> Line;
    /// Where trade keeps such items.
    fn target(&self, item: &Item) -> Target;
}

impl Kind {
    /// What the line with the type of the item says.
    fn recognise(line: &str) -> Option<Self> {
        let tablet = || Tablet::recognise(line).map(Self::Tablet);
        let piece = || Piece::recognise(line).map(Self::Piece);
        let good = || Good::recognise(line).map(Self::Good);
        Waystone::recognise(line).map(Self::Waystone).or_else(tablet).or_else(good).or_else(piece)
    }

    fn rules(&self) -> &dyn Rules {
        match self {
            Self::Waystone(stone) => stone,
            Self::Tablet(tablet) => tablet,
            Self::Good(good) => good,
            Self::Gear(gear) => &**gear,
            Self::Piece(piece) => piece,
        }
    }

    fn rules_mut(&mut self) -> &mut dyn Rules {
        match self {
            Self::Waystone(stone) => stone,
            Self::Tablet(tablet) => tablet,
            Self::Good(good) => good,
            Self::Gear(gear) => &mut **gear,
            Self::Piece(piece) => piece,
        }
    }
}

/// What an item found on trade can be compared by.
pub fn listed(item: &Value) -> Limits {
    if let Some(tablet) = Tablet::listed(item) {
        return tablet;
    }
    if let Some(piece) = Piece::listed(item) {
        return piece;
    }
    if is_gear(item) {
        Gear::listed(item)
    } else {
        Waystone::listed(item)
    }
}

/// What to look at on something to wear or to hold that was found on trade. Others have nothing here.
pub fn look_of(item: &Value) -> Option<gear::Look> {
    is_gear(item).then(|| gear::Look::of(item))
}

/// It is nothing else that is searched for.
fn is_gear(item: &Value) -> bool {
    let base = item["baseType"].as_str().or(item["typeLine"].as_str());
    base.is_some_and(|base| Waystone::recognise(base).is_none() && table::type_named(base).is_none() && !piece::is_piece(base))
}

/// How trade tells the items of one kind from all others. The names are English, because trade knows
/// only those.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub category: &'static str,
    pub tier: Option<i32>,
    pub base: Option<&'static str>,
    /// The own name of a unique item. One that is too new for the program is asked for as the game writes it.
    pub unique: Option<Cow<'static, str>>,
    /// Empty when the name says it already.
    pub rarity: &'static str,
    /// It has 8 modifiers or more. Such items are worth more than their numbers say.
    pub eight_mods: bool,
}

/// The parts of the sorted list, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Waystones,
    /// The English name of the type.
    Tablets(&'static str),
    Goods,
    /// The English name of the class.
    Gear(&'static str),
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
            _ => None,
        }
    }

    pub fn tablet(&self) -> Option<&Tablet> {
        match &self.kind {
            Kind::Tablet(tablet) => Some(tablet),
            _ => None,
        }
    }

    pub fn good(&self) -> Option<&Good> {
        match &self.kind {
            Kind::Good(good) => Some(good),
            _ => None,
        }
    }

    /// What its picture is called, if that has to be loaded for it: a name of trade, or a path in the files of the game.
    pub fn picture(&self) -> Option<&'static str> {
        match &self.kind {
            Kind::Good(good) => Some(good.what().trade),
            Kind::Gear(gear) => gear.picture,
            Kind::Piece(piece) => Some(piece.what.picture).filter(|picture| !picture.is_empty()),
            Kind::Waystone(_) | Kind::Tablet(_) => None,
        }
    }

    /// How many of the same thing lie in the stack.
    pub fn count(&self) -> u32 {
        match &self.kind {
            Kind::Good(good) => good.count,
            Kind::Piece(piece) => piece.count,
            _ => 1,
        }
    }

    pub fn piece(&self) -> Option<&Piece> {
        match &self.kind {
            Kind::Piece(piece) => Some(piece),
            _ => None,
        }
    }

    pub fn gear(&self) -> Option<&Gear> {
        match &self.kind {
            Kind::Gear(gear) => Some(gear),
            _ => None,
        }
    }

    pub fn class(&self) -> Class {
        self.kind.rules().class()
    }

    pub fn noun(&self) -> &'static str {
        self.class().noun()
    }

    /// Its modifiers take part in the search one by one, and there are few items like it.
    pub fn has_own_modifiers(&self) -> bool {
        self.kind.rules().has_own_modifiers()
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

    /// What one of `measures` means for the price.
    pub fn role(&self, measure: Measure) -> Role {
        self.kind.rules().role(measure, self)
    }

    /// Whether both may be the same thing. The game writes in the language of its client and trade in English, so only
    /// what does not depend on the words is compared.
    pub fn is_like(&self, other: &Self) -> bool {
        let plate = |item: &Self| {
            let Target { category, tier, base, unique, .. } = item.target();
            (category, tier, base, unique, item.rarity, item.corrupted, item.unidentified)
        };
        plate(self) == plate(other) && self.measures() == other.measures()
    }

    pub fn target(&self) -> Target {
        self.kind.rules().target(self)
    }
}
