//! The details of the selected item: when they are open, the price, the limits and the listings.

use super::*;

#[test]
fn a_row_opens_and_closes_the_details() {
    let mut screen = Screen::with_stones(Settings::default());
    assert!(screen.shows_details() && screen.sees("Reliable"), "the newest waystone is selected by itself");
    screen.click("Third Stone");
    assert!(!screen.shows_details() && !screen.state().settings.details_open);
    assert_eq!(screen.state().selected, Some(3), "the row stays marked");
    screen.click("Second Stone");
    assert!(screen.shows_details() && screen.sees("The newest item is priced first"));
    screen.click("Third Stone");
    assert!(screen.sees("Reliable"), "another row changes what the details are about");
}

#[test]
fn only_the_player_opens_the_details() {
    let mut screen = Screen::new(Settings::default());
    for name in ["First Stone", "Second Stone"] {
        assert!(screen.state().add(&stone(name)));
        screen.wait();
        assert!(!screen.shows_details(), "closed at the very first start, and nothing opens them");
    }
    screen.price(1, 5.0);
    assert!(!screen.shows_details());
    screen.click("First Stone");
    assert!(screen.shows_details());
    // They stay open and show what is added.
    assert!(screen.state().add(&stone("Third Stone")));
    screen.wait();
    assert_eq!(screen.texts.iter().filter(|(text, _)| text == "Third Stone").count(), 2, "in the list and in the details");
    // It is the same after the next start.
    for open in [true, false] {
        let mut again = Screen::new(screen.state().settings.clone());
        assert!(again.state().add(&stone("First Stone")));
        again.wait();
        assert_eq!(again.shows_details(), open);
        screen.click("Third Stone");
    }
}

#[test]
fn limits_are_changed_by_hand() {
    let mut screen = Screen::with_stones(Settings::default());
    let limit = screen.find("≥ 42");
    screen.click_at(limit + vec2(28.0, 0.0));
    assert!(screen.sees("≥ 44"), "the plus raises the limit by one step");
    screen.click("Reset");
    assert!(screen.sees("≥ 42") && !screen.sees("Reset"));
    screen.click_at(limit);
    screen.click("Search again");
    let state = screen.state();
    assert_eq!(state.entries[0].custom, Some(vec![(Measure::Property(1), 20)]));
    assert!(state.entries[0].is_queued());
}

#[test]
fn changing_the_limits_moves_nothing() {
    for (mut screen, limit) in [(Screen::with_stones(Settings::default()), "≥ 42"), (Screen::with_tablet(Settings::default()), "≥ 6")] {
        let picture = screen.texts.clone();
        screen.click_at(screen.find(limit) + vec2(28.0, 0.0));
        assert!(screen.sees("Search again"));
        assert_eq!(screen.moved(&picture), Vec::<String>::new());
        let limits = screen.state().entries[0].item.measures();
        screen.state().entries[0].custom = Some(limits);
        screen.click("Reset");
        assert!(screen.sees("Automatic limits"));
        assert_eq!(screen.moved(&picture), Vec::<String>::new());
        screen.click("Automatic limits");
        assert_eq!(screen.state().entries[0].custom, None);
    }
}

#[test]
fn a_modifier_is_marked_as_dangerous() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Modifiers 1");
    screen.click("Monsters are 15% Armoured");
    assert!(screen.state().settings.warn_mods.contains("Monsters are #% Armoured"));
    screen.click("Monsters are 15% Armoured");
    assert!(screen.state().settings.warn_mods.is_empty());
}

#[test]
fn a_failed_refresh_tells_why_and_can_be_repeated() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().entries[0].status = Status::Failed("trade answered 400".into());
    screen.wait();
    let place = screen.find("not refreshed");
    screen.frame(vec![Event::PointerMoved(place)]);
    screen.time += 2.0;
    screen.wait();
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("trade answered 400")));
    screen.click_at(place);
    assert!(screen.state().entries[0].is_queued());
}

#[test]
fn a_price_of_weaker_waystones_says_so() {
    let mut screen = Screen::with_stones(Settings::default());
    assert!(!screen.sees("Likely more"));
    let mut state = screen.state();
    let (rates, settings) = (state.rates.unwrap(), state.settings.clone());
    let result = state.entries[0].result.as_mut().unwrap();
    result.own = vec![(Measure::Property(0), 43), (Measure::Property(1), 20)];
    result.stage = 1;
    let last = Arc::make_mut(result.listings.last_mut().unwrap());
    (last.values, last.amount) = (result.own.clone(), 60.0);
    result.estimate_again(&rates, &settings);
    drop(state);
    screen.wait();
    assert_eq!(screen.texts.iter().filter(|(text, _)| text == "Likely more").count(), 2, "in the list and in the details");
    assert!(screen.texts.iter().any(|(text, _)| text.contains("weaker: 200") && text.contains("equal: from 2 div")), "{:?}", screen.texts);
    assert!(!screen.sees("~22"));
    screen.state().settings.compact = true;
    screen.wait();
    assert!(screen.sees("~22"), "one line has only the sign");
}

#[test]
fn a_long_price_note_does_not_widen_the_details() {
    let mut screen = Screen::with_stones(Settings::default());
    let before = screen.find("Trade");
    screen.state().entries[0].item.note = Some("~price 1 greater-orb-of-transmutation and then some more words".into());
    screen.wait();
    assert_eq!(screen.find("Trade").x, before.x);
}

#[test]
fn listings_scroll_evenly_to_the_last_one() {
    let mut screen = Screen::with_stones(Settings::default());
    let table = screen.find("Listed") + vec2(-100.0, 60.0);
    let last = |screen: &Screen| screen.texts.iter().filter(|(t, _)| t == "42").map(|(_, r)| r.center().y).fold(0.0, f32::max);
    screen.frame(vec![Event::PointerMoved(table)]);
    for _ in 0..100 {
        let delta = vec2(0.0, -8.0);
        screen.frame(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, modifiers: Modifiers::NONE }]);
    }
    screen.wait();
    assert!(screen.sees("31"), "the most expensive listing");
    let footer = screen.find("Sort").y;
    assert!(footer - last(&screen) < 110.0, "no gap below the last listing");
}

#[test]
fn why_nothing_was_found_can_be_read_in_a_low_panel() {
    let mut screen = Screen::with_tablet(Settings { match_corrupted: true, ..Default::default() });
    let id = screen.state().entries[0].id;
    screen.price(id, None);
    screen.size.y = 600.0;
    screen.wait();
    let last = "The switch for corrupted items is in the settings, on the Search tab.";
    assert!(!screen.sees(last), "there is no room for it");
    let first = "Nobody is selling anything similar right now. Loosen a limit above or turn it off, and search again.";
    screen.hover(screen.find(first));
    let (unit, delta, modifiers) = (egui::MouseWheelUnit::Point, vec2(0.0, -200.0), Modifiers::NONE);
    screen.frame(vec![Event::MouseWheel { unit, delta, modifiers }]);
    (0..20).for_each(|_| screen.frame(Vec::new()));
    assert!(screen.sees(last));
}

#[test]
fn a_stack_of_currency_shows_what_was_given_for_others() {
    let mut screen = Screen::new(Settings { details_open: true, ..Settings::default() });
    screen.state().rates = Some(Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]));
    assert!(screen.state().add("Item Class: Omen\nRarity: Currency\nOmen of Chance\n--------\nStack Size: 3/10\n"));
    screen.wait();
    assert!(screen.sees("Queued") && screen.sees("3 in the stack"));
    let mut state = screen.state();
    let settings = state.settings.clone();
    let item = state.entries[0].item.clone();
    let (result, conditions) = pricing::testing::exchanged(&item, 40.0, 4800.0, &settings);
    state.entries[0].set_result(result, conditions, &settings);
    state.entries[0].status = Status::Done;
    drop(state);
    screen.wait();
    // The price of all three, that of one, and the same in another currency; the row of the list tells all of it too.
    for text in ["1.2", "3 × 120 ex", "≈ 360 ex", "All 3", "360", "One", "120 ex", "40", "Approximate"] {
        assert!(screen.sees(text), "{text:?} is missing: {:?}", screen.texts);
    }
    assert!(!screen.sees("Note") && !screen.sees("Listings 0"), "it is neither listed nor searched for");
}

#[test]
fn the_best_currency_for_a_stack_is_named_when_it_matters() {
    let mut screen = Screen::new(Settings { details_open: true, ..Settings::default() });
    let rates = Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]);
    screen.state().rates = Some(rates);
    assert!(screen.state().add("Item Class: Omen\nRarity: Currency\nOmen of Chance\n--------\nStack Size: 1/10\n"));
    // How many were given for Exalted, Divine and Chaos Orbs, and how many orbs that brought.
    let mut show = |given: [f64; 3], got: [f64; 3]| {
        let mut state = screen.state();
        let settings = state.settings.clone();
        let item = state.entries[0].item.clone();
        let traded = trade::Traded::fixed(given, got);
        let stack = pricing::Stack { count: 1, traded, hours: 1 };
        let result = pricing::PriceResult::exchanged(&item, stack, &rates, &settings, unix_now());
        state.entries[0].set_result(result, pricing::Conditions::new(&item, None, &settings), &settings);
        state.entries[0].status = Status::Done;
        drop(state);
        screen.wait();
        assert!(screen.sees("One") && !screen.sees("All 1"), "one is not a stack");
        (screen.sees("best"), screen.sees("−16.7%"))
    };
    assert_eq!(show([50.0, 20.0, 0.0], [5000.0, 8.0, 0.0]), (true, true), "100 ex, or 0.4 div, which is more");
    assert_eq!(show([50.0, 20.0, 0.0], [6000.0, 8.0, 0.0]), (false, false), "both are the same");
    assert_eq!(show([50.0, 2.0, 0.0], [5000.0, 8.0, 0.0]), (false, false), "two trades may be luck");
}
