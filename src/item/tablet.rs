//! Tablets: their types, uses and modifiers.

use super::table::{self, Named};
use super::text::{without_ranges, Inside, Line};
use super::{Group, Item, Limits, Measure, ModLine, Rarity, Rules, Target};

#[derive(Clone, Debug, PartialEq)]
pub struct Tablet {
    pub base: &'static Named,
    /// The name of the type in the language of the client.
    pub title: &'static str,
    /// `None` also for a unique tablet that is not identified or not known.
    pub unique: Option<&'static Named>,
    /// How many maps it is still good for.
    pub uses: Option<i32>,
}

impl Tablet {
    /// Recognises the line with the type.
    pub(super) fn recognise(line: &str) -> Option<Self> {
        let (base, title) = table::type_in(line)?;
        Some(Self { base, title, unique: None, uses: None })
    }
}

impl Rules for Tablet {
    fn noun(&self) -> &'static str {
        "tablet"
    }

    fn group(&self) -> Group {
        Group::Tablets(self.base.name())
    }

    /// The own name of a rare tablet says nothing, unlike its type.
    fn title(&self) -> Option<&'static str> {
        Some(self.title)
    }

    fn set_unique_name(&mut self, name: &str) {
        self.unique = table::unique(name);
    }

    fn measures(&self, mod_lines: &[ModLine]) -> Limits {
        let mut measures = Limits::with_capacity(mod_lines.len() + 1);
        measures.extend(self.uses.map(|uses| (Measure::Uses, uses)));
        for (stat, value) in mod_lines.iter().filter_map(|line| line.stat) {
            Measure::Modifier(stat).add_to(&mut measures, value);
        }
        measures
    }

    fn read(&mut self, line: &str, next: Option<&str>, inside: Inside) -> Line {
        if let Some(uses) = table::uses_in(line).filter(|_| inside != Inside::Modifier) {
            self.uses = Some(uses);
            return Line::Known;
        }
        let text = without_ranges(line);
        // One modifier may take two lines.
        if let Some(next) = next {
            let text = format!("{text}\n{}", without_ranges(next));
            if let Some(stat) = table::read(&text) {
                return Line::Modifier { text, stat: Some(stat), lines: 2 };
            }
        }
        // Without the headers a modifier can still be recognised by its text.
        let stat = table::read(&text);
        if inside == Inside::Modifier || stat.is_some() {
            Line::Modifier { text, stat, lines: 1 }
        } else {
            Line::Unknown
        }
    }

    fn target(&self, item: &Item) -> Target {
        let rarity = match item.rarity {
            Rarity::Normal => "normal",
            Rarity::Unique => "unique",
            // Nobody knows yet what a tablet will be, but a rare one gets more modifiers.
            Rarity::Magic if item.unidentified => "magic",
            Rarity::Rare if item.unidentified => "rare",
            _ => "nonunique",
        };
        Target {
            category: "map.tablet",
            tier: None,
            base: Some(self.base.name()),
            unique: self.unique.map(|u| u.name()),
            rarity,
            eight_mods: false,
        }
    }
}
