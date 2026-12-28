//! Tablets: their types, uses and modifiers.

use super::table::{self, Named};
use super::text::{without_links, without_ranges, Inside, Line};
use super::worth::{self, Role};
use super::{Class, Group, Item, Limits, Measure, ModLine, Rarity, Rules, Target};
use serde_json::Value;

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

    /// What a tablet on trade is compared by; `None` if it is something else.
    pub(super) fn listed(item: &Value) -> Option<Limits> {
        item["baseType"].as_str().and_then(table::type_named)?;
        let mods = |kind: &str| item[kind].as_array().into_iter().flatten();
        let text = |modifier: &Value| without_links(modifier["description"].as_str().unwrap_or_default());
        let uses = mods("implicitMods").find_map(|m| text(m).lines().find_map(table::uses_in));
        let mut values: Limits = uses.map(|uses| (Measure::Uses, uses)).into_iter().collect();
        for modifier in mods("explicitMods") {
            // `stat.explicit.stat_1210760818`
            let id = modifier["hash"].as_str().and_then(|hash| hash.rsplit_once('_')?.1.parse().ok()).unwrap_or(0);
            if let Some((stat, value)) = table::read_listed(id, &text(modifier)) {
                Measure::Modifier(stat).add_to(&mut values, value);
            }
        }
        Some(values)
    }
}

impl Rules for Tablet {
    fn class(&self) -> Class {
        Class::Tablet
    }

    fn has_own_modifiers(&self) -> bool {
        true
    }

    fn group(&self) -> Group {
        Group::Tablets(self.base.name())
    }

    /// The own name of a rare tablet says nothing, unlike its type.
    fn title(&self) -> Option<&'static str> {
        Some(self.title)
    }

    fn set_unique_name(&mut self, name: &str, _: &str) {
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

    /// A unique tablet always has the same modifiers, and all of them make it what it is.
    fn role(&self, measure: Measure, item: &Item) -> Role {
        match measure.stat() {
            Some(stat) if item.rarity != Rarity::Unique => worth::role(self.base.name(), &item.measures(), stat),
            _ => Role::Key,
        }
    }

    fn read(&mut self, line: &str, rest: &[&str], inside: Inside) -> Line {
        if let Some(uses) = table::uses_in(line).filter(|_| inside != Inside::Modifier) {
            self.uses = Some(uses);
            return Line::Known;
        }
        let text = without_ranges(line);
        // One modifier may take two lines.
        if let Some(next) = rest.first() {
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
            unique: self.unique.map(|unique| unique.name().into()),
            rarity,
            eight_mods: false,
        }
    }
}
