//! The page with what the player sells and what they have sold.

use super::*;
use app::Check;
use trade::Offer;

fn offer(name: &str, amount: f64) -> Offer {
    Offer { id: name.into(), text: stone(name), amount, currency: "exalted".into(), listed_at: Some(unix_now() - 7200) }
}

/// The shop has just been checked, and one waystone is worth 100 Exalted Orbs.
fn shop(offers: &[Offer]) -> Screen {
    let mut screen = Screen::new(Settings { account: "Me#1234".into(), ..Settings::default() });
    let mut state = screen.state();
    let settings = state.settings.clone();
    state.rates = Some(Rates::fixed(&[("divine", 300.0)]));
    state.show_shop(offers.to_vec(), unix_now() - 60);
    let entry = &mut state.shop.wares[0].entry;
    let listing = |i: usize| Listing {
        seller: format!("Seller {i}"),
        amount: 100.0,
        currency: "exalted".into(),
        indexed: Some(unix_now()),
        instant: true,
        corrupted: false,
        values: entry.item.measures(),
    };
    let (mut result, conditions) =
        found(&entry.item, (0..12).map(listing), &Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]), &settings, 0);
    result.url = "https://similar".into();
    entry.set_result(result, conditions, &settings);
    entry.status = Status::Done;
    drop(state);
    screen.click_at(egui::pos2(341.0, 17.0)); // the sign of the shop has no words
    screen
}

#[test]
fn every_price_gets_a_word() {
    let mut screen = shop(&[offer("First Stone", 40.0), offer("Second Stone", 5.0)]);
    for text in [
        "My shop",
        "First Stone",
        "Too cheap  ·  listed 2 h ago",
        "≈ 100 ex",
        "Second Stone",
        "Queued  ·  listed 2 h ago",
        "Pricing, 1 left",
        "≈ 45 ex",
    ] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    screen.click("First Stone");
    assert_eq!(screen.asked.0.lock().unwrap().last().unwrap(), "open https://similar");
    screen.click("Check");
    assert_eq!(screen.state().shop.check, Check::Wanted);
    screen.wait();
    assert!(screen.sees("Looking at your shop…"));
    screen.click("Back to the list");
    assert!(!screen.sees("My shop"));
}

#[test]
fn a_sale_can_be_taken_back() {
    let mut screen = shop(&[offer("First Stone", 40.0), offer("Second Stone", 5.0)]);
    screen.state().show_shop(vec![offer("First Stone", 40.0)], unix_now());
    screen.click("Sales");
    assert!(screen.sees("Second Stone") && screen.sees("Sold or taken off just now") && screen.sees("≈ 5 ex"));
    let row = screen.find("Second Stone");
    screen.click_at(egui::pos2(434.0, row.y + 10.0));
    assert!(screen.state().shop.sales.is_empty() && screen.sees("No sales yet"));
}

#[test]
fn without_an_account_there_is_nothing_to_check() {
    let mut screen = shop(&[offer("First Stone", 40.0)]);
    screen.state().settings.account = String::new();
    screen.wait();
    screen.click("Check");
    assert_eq!(screen.state().shop.check, Check::Idle);
    screen.click("Open the settings");
    assert!(screen.sees("Your account"));
    screen.click("Cancel");
    assert!(screen.sees("Whose shop is it?"), "it goes back to where it was opened");
}
