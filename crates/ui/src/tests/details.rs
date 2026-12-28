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
        let settings = screen.state().settings.clone();
        let mut again = Screen::new(settings);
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
fn a_click_that_just_misses_a_sign_still_moves_the_limit() {
    let mut screen = Screen::with_stones(Settings::default());
    let limit = screen.find("≥ 42");
    // The sign is 14 points above the lower edge of the tile, and 13 from its side.
    screen.click_at(limit + vec2(28.0, 13.0));
    assert!(screen.sees("≥ 44"));
    screen.click_at(limit + vec2(40.0, 0.0));
    assert!(screen.sees("≥ 46"));
    screen.click_at(limit + vec2(-40.0, 13.0));
    assert!(screen.sees("≥ 44"));
    screen.click_at(limit);
    assert!(!screen.sees("≥ 44") && screen.sees("any"), "the number between them switches it off");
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

/// The next answer has another number of listings.
#[test]
fn the_second_tab_stays_when_an_answer_comes() {
    let mut screen = Screen::with_stones(Settings::default());
    let place = |screen: &Screen| screen.texts.iter().find(|(text, _)| text == "Modifiers 1").unwrap().1;
    let before = place(&screen);
    for count in (1..10).map(|digit| 111 * digit).chain([77, 1, 0]) {
        let mut state = screen.state();
        let found = &mut state.entries[0].result.as_mut().unwrap().estimate.comparables;
        *found = vec![found[0].clone(); count];
        drop(state);
        screen.wait();
        assert!(screen.sees(&format!("Listings {count}")), "{:?}", screen.texts);
        assert_eq!(place(&screen), before, "{count}");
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
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("Trade answered 400")));
    screen.click_at(place);
    assert!(screen.state().entries[0].is_queued());
}

#[test]
fn the_age_of_a_price_looks_like_a_link_when_it_is_one() {
    let mut screen = Screen::with_stones(Settings::default());
    let mut look = |age: i64, text: &str| {
        screen.state().entries[0].priced_at = Some(unix_now() - age);
        screen.wait();
        screen.hover(screen.find(text));
        let pointer = screen.find(text);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events: vec![Event::PointerMoved(pointer)],
            ..Default::default()
        };
        let mut output = screen.context.clone().run_ui(input, |ui| screen.app.frame(ui));
        output.textures_delta.clear();
        output.platform_output.cursor_icon
    };
    assert_eq!(look(60, "1 min ago"), egui::CursorIcon::Default, "it is only told");
    assert_eq!(look(1500, "25 min ago"), egui::CursorIcon::PointingHand, "a click searches again");
}

#[test]
fn a_line_stands_above_the_details_at_any_height() {
    for height in (600..=900).step_by(10).map(|height| height as f32).chain([981.8]) {
        let mut screen = Screen::with_stones(Settings::default());
        screen.size.y = height;
        screen.wait();
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen.size)), ..Default::default() };
        let mut output = screen.context.clone().run_ui(input, |ui| screen.app.frame(ui));
        output.textures_delta.clear();
        let name = screen.texts.iter().find(|(text, _)| text == "Third Stone").unwrap().1;
        // What is on the edge of a panel is cut off there.
        let is_line = |clipped: &egui::epaint::ClippedShape| match &clipped.shape {
            Shape::LineSegment { points: [from, to], stroke } => {
                let is_there = from.y > name.top() - 20.0 && to.y < name.top() && to.x - from.x == SIZE.x;
                is_there && from.y - stroke.width / 2.0 >= clipped.clip_rect.top()
            }
            _ => false,
        };
        assert!(output.shapes.iter().any(is_line), "{height}");
    }
}

/// The price of the newest waystone is that of weaker ones, and somebody sells an equal one.
fn with_weaker() -> Screen {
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
    screen
}

#[test]
fn a_price_of_weaker_waystones_says_so() {
    let mut screen = with_weaker();
    assert_eq!(screen.texts.iter().filter(|(text, _)| text == "Likely more").count(), 2, "in the list and in the details");
    let facts = |text: &str| text.contains("weaker: 20 – 24 chaos") && text.contains("equal: from 2 div");
    assert!(screen.texts.iter().any(|(text, _)| facts(text)), "{:?}", screen.texts);
    assert!(!screen.sees("~22"));
    screen.state().settings.compact = true;
    screen.wait();
    assert!(screen.sees("~22"), "one line has only the sign");
}

#[test]
fn what_is_known_about_a_price_is_never_cut_in_the_middle() {
    let mut screen = with_weaker();
    let mut facts = |status: Status, age: i64, end: &str| {
        let mut state = screen.state();
        (state.entries[0].status, state.entries[0].priced_at) = (status, Some(unix_now() - age));
        drop(state);
        screen.wait();
        let place = |start: &str| screen.texts.iter().find(|(text, _)| text.starts_with(start)).unwrap().clone();
        let ((text, facts), (_, end)) = (place("·  "), place(end));
        assert!(facts.right() < end.left(), "{text:?} {facts} {end}");
        screen.hover(facts.center());
        assert!(screen.sees("weaker: 20 – 24 chaos") && screen.sees("12 listed"), "the hint tells what has no place");
        text
    };
    let whole = "·  equal: from 2 div  ·  weaker: 20 – 24 chaos";
    assert_eq!(facts(Status::Done, 0, "just now"), whole);
    assert_eq!(facts(Status::Done, 59 * 60, "59 min ago"), whole, "nothing leaves by itself");
    assert_eq!(facts(Status::Failed("trade answered 400".into()), 0, "not refreshed"), "·  equal: from 2 div");
}

#[test]
fn what_sells_slowly_says_since_when() {
    let mut screen = Screen::with_stones(Settings::default());
    // Five sellers ask this much, and so many of them had waited for so many hours when they were seen a week ago.
    let mut why = |amount: f64, waiting: usize, hours: i64, says: &str| {
        let mut state = screen.state();
        let (rates, settings) = (state.rates.unwrap(), state.settings.clone());
        let result = state.entries[0].result.as_mut().unwrap();
        result.found_at = unix_now() - 7 * 86_400;
        let indexed = |i: usize| Some(result.found_at - if i < waiting { hours * 3600 } else { 60 });
        result.listings.truncate(5);
        for (i, listing) in result.listings.iter_mut().enumerate() {
            let listing = Arc::make_mut(listing);
            (listing.amount, listing.currency, listing.indexed) = (amount, "exalted".into(), indexed(i));
        }
        result.estimate_again(&rates, &settings);
        drop(state);
        screen.frame(vec![Event::PointerGone]);
        screen.wait();
        screen.hover(screen.find(says));
        let (text, place) = screen.texts.iter().find(|(text, _)| text.contains("One that")).unwrap();
        assert!(place.right() < SIZE.x, "what is outside the window is not in this place, so then it ends at the edge");
        text.clone()
    };
    let waits = |ex, time: &str| format!("One that is not worse has been for sale for {ex} ex for {time}, and nobody has bought it.");
    let lower = "\nSo this price is a little lower: the cheapest one is bought first.";
    // For a few hours is not slowly yet, but it tells why the price is not the one of the others.
    let reliable = "Several sellers ask about the same for waystones that are not worse.\n";
    assert_eq!(why(20.0, 2, 5, "Reliable"), reliable.to_string() + &waits(20, "5 hours") + lower);
    assert_eq!(why(20.0, 1, 72, "Sells slowly"), waits(20, "3 days") + lower);
    assert_eq!(why(3.0, 1, 72, "Sells slowly"), waits(3, "3 days"), "it is not lower");
    screen.hover(screen.find("10 d ago"));
    assert!(screen.sees("Nobody has bought it for 3 days"));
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
        screen.frame(vec![wheel(delta)]);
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
    screen.size.y = 646.0;
    screen.wait();
    let last = "The switch for corrupted items is in the settings, on the Search tab.";
    assert!(!screen.sees(last), "there is no room for it");
    let first = "Nobody is selling anything similar right now. Loosen a limit above or turn it off, and search again.";
    screen.hover(screen.find(first));
    screen.frame(vec![wheel(vec2(0.0, -200.0))]);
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
    let mut show = |count: u32, given: [f64; 3], got: [f64; 3]| {
        let mut state = screen.state();
        let settings = state.settings.clone();
        let item = state.entries[0].item.clone();
        let traded = trade::Traded::fixed(given, got);
        let stack = pricing::Stack { count, traded, hours: 1, ..Default::default() };
        let result = pricing::PriceResult::exchanged(&item, stack, &rates, &settings, unix_now());
        state.entries[0].set_result(result, pricing::Conditions::new(&item, None, &settings), &settings);
        state.entries[0].status = Status::Done;
        drop(state);
        screen.wait();
        assert!(screen.sees("One") && screen.sees("All 5") == (count == 5) && !screen.sees("All 1"), "one is not a stack");
        assert_eq!(screen.sees("best") || screen.sees("less than 1"), screen.sees("Difference"));
        (screen.sees("best"), screen.sees("−16.7%"), screen.sees("less than 1"))
    };
    assert_eq!(show(5, [50.0, 20.0, 0.0], [5000.0, 8.0, 0.0]), (true, true, false), "100 ex, or 0.4 div, which is more");
    assert_eq!(show(5, [50.0, 20.0, 0.0], [6000.0, 8.0, 0.0]), (false, false, false), "both are the same");
    assert_eq!(show(5, [50.0, 2.0, 0.0], [5000.0, 8.0, 0.0]), (false, false, false), "two trades may be luck");
    assert_eq!(show(1, [50.0, 20.0, 0.0], [5000.0, 8.0, 0.0]), (true, false, true), "nobody gets 0.4 div");
}

/// No trial gives more than its best one, so a search for more would find nothing.
#[test]
fn a_trial_is_not_asked_for_more_points_than_there_are() {
    for (name, level, most) in [("Djinn Barya", 79, 4), ("Inscribed Ultimatum", 79, 3), ("Djinn Barya", 50, 4)] {
        let mut screen = Screen::new(Settings { details_open: true, ..Settings::default() });
        assert!(screen.state().add(&format!("Item Class: Trial Coins\nRarity: Normal\n{name}\n--------\nArea Level: {level}\n")));
        let id = screen.state().entries[0].id;
        screen.price(id, 20.0);
        let own = screen.state().entries[0].item.measures()[0].1;
        // The tile takes the whole line, and the sign is near its end.
        let plus = Pos2::new(SIZE.x - 30.0, screen.find(&format!("≥ {own}")).y);
        for points in own + 1..own + 6 {
            screen.click_at(plus);
            assert!(screen.sees(&format!("≥ {}", points.min(most))), "{name} {points}: {:?}", screen.texts);
        }
        assert_eq!(screen.sees("Search again"), own != most);
    }
}

/// A stack of three that was exchanged for every currency.
fn with_stack() -> Screen {
    let mut screen = Screen::new(Settings { details_open: true, ..Settings::default() });
    let rates = Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]);
    let mut state = screen.state();
    state.rates = Some(rates);
    assert!(state.add("Item Class: Omen\nRarity: Currency\nOmen of Chance\n--------\nStack Size: 3/10\n"));
    let (item, settings) = (state.entries[0].item.clone(), state.settings.clone());
    let traded = trade::Traded::fixed([50.0, 20.0, 40.0], [5000.0, 8.0, 3000.0]);
    let result = pricing::PriceResult::exchanged(
        &item,
        pricing::Stack { count: 3, traded, hours: 1, ..Default::default() },
        &rates,
        &settings,
        unix_now(),
    );
    state.entries[0].set_result(result, pricing::Conditions::new(&item, None, &settings), &settings);
    state.entries[0].status = Status::Done;
    drop(state);
    screen.wait();
    screen
}

/// What is painted later at the place of this text. If there are several, the first one is that of the details, because
/// they are drawn before the rows.
fn painted_over(screen: &mut Screen, text: &str) -> Vec<Rect> {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen.size)), ..Default::default() };
    let mut output = screen.context.clone().run_ui(input, |ui| screen.app.frame(ui));
    output.textures_delta.clear();
    let is_it = |shape: &Shape| matches!(shape, Shape::Text(drawn) if drawn.galley.text() == text);
    let first = output.shapes.iter().position(|clipped| is_it(&clipped.shape)).unwrap_or_else(|| panic!("{text:?} is not there"));
    let place = output.shapes[first].shape.visual_bounding_rect();
    // A text without letters says that it is everywhere.
    let is_empty = |shape: &Shape| matches!(shape, Shape::Text(drawn) if drawn.galley.text().is_empty());
    let later = output.shapes[first + 1..].iter().filter(|clipped| !is_empty(&clipped.shape));
    let places = later.map(|clipped| clipped.shape.visual_bounding_rect().intersect(clipped.clip_rect));
    places.filter(|rect| rect.is_positive() && rect.intersect(place).is_positive()).collect()
}

/// The details of a tablet the player sells, which has a price too.
fn in_the_shop() -> Screen {
    let mut screen = Screen::new(Settings { account: "Me#1234".into(), ..Settings::default() });
    let mut state = screen.state();
    let (settings, rates) = (state.settings.clone(), Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]));
    state.rates = Some(rates);
    let offer = trade::Offer { id: "1".into(), text: TABLET.into(), amount: 40.0, currency: "exalted".into(), listed_at: None, spot: None };
    state.show_shop(vec![offer], unix_now());
    let entry = &mut state.shop.wares[0].entry;
    let listing = |i: usize| Listing {
        seller: format!("Seller {i}"),
        amount: 20.0 + i as f64,
        currency: "chaos".into(),
        instant: true,
        values: entry.item.measures(),
        ..Listing::default()
    };
    let (result, conditions) = found(&entry.item, (0..12).map(listing), &rates, &settings, 0);
    entry.set_result(result, conditions, &settings);
    entry.status = Status::Done;
    drop(state);
    screen.click("Shop");
    screen.click("Breach Tablet");
    screen
}

const HEIGHTS: [f32; 7] = [540.0, 600.0, 640.0, 690.0, 720.0, 750.0, 820.0];

#[test]
fn a_low_panel_never_hides_the_name_or_the_price() {
    for height in HEIGHTS {
        let mut waits = Screen::with_stones(Settings::default());
        waits.click("Second Stone");
        let all = [
            (Screen::with_stones(Settings::default()), ["Third Stone", "22", "Reliable", "Item Rarity"]),
            (Screen::with_tablet(Settings::default()), ["Planar Challenge", "22", "Reliable", "Uses left"]),
            (with_stack(), ["Omen of Chance", "1.2", "Reliable", "What you get for it"]),
            (in_the_shop(), ["Planar Challenge", "22", "Reliable", "Uses left"]),
            (waits, ["Second Stone", "Queued", "The newest item is priced first", "Second Stone"]),
        ];
        for (mut screen, texts) in all {
            screen.size.y = height;
            screen.wait();
            for text in texts {
                assert_eq!(painted_over(&mut screen, text), [], "{text:?} at {height}");
            }
        }
    }
}

/// The names of the tabs, and that of a limit above them.
#[test]
fn another_tab_moves_nothing_in_a_low_panel() {
    for height in HEIGHTS {
        let mut screen = Screen::with_stones(Settings::default());
        screen.size.y = height;
        screen.wait();
        // There are twelve listings and one modifier, and the tabs are as high as they get.
        screen.scroll(egui::pos2(200.0, screen.find("Listings 12").y), -40.0);
        let picture = screen.texts.clone();
        screen.click("Modifiers 1");
        assert!(screen.sees("Monsters are 15% Armoured"));
        assert_eq!(screen.moved(&picture), Vec::<String>::new(), "at {height}");
        screen.click("Listings 12");
        assert_eq!(screen.moved(&picture), Vec::<String>::new(), "at {height}");
    }
}

#[test]
fn everything_in_the_details_can_be_reached_in_a_low_panel() {
    for height in HEIGHTS {
        let mut of_stone = Screen::with_stones(Settings::default());
        of_stone.click("Modifiers 1");
        let mut of_tablet = Screen::with_tablet(Settings::default());
        of_tablet.click("Modifiers 4");
        let all = [
            (Screen::with_stones(Settings::default()), "31"),
            (Screen::with_tablet(Settings::default()), "31"),
            (of_stone, "Monsters are 15% Armoured"),
            (of_tablet, "Something that was added to the game yesterday"),
            (with_stack(), "chaos"),
            (in_the_shop(), "31"),
        ];
        for (mut screen, last) in all {
            screen.size.y = height;
            screen.wait();
            let footer = height - 74.0;
            screen.scroll(egui::pos2(200.0, footer - 20.0), -3000.0);
            // The one at the bottom, because a row of the list may have the same words.
            let places = screen.texts.iter().filter(|(text, _)| text == last).map(|(_, place)| *place);
            let place = places.max_by(|a, b| a.bottom().total_cmp(&b.bottom())).unwrap_or_else(|| panic!("{last:?} at {height}"));
            assert!(place.height() > 14.0 && place.bottom() < footer, "{last:?} at {height}: {place}");
        }
    }
}
