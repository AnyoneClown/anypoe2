//! Tells the shop of the merchant from the stash. They open in the same place, and the program does
//! not look at the screen, so it concludes this from what was copied there and where the cursor was.
//!
//! No single item is a proof: one that was taken back from the shop may still have its price, and one
//! in the shop may have none yet. But the cells of the two are not in the same places, and players
//! point at the middle of an item. Everything here is a logarithm of how many times likelier the shop
//! is than the stash, so what several items tell is simply added up. The numbers were chosen by
//! trying them on random items and an imprecise aim.

use super::layout::Spot;
use super::Known;

/// Items with a price are likelier to be in the shop. But where there is one in the stash, there are
/// more of them, so every next one tells less: this is multiplied by the logarithm of their number.
const LISTED: f32 = 1.0;
/// An item without a price is hardly ever in the shop.
const UNLISTED: f32 = -3.0;
/// How much the distance from the middle of a cell matters: most players miss it by less than a fifth
/// of the cell.
const AIM: f32 = 15.0;
/// There is no cell in one of the two.
const CERTAIN: f32 = 100.0;
/// The window has seldom changed without a key or a click that tells about it.
const UNNOTICED: f32 = 4.0;

/// Something that was copied in the stash or in the shop.
#[derive(Clone, Copy, Debug)]
pub(super) struct Copied {
    pub spot: Spot,
    pub item: Known,
    /// What the place of the cursor tells.
    aim: f32,
}

impl Copied {
    /// `shop` and `stash` tell how far the spot is from the middle of a cell there, see
    /// [`Grid::miss`](super::Grid); `None` when there is no cell. Somebody who goes over the items with the hotkey
    /// held points at the middle of none, so that distance tells nothing unless the item `is_aimed` at.
    pub fn new(spot: Spot, item: Known, shop: Option<f32>, stash: Option<f32>, is_aimed: bool) -> Self {
        let aim = match (shop, stash) {
            (Some(_), Some(_)) if !is_aimed => 0.0,
            (Some(shop), Some(stash)) => (stash - shop) * AIM,
            (Some(_), None) => CERTAIN,
            _ => -CERTAIN,
        };
        Self { spot, item, aim }
    }

    pub fn is_for_shop(&self) -> bool {
        let mut evidence = Evidence::default();
        evidence.add(self);
        evidence.for_shop() > 0.0
    }
}

/// What several items tell together.
#[derive(Default)]
struct Evidence {
    aim: f32,
    listed: u16,
    unlisted: u16,
}

impl Evidence {
    fn add(&mut self, copied: &Copied) {
        self.aim += copied.aim;
        *if copied.item.is_listed { &mut self.listed } else { &mut self.unlisted } += 1;
    }

    fn for_shop(&self) -> f32 {
        self.aim + LISTED * f32::from(self.listed + 1).ln() + UNLISTED * f32::from(self.unlisted)
    }
}

/// What was copied since the last key or click that could change what is open.
#[derive(Debug, Default)]
pub(super) struct Trail(Vec<Copied>);

impl Trail {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The same item under the same cursor tells nothing new.
    pub fn push(&mut self, copied: Copied) {
        self.0.retain(|c| (c.item.id, c.spot) != (copied.item.id, copied.spot));
        self.0.push(copied);
    }

    /// Those of the items that lie in the other window after all: either all of them, or the last ones
    /// if it has changed unnoticed. Only they are remembered then.
    pub fn misjudged(&mut self, in_shop: bool) -> Option<&[Copied]> {
        let mut evidence = Evidence::default();
        let mut best = (0.0, None);
        for (i, copied) in self.0.iter().enumerate().rev() {
            evidence.add(copied);
            let against = if in_shop { -evidence.for_shop() } else { evidence.for_shop() };
            let total = if i > 0 { against - UNNOTICED } else { against };
            if total > best.0 {
                best = (total, Some(i));
            }
        }
        self.0.drain(..best.1?);
        Some(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FULL_HD;
    use item::Class;

    /// Items with these prices and aims.
    fn trail(items: &[(bool, f32)]) -> Trail {
        let item = |is_listed| Known { id: 0, class: Class::Waystone, is_distinct: true, is_listed, good: None };
        let spot = Spot { point: (0, 0), game: FULL_HD };
        Trail(items.iter().map(|(is_listed, aim)| Copied { spot, item: item(*is_listed), aim: *aim }).collect())
    }

    #[test]
    fn later_items_correct_the_first_ones() {
        let misjudged = |items: &[(bool, f32)], in_shop| trail(items).misjudged(in_shop).map(<[Copied]>::len);
        assert_eq!(misjudged(&[], true), None);
        assert_eq!(misjudged(&[(true, 0.0), (true, 1.0)], true), None);
        // All of them were in the stash.
        assert_eq!(misjudged(&[(true, 0.0), (false, 0.0)], true), Some(2));
        assert_eq!(misjudged(&[(true, 0.0), (true, -2.0)], true), Some(2));
        // The shop was open at first. One doubtful item does not tell that it is not any more.
        assert_eq!(misjudged(&[(true, 4.0), (true, 4.0), (false, 0.5)], true), None);
        assert_eq!(misjudged(&[(true, 4.0), (true, 4.0), (false, 0.5), (false, 0.5)], true), Some(2));
        assert_eq!(misjudged(&[(true, 4.0), (true, 4.0), (true, -CERTAIN)], true), Some(1));
        // The same the other way round.
        assert_eq!(misjudged(&[(false, 0.0), (true, 1.0)], false), None);
        assert_eq!(misjudged(&[(false, 0.0), (true, CERTAIN)], false), Some(2));
        assert_eq!(misjudged(&[(false, 0.0), (false, 0.0), (true, CERTAIN)], false), Some(1));
    }
}
