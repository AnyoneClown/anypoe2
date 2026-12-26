//! What the player has chosen themselves: one search, and what the sellers ask.

use super::*;

const RING: &str = "Item Class: Rings\nRarity: Rare\nRune Loop\nRuby Ring\n--------\nItem Level: 79\n--------\n{ Prefix Modifier \"Fecund\" (Tier: 1) }\n+119(100-119) to maximum Life\n";

/// Trade answers these whatever is asked for.
struct Shop(Vec<Listing>, usize);

impl trade::Market for Shop {
    fn leagues(&mut self) -> trade::Call<Vec<String>> {
        Box::new(|| Ok(Vec::new()))
    }
    fn search(&mut self, _: &str, _: &serde_json::Value) -> Result<trade::Call<SearchResult>, Instant> {
        self.1 += 1;
        let ids = (0..self.0.len()).map(|n| n.to_string()).collect();
        let result = SearchResult { id: "id".into(), ids, total: self.0.len() as u64 };
        Ok(Box::new(|| Ok(result)))
    }
    fn fetch(&mut self, _: &str, ids: &[String]) -> Result<trade::Call<Vec<Listing>>, Instant> {
        let listings = ids.iter().map(|id| self.0[id.parse::<usize>().unwrap()].clone()).collect();
        Ok(Box::new(|| Ok(listings)))
    }
    fn rates(&mut self, _: &str) -> trade::Call<Rates> {
        Box::new(|| Ok(rates()))
    }
}

#[test]
fn the_price_is_what_the_cheapest_one_asks() {
    let item = item::parse(RING).unwrap();
    let life = vec![item.measures()[0]];
    // The first one would be bait among waystones, and the second one is sold by the same player as the third.
    let offers =
        [("Ann", 1.0, "exalted"), ("Bob", 30.0, "exalted"), ("Bob", 31.0, "exalted"), ("Cid", 2.5, "divine"), ("Me", 0.5, "exalted")];
    let mut shop = Shop(offers.map(|(seller, amount, currency)| listing(seller, amount, currency)).to_vec(), 0);
    let settings = Settings { account: "me#1234".into(), undercut: 10, ..Settings::default() };
    let mut own = settings.clone();
    own.account = "Me".into();
    let result = price_now(&mut Engine::default(), &mut shop, &item, Some(&life), &own, &rates()).unwrap();
    let estimate = &result.estimate;
    let price = estimate.price.as_ref().unwrap();
    assert_eq!((price.amount, price.currency.as_str(), price.low), (1, "exalted", 1.0));
    assert!(estimate.is_quote && estimate.confidence == Confidence::None && estimate.waiting.is_none() && !estimate.from_weaker);
    assert_eq!(
        estimate.comparables.iter().map(|c| (c.listing.seller.as_str(), c.outlier)).collect::<Vec<_>>(),
        [("Ann", false), ("Bob", false), ("Cid", false)]
    );
    assert_eq!((shop.1, result.total), (1, Some(5)), "one search is all it takes, however few there are");

    // Other price settings do not change what they ask.
    let mut again = result.clone();
    again.estimate_again(&rates(), &Settings { skip_bait: true, ..own });
    assert_eq!(again.estimate.price.unwrap().amount, 1);
}

#[test]
fn a_part_of_an_orb_is_told_as_it_is() {
    let item = item::parse(RING).unwrap();
    let mut shop = Shop(vec![listing("Ann", 2.5, "divine")], 0);
    let result = price_now(&mut Engine::default(), &mut shop, &item, Some(&item.measures()), &Settings::default(), &rates()).unwrap();
    assert_eq!(result.estimate.price.unwrap().text(), "2.5");
}
