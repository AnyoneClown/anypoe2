//! The page with what the player sells and what they have sold.

use super::*;
use app::Check;
use trade::Offer;

/// This sign in the title has no words.
const SETTINGS: Pos2 = Pos2::new(387.0, 17.0);

fn offer(name: &str, amount: f64) -> Offer {
    Offer { id: name.into(), text: stone(name), amount, currency: "exalted".into(), listed_at: Some(unix_now() - 7200), spot: None }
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
        values: entry.item.measures(),
        ..Listing::default()
    };
    let (mut result, conditions) =
        found(&entry.item, (0..12).map(listing), &Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]), &settings, 0);
    result.url = "https://similar".into();
    entry.set_result(result, conditions, &settings);
    entry.status = Status::Done;
    drop(state);
    screen.click("Shop");
    screen
}

#[test]
fn every_price_gets_a_word() {
    let mut screen = shop(&[offer("First Stone", 40.0), offer("Second Stone", 5.0)]);
    for text in [
        "1 to change",
        "First Stone",
        "Too cheap  ·  listed 2 h ago",
        "worth 100 ex",
        "Second Stone",
        "Queued  ·  listed 2 h ago",
        "Pricing, 1 left",
        "≈ 45 ex",
    ] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    screen.click("Check");
    assert_eq!(screen.state().shop.check, Check::Wanted);
    screen.wait();
    assert!(screen.sees("Looking at your shop…"));
    screen.click("Prices");
    assert!(!screen.sees("First Stone"));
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
    // It was the wrong row.
    assert!(screen.sees("Removed Second Stone") && !screen.sees("≈ 5 ex"));
    screen.click("Undo");
    assert!(screen.sees("Second Stone") && screen.sees("≈ 5 ex") && !screen.sees("Undo"));
}

#[test]
fn without_an_account_there_is_nothing_to_check() {
    let mut screen = shop(&[offer("First Stone", 40.0)]);
    screen.state().settings.account = String::new();
    screen.wait();
    screen.click("Check");
    assert_eq!(screen.state().shop.check, Check::Idle);
    // It leads to the account wherever the settings were left.
    screen.app.settings_tab = 2;
    screen.click("Open the settings");
    assert!(screen.sees("Your account"));
    // The cursor is in its field, and Enter saves what was written.
    screen.frame(vec![Event::Text("Me#1".into())]);
    screen.wait();
    assert!(screen.sees("Me#1"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Your account"), "it only leaves the field");
    screen.click("Cancel");
    assert!(screen.sees("Whose shop is it?"), "it goes back to where it was opened");
}

#[test]
fn both_halves_of_the_shop_ask_for_the_account() {
    let mut screen = shop(&[offer("First Stone", 40.0), offer("Second Stone", 5.0)]);
    screen.state().settings.account = String::new();
    for tab in ["Sales", "For sale"] {
        screen.click(tab);
        assert!(screen.sees("Whose shop is it?") && screen.sees("Open the settings"), "{tab}");
        assert!(screen.sees("Write the name of your account, like Name#1234, on the Search tab of the settings."));
    }
    // What was sold is still there without one, and then only the hint tells why nothing can be checked.
    screen.state().show_shop(vec![offer("First Stone", 40.0)], unix_now());
    screen.click("Sales");
    assert!(screen.sees("Second Stone") && !screen.sees("Whose shop is it?"));
    screen.hover(screen.find("Check"));
    assert!(screen.sees("Write your account on the Search tab of the settings first"), "{:?}", screen.texts);
}

#[test]
fn a_row_shows_the_details_below_the_rows() {
    let mut screen = shop(&[offer("First Stone", 40.0), offer("Second Stone", 5.0)]);
    assert!(screen.state().add(&stone("Third Stone")));
    screen.asked();
    screen.click("First Stone");
    assert!(screen.shows_details() && screen.sees("Reliable") && screen.sees("Listings 12"));
    screen.click("Trade");
    screen.click("Note");
    assert_eq!(screen.asked(), ["open https://similar", "copy ~b/o 100 exalted"]);
    // Another row changes what they are about, and the same one closes them.
    screen.click("Second Stone");
    assert!(screen.shows_details() && !screen.sees("Reliable") && screen.sees("What is in the list is priced first"));
    screen.double_click(screen.find("First Stone"));
    assert!(screen.sees("Reliable"), "the second click of a double click has not closed them");
    screen.click("First Stone");
    assert!(!screen.shows_details() && screen.sees("For sale"));
    let is_open = screen.state().settings.details_open;
    assert_eq!((screen.rows(), is_open), (vec!["Third Stone".to_string()], false), "it is not about the list");
}

#[test]
fn the_details_of_a_ware_close_with_their_button_and_when_it_is_gone() {
    let mut screen = shop(&[offer("First Stone", 40.0), offer("Second Stone", 5.0)]);
    screen.click("First Stone");
    let y = screen.texts.iter().filter(|(text, _)| text == "First Stone").map(|(_, r)| r.center().y).fold(0.0, f32::max);
    screen.click_at(egui::pos2(SIZE.x - 51.0, y));
    assert!(screen.shows_details() && screen.state().shop.wares.len() == 2, "a ware cannot be removed from here");
    screen.click_at(egui::pos2(SIZE.x - 23.0, y));
    assert!(!screen.shows_details());
    screen.click("First Stone");
    screen.state().show_shop(vec![offer("Second Stone", 5.0)], unix_now());
    screen.wait();
    assert!(!screen.shows_details() && screen.sees("Second Stone"));
}

#[test]
fn the_limits_of_a_ware_are_changed_by_hand() {
    let mut screen = shop(&[offer("First Stone", 40.0)]);
    screen.click("First Stone");
    screen.click("≥ 42");
    screen.click("Search again");
    let state = screen.state();
    assert_eq!(state.shop.wares[0].entry.custom, Some(vec![(Measure::Property(1), 20)]));
    assert!(state.shop.wares[0].entry.is_queued());
}

#[test]
fn a_modifier_of_a_ware_is_left_out_of_the_search() {
    let rarity = "12% increased Rarity of Items found in Map";
    let text = TABLET.replace("20(15-25)% increased Pack Size in Map", rarity);
    let mut screen = shop(&[Offer { text, ..offer("Tablet", 40.0) }]);
    screen.click("Breach Tablet");
    screen.click("Modifiers 4");
    screen.click(rarity);
    assert_eq!(screen.state().settings.ignored_mods.len(), 1);
}

/// It would be hidden behind the details otherwise. Afterwards only the player scrolls.
#[test]
fn a_picked_row_stays_in_sight() {
    let offers: Vec<Offer> = (0..30).map(|n| offer(&format!("Stone {n}"), 100.0 - n as f64)).collect();
    let mut screen = shop(&offers);
    let last = (0..30).rev().find(|n| screen.sees(&format!("Stone {n}"))).unwrap() - 1;
    let name = format!("Stone {last}");
    screen.click(&name);
    let is_there = |screen: &Screen| screen.texts.iter().filter(|(text, _)| *text == name).count() == 2;
    assert!(is_there(&screen), "in the row and in the details");
    screen.scroll(egui::pos2(200.0, 200.0), 2000.0);
    assert!(screen.sees("Stone 0") && !is_there(&screen), "{:?}", screen.texts);
}

#[test]
fn the_keyboard_reaches_every_row_in_sight() {
    let offers: Vec<Offer> = (0..20).map(|n| offer(&format!("Stone {n}"), 100.0 - n as f64)).collect();
    let mut screen = shop(&offers);
    screen.click("Stone 1");
    assert!(screen.stops(Key::Tab, Modifiers::NONE) > 25);
}

#[test]
fn pointing_at_a_row_tells_which_one_it_is_and_what_is_wrong() {
    let mut screen = shop(&[Offer { text: TABLET.into(), ..offer("Tablet", 40.0) }, offer("Second Stone", 5.0)]);
    screen.state().shop.wares[1].entry.status = Status::Failed("trade answered 400".into());
    screen.hover(screen.find("Breach Tablet"));
    for text in ["Planar Challenge", "20% increased Pack Size in Map", "7 uses left", "You ask 40 ex, similar ones cost 100 ex"] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    screen.hover(screen.find("Second Stone"));
    assert!(screen.sees("Trade answered 400") && screen.sees("Monsters are 15% Armoured"));
}

#[test]
fn a_good_price_that_nobody_pays_tells_the_days_once() {
    let mut screen = shop(&[Offer { listed_at: Some(unix_now() - 5 * 86_400), ..offer("First Stone", 100.0) }]);
    screen.wait();
    assert!(screen.sees("Not sold for 5 days"), "{:?}", screen.texts);
}

#[test]
fn how_many_need_another_price_moves_nothing() {
    let mut screen = shop(&[offer("First Stone", 40.0), offer("Second Stone", 5.0)]);
    assert!(screen.sees("1 to change"));
    let places = |screen: &Screen| ["For sale", "First Stone", "Second Stone"].map(|text| screen.find(text));
    let before = places(&screen);
    screen.state().shop.wares[0].offer.amount = 100.0;
    screen.wait();
    assert!(screen.sees("2 for sale"));
    assert_eq!(places(&screen), before);
    screen.state().shop.wares[0].offer.amount = 400.0;
    screen.wait();
    assert!(screen.sees("1 to change"), "too dear is wrong too");
    screen.click("Prices");
    assert!(screen.sees("1 to change"), "it is seen on every page");
}

#[test]
fn the_line_tells_what_the_prices_wait_for() {
    let mut screen = shop(&[offer("First Stone", 40.0), offer("Second Stone", 5.0)]);
    screen.state().shop.wares[1].entry.status = Status::Working;
    screen.wait();
    let working = screen.find("Pricing, 1 left");
    screen.state().shop.wares[1].entry.status = Status::Pending;
    screen.wait();
    assert_eq!(screen.find("Pricing, 1 left"), working, "the text does not come and go with every search");
    screen.hover(working);
    assert!(screen.sees("It waits for searches that the list does not need") && screen.sees("Trade searches used"));
    screen.state().trade_problem = Some("trade answered 503".into());
    screen.wait();
    assert!(screen.sees("Trade answered 503"), "it does not wait for searches");
    screen.state().shop.wares[1].entry.status = Status::Done;
    screen.wait();
    assert!(!screen.sees("Trade answered 503"), "nothing here needs trade now");
}

#[test]
fn a_long_reason_why_the_check_has_failed_moves_nothing() {
    let mut screen = shop(&[offer("First Stone", 40.0)]);
    let button = screen.find("Check");
    let why = "trade does not know this account, or nothing of it can be seen by others at the moment";
    screen.state().shop.check = Check::Failed(why.into());
    screen.wait();
    assert_eq!(screen.find("Check"), button);
    let text = screen.texts.iter().find(|(text, _)| text.starts_with("The check has failed")).unwrap().1;
    assert!(text.height() < 20.0, "{text}");
    screen.hover(text.center());
    assert!(screen.sees(&format!("The check has failed: {why}")));
}

#[test]
fn asking_for_the_details_in_the_game_leaves_the_shop() {
    let mut screen = shop(&[offer("First Stone", 40.0)]);
    assert!(screen.state().add(&stone("Third Stone")));
    screen.wait();
    assert!(screen.sees("For sale"), "the first press changes nothing here");
    // The second time they are open already.
    for _ in 0..2 {
        screen.app.shared.show_details(true);
        screen.wait();
        assert!(!screen.sees("For sale") && screen.shows_details());
        assert_eq!(screen.texts.iter().filter(|(text, _)| text == "Third Stone").count(), 2, "in the list and in the details");
        screen.click("Shop");
        assert!(screen.sees("For sale"));
    }
}

#[test]
fn the_settings_do_not_scroll_with_the_shop() {
    let offers: Vec<Offer> = (0..30).map(|n| offer(&format!("Stone {n}"), 100.0 - n as f64)).collect();
    let mut screen = shop(&offers);
    screen.scroll(egui::pos2(200.0, 400.0), -3000.0);
    assert!(screen.sees("Stone 29"));
    screen.click_at(SETTINGS);
    assert!(screen.sees("What to search"));
    screen.click("Cancel");
    assert!(screen.sees("Stone 29"), "the shop is where it was");
}
