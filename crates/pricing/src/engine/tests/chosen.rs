//! What the player has chosen themselves: one search, and what the sellers ask.

use super::*;
use crate::Conditions;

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
    // What the player sells is shown, but it is no price for the list. The first of the others would be bait among waystones, and the second one is sold by the same player as the third.
    let offers =
        [("Me", 0.5, "exalted"), ("Ann", 1.0, "exalted"), ("Bob", 30.0, "exalted"), ("Bob", 31.0, "exalted"), ("Cid", 2.5, "divine")];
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
        estimate.comparables.iter().map(|c| (c.listing.seller.as_str(), c.count, c.is_own)).collect::<Vec<_>>(),
        [("Me", 1, true), ("Ann", 1, false), ("Bob", 2, false), ("Cid", 1, false)]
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

/// The first two pages, however many of them the settings base a price on.
#[test]
fn twenty_sellers_are_shown_in_the_order_of_trade() {
    let item = item::parse(RING).unwrap();
    let offers = (0..45).map(|n| listing(&format!("s{n}"), if n == 3 { 1.0 } else { 10.0 + n as f64 }, "exalted"));
    let mut shop = Shop(offers.collect(), 0);
    let settings = Settings { sample: 3, ..Settings::default() };
    let result = price_now(&mut Engine::default(), &mut shop, &item, Some(&item.measures()), &settings, &rates()).unwrap();
    let sellers: Vec<&str> = result.estimate.comparables.iter().map(|c| c.listing.seller.as_str()).collect();
    assert_eq!((sellers.len(), &sellers[..5], shop.1), (20, &["s0", "s1", "s2", "s3", "s4"][..], 1));
    assert_eq!(result.estimate.price.unwrap().amount, 10, "it is what the first one asks");
}

/// Nobody knows what a Mirror is worth, but whoever asks for one is there.
#[test]
fn a_currency_without_a_rate_is_shown_too() {
    let item = item::parse(RING).unwrap();
    let mut shop = Shop(vec![listing("Ann", 1.0, "mirror"), listing("Bob", 7.0, "chaos")], 0);
    let result = price_now(&mut Engine::default(), &mut shop, &item, Some(&item.measures()), &Settings::default(), &rates()).unwrap();
    let estimate = result.estimate;
    assert_eq!((estimate.comparables.len(), estimate.comparables[0].ex, estimate.unknown_currency), (2, 0.0, 0));
    assert_eq!(estimate.price.unwrap().currency, "chaos");
}

/// Trade counts ten thousand of them and finds the dear ones first. It shows the cheaper ones only below a price.
struct Flood(usize);

impl trade::Market for Flood {
    fn leagues(&mut self) -> trade::Call<Vec<String>> {
        Box::new(|| Ok(Vec::new()))
    }
    fn search(&mut self, _: &str, query: &serde_json::Value) -> Result<trade::Call<SearchResult>, Instant> {
        self.0 += 1;
        let is_limited = query["query"]["filters"]["trade_filters"]["filters"]["price"]["max"].is_number();
        let (start, total) = if is_limited { (0, 4_000) } else { (1_000, trade::MOST_COUNTED) };
        let ids = (start..start + 100).map(|n: usize| n.to_string()).collect();
        Ok(Box::new(move || Ok(SearchResult { id: "id".into(), ids, total })))
    }
    fn fetch(&mut self, _: &str, ids: &[String]) -> Result<trade::Call<Vec<Listing>>, Instant> {
        // From one Exalted Orb on, and the others from 21 on.
        let amount = |n: f64| if n < 1_000.0 { 1.0 + 0.9 * n } else { 21.0 + 0.01 * (n - 1_000.0) };
        let listings = ids.iter().map(|id| listing(&format!("s{id}"), amount(id.parse().unwrap()), "exalted")).collect();
        Ok(Box::new(|| Ok(listings)))
    }
    fn rates(&mut self, _: &str) -> trade::Call<Rates> {
        Box::new(|| Ok(rates()))
    }
}

/// The dear ones behind them would look as if there was nothing in between.
#[test]
fn the_cheapest_of_too_many_have_no_gap() {
    let item = item::parse(RING).unwrap();
    let mut market = Flood(0);
    let settings = Settings::default();
    let result = price_now(&mut Engine::default(), &mut market, &item, Some(&item.measures()), &settings, &rates()).unwrap();
    let prices: Vec<f64> = result.estimate.comparables.iter().map(|c| c.ex).collect();
    assert_eq!((prices.len(), prices[0], market.0, result.total), (20, 1.0, 2, Some(trade::MOST_COUNTED)));
    assert!(prices.windows(2).all(|pair| pair[1] - pair[0] < 1.0), "{prices:?}");
    // The page on trade shows all of these too, and one of every seller.
    let shown = Shown { one_per_seller: true, up_to: Some(19) };
    assert_eq!(result.url, search_page_url(&settings.league, &result.spec.to_json(&settings, shown)));
}

/// The limits of what is switched off follow the settings, and trade does not look at them.
#[test]
fn what_is_switched_off_does_not_make_an_answer_old() {
    let bow = "Item Class: Bows\nRarity: Rare\nX\nRider Bow\n--------\nPhysical Damage: 136-261\nAttacks per Second: 1.20\n--------\nItem Level: 60\n--------\n{ Prefix Modifier }\n+157 to Accuracy Rating\n";
    let item = item::parse(bow).unwrap();
    let damage: Vec<_> = item.measures().into_iter().take(1).collect();
    let conditions = |similarity: i32| Conditions::new(&item, Some(&damage), &Settings { similarity, ..Settings::default() });
    assert!(conditions(90) == conditions(80));
    let more: Vec<_> = item.measures().into_iter().take(2).collect();
    assert!(conditions(90) != Conditions::new(&item, Some(&more), &Settings::default()));
}
