//! The window of the game, what is drawn in it and what lies there, for the tests of every module.

use super::layout::{Area, Container, Grid, Layout, Tab};
use super::Known;
use item::Class;
use settings::StashTab;

pub(super) const FULL_HD: Area = Area { left: 0, top: 0, width: 1920, height: 1080 };

pub(super) fn of(game: Area, kind: StashTab) -> Layout {
    Layout::of(game, Tab::new(kind, false))
}

pub(super) fn layout(game: Area, kind: StashTab, in_folder: bool) -> (Layout, Grid) {
    let layout = Layout::of(game, Tab::new(kind, in_folder));
    (layout, *layout.grid(Container::Stash).unwrap())
}

pub(super) fn waystone(id: u64) -> Known {
    Known { id, class: Class::Waystone, is_distinct: true, is_listed: false, good: None }
}
