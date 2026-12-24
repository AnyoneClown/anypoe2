//! What the player has for sale: how each price compares with similar listings, and what has been sold.
//!
//! Trade tells nobody what was sold. But what was for sale at one check and is not there at the next one has been
//! sold or taken off, so two checks tell almost the same.

use super::entry::Entry;
use item::Item;
use pricing::Confidence;
use std::collections::HashSet;
use std::time::Duration;
use trade::{unix_now, Offer, Rates};

/// A listing this much cheaper than the suggested price gives something away, and this much dearer waits in vain.
const TOO_CHEAP: f64 = 0.7;
const TOO_DEAR: f64 = 1.4;
/// What has a good price is usually sold sooner than this, in seconds.
const LONG: i64 = 3 * 86_400;
/// How many sales are remembered.
const MOST_SALES: usize = 500;

/// One thing for sale. Its entry is priced like those in the list, after all of them.
pub struct Ware {
    pub offer: Offer,
    pub entry: Entry,
}

/// Something that is not for sale any more.
#[derive(Clone, Debug, PartialEq)]
pub struct Sale {
    pub item: Item,
    pub offer: Offer,
    pub league: String,
    /// Its price in Exalted Orbs on that day.
    pub ex: Option<f64>,
    /// It was seen for the last time at the first of these moments, and it was gone at the second one, in Unix time.
    pub between: (i64, i64),
}

/// What the player should know about the price of a ware.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// The suggested price is not known, or it is only a guess.
    Unknown,
    Cheap,
    Dear,
    /// The price is right, and nobody has bought it for so many days.
    Unsold(i64),
    Fine,
}

/// How far a check of the shop is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Check {
    #[default]
    Idle,
    /// The player has asked for it.
    Wanted,
    Running,
    Failed(String),
}

/// A finished check.
pub(super) struct Found {
    pub(super) offers: Vec<Offer>,
    /// So many more could not be looked at.
    pub(super) more: u64,
    /// Those of the known wares that are not among them any more.
    pub(super) gone: Vec<String>,
    pub(super) at: i64,
}

#[derive(Default)]
pub struct Shop {
    /// The dearest first, as they were at the last check. Nothing else changes their order.
    pub wares: Vec<Ware>,
    pub more: u64,
    /// The newest first, of all leagues.
    pub sales: Vec<Sale>,
    /// When the last check has ended, in Unix time.
    pub checked_at: Option<i64>,
    pub check: Check,
    /// Whose shop it is, and where.
    pub(super) account: String,
    pub(super) league: String,
}

impl Ware {
    /// The asked price in Exalted Orbs.
    pub fn asked(&self, rates: &Rates) -> Option<f64> {
        Some(self.offer.amount * rates.get(&self.offer.currency)?)
    }

    pub fn verdict(&self, rates: &Rates, now: i64) -> Verdict {
        let estimate = self.entry.result.as_ref().map(|result| &result.estimate);
        let known = estimate.filter(|estimate| estimate.confidence >= Confidence::Medium && !estimate.from_weaker);
        let price = known.and_then(|estimate| estimate.price.as_ref());
        let (Some(price), Some(asked)) = (price, self.asked(rates)) else { return Verdict::Unknown };
        let listed_for = self.offer.listed_at.map_or(0, |at| now - at);
        // The suggested price may be lower than what everybody asks, and whoever asks the same is not too dear.
        let too_dear = price.ex.max(price.low) * TOO_DEAR;
        if asked < price.ex * TOO_CHEAP {
            Verdict::Cheap
        } else if asked > too_dear {
            Verdict::Dear
        } else if listed_for >= LONG {
            Verdict::Unsold(listed_for / 86_400)
        } else {
            Verdict::Fine
        }
    }
}

/// The lines of a text in any order, without the headers of the modifiers: an older version has written more of them.
fn lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.lines().filter(|line| !line.starts_with('{')).collect();
    lines.sort_unstable();
    lines
}

impl Shop {
    /// When the last check was, unless it is longer ago than this. In Unix time.
    pub fn checked_within(&self, time: Duration) -> Option<i64> {
        self.checked_at.filter(|at| unix_now() - at < time.as_secs() as i64)
    }

    pub(super) fn entries(&mut self) -> impl Iterator<Item = &mut Entry> {
        self.wares.iter_mut().map(|ware| &mut ware.entry)
    }

    /// Whether this is the shop the settings are about. The wares of another league say nothing about this one.
    pub(super) fn is_of(&self, account: &str, league: &str) -> bool {
        (self.account.as_str(), self.league.as_str()) == (account, league)
    }

    pub(super) fn close(&mut self) {
        (self.wares, self.more, self.checked_at, self.check) = (Vec::new(), 0, None, Check::Idle);
    }

    /// Moves what is gone to the sales, and puts the rest in order. A ware that is still there keeps its price. `new`
    /// makes an entry of a text that can be priced.
    pub(super) fn learn(&mut self, found: Found, rates: &Rates, mut new: impl FnMut(&str) -> Option<Entry>) {
        let mut known = std::mem::take(&mut self.wares);
        let ids: HashSet<String> = found.offers.iter().map(|offer| offer.id.clone()).collect();
        for mut offer in found.offers {
            // Taken out and put back it gets another id, but it is the same item. One that is still there under its own id
            // is another thing that only reads the same.
            let same = known.iter().position(|ware| ware.offer.id == offer.id).or_else(|| {
                let text = lines(&offer.text);
                known.iter().position(|ware| !ids.contains(&ware.offer.id) && lines(&ware.offer.text) == text)
            });
            let entry = match same {
                Some(place) => {
                    let ware = known.remove(place);
                    // With another price it is listed anew, and the days until then do not count.
                    if (ware.offer.amount, &ware.offer.currency) == (offer.amount, &offer.currency) {
                        offer.listed_at = ware.offer.listed_at.min(offer.listed_at).or(offer.listed_at);
                    }
                    // An older version has written the text in another way, and may have searched for something else.
                    if ware.offer.text == offer.text {
                        Some(ware.entry)
                    } else {
                        new(&offer.text).or(Some(ware.entry))
                    }
                }
                None => new(&offer.text),
            };
            if let Some(entry) = entry {
                self.wares.push(Ware { offer, entry });
            }
        }
        let since = self.checked_at.unwrap_or(found.at);
        for ware in known {
            if !found.gone.contains(&ware.offer.id) {
                self.wares.push(ware); // nobody has looked at it this time
                continue;
            }
            let ex = ware.asked(rates);
            let Ware { offer, entry } = ware;
            self.sales.insert(0, Sale { item: entry.item, offer, league: self.league.clone(), ex, between: (since, found.at) });
        }
        self.sales.truncate(MOST_SALES);
        let price = |ware: &Ware| ware.asked(rates).unwrap_or(0.0);
        self.wares.sort_by(|a, b| price(b).total_cmp(&price(a)));
        (self.more, self.checked_at, self.check) = (found.more, Some(found.at), Check::Idle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use item::testing::text;
    use pricing::testing::{found, listing, priced};
    use settings::Settings;
    use trade::Listing;

    fn offer(name: &str, amount: f64) -> Offer {
        Offer { id: name.into(), text: text(name), amount, currency: "exalted".into(), listed_at: Some(0), spot: None }
    }

    fn rates() -> Rates {
        Rates::fixed(&[("divine", 300.0)])
    }

    fn check(shop: &mut Shop, offers: Vec<Offer>, at: i64) {
        let gone = shop.wares.iter().map(|w| w.offer.id.clone()).filter(|id| offers.iter().all(|o| o.id != *id)).collect();
        shop.learn(Found { offers, more: 0, gone, at }, &rates(), |text| Some(Entry::new(1, item::parse(text)?, text)));
    }

    fn names(shop: &Shop) -> Vec<&str> {
        shop.wares.iter().map(|ware| ware.entry.item.name.as_str()).collect()
    }

    /// Version 0.5.0 has written a header over every line of a modifier.
    #[test]
    fn a_ware_that_was_moved_before_an_update_is_the_same_one() {
        let (one, two) = ("{ Suffix Modifier \"of X\" }\n", "Monsters have 9% more Life\nMonsters have 7% more Armour\n");
        let new = format!("{}--------\n{one}{two}", text("A"));
        let old = new.replace("\nMonsters have 7%", &format!("\n{one}Monsters have 7%"));
        let mut shop = Shop::default();
        check(&mut shop, vec![Offer { text: old, ..offer("A", 5.0) }], 100);
        let moved = Offer { id: "another".into(), text: new.clone(), listed_at: Some(90), ..offer("A", 5.0) };
        check(&mut shop, vec![moved], 200);
        let ware = &shop.wares[0].offer;
        assert_eq!((shop.sales.len(), ware.text == new, ware.listed_at), (0, true, Some(0)));
    }

    #[test]
    fn what_is_gone_was_sold_between_two_checks() {
        let mut shop = Shop::default();
        check(&mut shop, vec![offer("A", 5.0), offer("B", 9.0), offer("C", 7.0)], 100);
        assert_eq!((names(&shop), shop.sales.len()), (vec!["B", "C", "A"], 0));
        check(&mut shop, vec![offer("A", 20.0), offer("D", 1.0)], 200);
        assert_eq!(names(&shop), ["A", "D"], "another price is not a sale");
        let sold: Vec<_> = shop.sales.iter().map(|sale| (sale.item.name.as_str(), sale.ex, sale.between)).collect();
        assert_eq!(sold, [("C", Some(7.0), (100, 200)), ("B", Some(9.0), (100, 200))]);
    }

    #[test]
    fn a_ware_that_was_moved_is_the_same_one() {
        let mut shop = Shop::default();
        check(&mut shop, vec![offer("A", 5.0)], 100);
        shop.wares[0].entry.attempts = 3;
        let moved = Offer { id: "another".into(), listed_at: Some(90), ..offer("A", 5.0) };
        check(&mut shop, vec![moved.clone()], 200);
        assert_eq!((shop.wares.len(), shop.sales.len(), shop.wares[0].entry.attempts), (1, 0, 3));
        assert_eq!((shop.wares[0].offer.id.as_str(), shop.wares[0].offer.listed_at), ("another", Some(0)));
        // With another price its days are counted anew.
        check(&mut shop, vec![Offer { amount: 4.0, ..moved }], 300);
        assert_eq!(shop.wares[0].offer.listed_at, Some(90));
    }

    #[test]
    fn one_of_two_equal_things_is_sold() {
        let equal = |id: &str| Offer { id: id.into(), ..offer("A", 5.0) };
        let ids = |shop: &Shop| shop.wares.iter().map(|ware| ware.offer.id.clone()).collect::<Vec<_>>();
        let mut shop = Shop::default();
        check(&mut shop, vec![equal("a"), equal("b")], 100);
        shop.wares[1].entry.attempts = 3;
        check(&mut shop, vec![equal("b")], 200);
        assert_eq!((ids(&shop), shop.wares[0].entry.attempts), (vec!["b".to_string()], 3));
        assert_eq!(shop.sales.iter().map(|sale| sale.offer.id.as_str()).collect::<Vec<_>>(), ["a"]);

        // One is taken out and put back, so it has another id.
        let mut shop = Shop::default();
        check(&mut shop, vec![equal("a"), equal("b")], 100);
        shop.wares[0].entry.attempts = 3;
        check(&mut shop, vec![equal("c"), equal("b")], 200);
        assert_eq!((ids(&shop), shop.sales.len()), (vec!["c".to_string(), "b".to_string()], 0));
        assert_eq!(shop.wares.iter().map(|ware| ware.entry.attempts).collect::<Vec<_>>(), [3, 0]);
    }

    /// An older version has written the texts in another way.
    #[test]
    fn a_ware_with_another_text_is_read_again() {
        let mut shop = Shop::default();
        check(&mut shop, vec![offer("A", 5.0), offer("B", 4.0)], 100);
        shop.entries().for_each(|entry| entry.attempts = 3);
        let again = |name: &str, new: &str, amount: f64| Offer { id: name.into(), listed_at: Some(90), ..offer(new, amount) };
        check(&mut shop, vec![again("A", "New", 5.0), again("B", "B", 4.0)], 200);
        let look = |shop: &Shop| shop.wares.iter().map(|ware| (ware.entry.attempts, ware.offer.listed_at)).collect::<Vec<_>>();
        assert_eq!((names(&shop), look(&shop), shop.sales.len()), (vec!["New", "B"], vec![(0, Some(0)), (3, Some(0))], 0));
    }

    #[test]
    fn what_nobody_has_looked_at_is_not_sold() {
        let mut shop = Shop::default();
        check(&mut shop, vec![offer("A", 5.0), offer("B", 9.0)], 100);
        shop.learn(Found { offers: vec![offer("B", 9.0)], more: 1, gone: Vec::new(), at: 200 }, &rates(), |_| None);
        assert_eq!((names(&shop), shop.sales.len(), shop.more), (vec!["B", "A"], 0, 1));
    }

    #[test]
    fn the_verdict_compares_the_price_with_similar_listings() {
        let settings = Settings::default();
        let verdict = |amount: f64, days: i64| {
            let mut entry = Entry::new(1, item::parse(&text("A")).unwrap(), "");
            let (mut result, conditions) = priced(&entry.item, Some(100.0), &settings);
            result.estimate.confidence = Confidence::High;
            entry.set_result(result, conditions, &settings);
            Ware { offer: offer("A", amount), entry }.verdict(&rates(), days * 86_400)
        };
        assert_eq!(
            [50.0, 80.0, 130.0, 150.0].map(|amount| verdict(amount, 1)),
            [Verdict::Cheap, Verdict::Fine, Verdict::Fine, Verdict::Dear]
        );
        assert_eq!((verdict(100.0, 5), verdict(50.0, 5)), (Verdict::Unsold(5), Verdict::Cheap));
        let unpriced = Ware { offer: offer("A", 5.0), entry: Entry::new(1, item::parse(&text("A")).unwrap(), "") };
        assert_eq!(unpriced.verdict(&rates(), 0), Verdict::Unknown);
    }

    #[test]
    fn the_price_of_everybody_is_not_too_dear() {
        let verdict = |ex: f64, old: i64, undercut: i32, amount: f64, days: i64| {
            let settings = Settings { undercut, ..Settings::default() };
            let mut entry = Entry::new(1, item::parse(&text("A")).unwrap(), "");
            let indexed = Some(unix_now() - old * 86_400);
            let one = |i| Listing { indexed, values: entry.item.measures(), ..listing(&format!("s{i}"), ex, "exalted") };
            let (result, conditions) = found(&entry.item, (0..5).map(one), &rates(), &settings, 0);
            entry.set_result(result, conditions, &settings);
            (entry.price_ex().unwrap(), Ware { offer: offer("A", amount), entry }.verdict(&rates(), days * 86_400))
        };
        // Nobody buys any of them, so the suggested price is a whole orb lower.
        assert_eq!([1, 5].map(|days| verdict(3.0, 2, 0, 3.0, days)), [(2.0, Verdict::Fine), (2.0, Verdict::Unsold(5))]);
        assert_eq!(verdict(3.0, 2, 0, 5.0, 1), (2.0, Verdict::Dear));
        assert_eq!([100.0, 150.0].map(|amount| verdict(100.0, 0, 30, amount, 1)), [(70.0, Verdict::Fine), (70.0, Verdict::Dear)]);
    }
}
