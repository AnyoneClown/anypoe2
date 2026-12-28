//! The list: its order, what it scrolls to, and that nothing in it moves by itself.

use super::*;
use eframe::egui::pos2;

#[test]
fn a_press_shows_the_item_above_its_details() {
    for compact in [false, true] {
        let mut screen = Screen::new(Settings { compact, ..Default::default() });
        for i in 1..=30 {
            assert!(screen.state().add(&stone(&format!("Stone {i}"))));
        }
        screen.wait();
        for i in [1, 30, 12] {
            // As the hotkey does it: the panel may be drawn before the details open.
            screen.state().pick(i);
            screen.wait();
            screen.app.shared.show_details(true);
            screen.wait();
            let name = format!("Stone {i}");
            assert_eq!(screen.texts.iter().filter(|(text, _)| *text == name).count(), 2, "{name} in the list and in the details");
            screen.app.shared.show_details(false);
            screen.wait();
        }
    }
}

#[test]
fn an_answer_moves_nothing() {
    for compact in [false, true] {
        let mut screen = Screen::with_stones(Settings { compact, ..Default::default() });
        for i in 0..12 {
            assert!(screen.state().add(&stone(&format!("Stone {i}"))));
        }
        assert!(screen.state().add(TABLET));
        screen.wait();
        // The row in the middle is the one the details are about, and then the one on top.
        for name in ["Stone 9", "Breach Tablet"] {
            screen.click(name);
            let (rows, picture) = (screen.rows(), screen.texts.clone());
            // They come from the last one to the first, as in the queue: dear, cheap, and without a price.
            let ids: Vec<u64> = screen.state().entries.iter().map(|e| e.id).collect();
            for (n, id) in ids.into_iter().enumerate() {
                screen.price(id, (n % 3 > 0).then_some(1000.0 / (n * n) as f64));
                assert_eq!(screen.rows(), rows);
                assert_eq!(screen.moved(&picture), Vec::<String>::new(), "after the answer about {id}");
            }
            let mut state = screen.state();
            let settings = state.settings.clone();
            state.rates = Some(Rates::fixed(&[("divine", 50.0), ("chaos", 3.0)]));
            state.apply_settings(settings); // the prices follow the rates
            state.entries.iter_mut().for_each(|e| e.status = Status::Failed("trade answered 400".into()));
            state.trade_problem = Some("no connection (the address was not found)".into());
            state.hotkey_problem = Some("Another program is using Ctrl+Q. Close it.".into());
            state.notify("Something that has to be read");
            drop(state);
            screen.wait();
            assert_eq!(screen.moved(&picture), Vec::<String>::new());
            let mut state = screen.state();
            (state.trade_problem, state.hotkey_problem, state.notice) = (None, None, None);
            state.entries.iter_mut().for_each(|e| (e.status, e.result) = (Status::Pending, None));
            drop(state);
            screen.wait();
        }
    }
}

#[test]
fn the_list_is_sorted_when_the_player_asks_for_it() {
    /// The rows as they are drawn. The list comes after the details, so a name is found there.
    fn rows(screen: &Screen) -> Vec<String> {
        let mut rows = screen.rows();
        rows.sort_by(|a, b| screen.find(a).y.total_cmp(&screen.find(b).y));
        rows
    }
    let mut screen = Screen::with_stones(Settings::default());
    screen.size.y = 1080.0;
    assert!(screen.state().add(&stone("Bad Stone")));
    for (id, ex) in [(1, Some(30.0)), (2, Some(70.0)), (3, Some(50.0)), (4, None)] {
        screen.price(id, ex);
    }
    assert_eq!(rows(&screen), ["Bad Stone", "Third Stone", "Second Stone", "First Stone"]);
    screen.click("Sort");
    assert_eq!(rows(&screen), ["Second Stone", "Third Stone", "First Stone", "Bad Stone"], "what has no price comes last");
    screen.price(1, 500.0);
    assert!(screen.state().add(&stone("New Stone")));
    screen.wait();
    assert_eq!(rows(&screen), ["New Stone", "Second Stone", "Third Stone", "First Stone", "Bad Stone"]);
}

/// The price of all of them alone would read as that of one, and nothing would tell two stacks from each other.
#[test]
fn a_compact_row_tells_how_many_there_are() {
    let mut screen = Screen::new(Settings { compact: true, ..Settings::default() });
    screen.state().rates = Some(Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]));
    let mut width = None;
    for name in ["Regal Orb", "Perfect Orb of Transmutation", "Raven's Reflection"] {
        let text = format!("Item Class: Stackable Currency\nRarity: Currency\n{name}\n--------\nStack Size: 340/5000\n");
        assert!(screen.state().add(&text), "{name}");
        let mut state = screen.state();
        let (settings, item) = (state.settings.clone(), state.entries[0].item.clone());
        let (result, conditions) = match item.good() {
            Some(_) => pricing::testing::exchanged(&item, 40.0, 480.0, &settings),
            None => priced(&item, Some(12.0), &settings),
        };
        state.entries[0].set_result(result, conditions, &settings);
        state.entries[0].status = Status::Done;
        drop(state);
        screen.wait();
        let (_, place) = screen.texts.iter().find(|(text, _)| text == "340 × 12 ex").unwrap_or_else(|| panic!("{:?}", screen.texts));
        let all = screen.state().entries[0].result.as_ref().unwrap().estimate.price.as_ref().unwrap().text();
        assert!(place.right() < screen.find(&all).x - 30.0, "{name}: {place}");
        assert_eq!(place.width(), *width.get_or_insert(place.width()), "{name}: it is whole beside a long name too");
        screen.state().clear();
    }
}

#[test]
fn a_row_tells_why_there_is_no_price() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().entries[1].status = Status::Failed("trade answered 400".into());
    screen.wait();
    screen.hover(screen.find("Failed"));
    assert!(screen.sees("Trade answered 400"));
}

#[test]
fn the_range_below_a_price_is_in_its_currency() {
    let screen = Screen::with_stones(Settings::default());
    assert!(screen.sees("22") && screen.sees("20 – 24 chaos"), "{:?}", screen.texts);
}

#[test]
fn the_keys_of_an_empty_list_stand_beside_what_they_do() {
    let screen = Screen::new(Settings::default());
    let keys: Vec<Rect> = screen.texts.iter().filter(|(text, _)| text == "Q" || text == "E").map(|(_, place)| *place).collect();
    let words =
        ["price the item under the cursor", "add up the prices in the inventory", "show or hide this panel"].map(|text| screen.find(text));
    assert_eq!(keys.len(), 3);
    assert!(keys.iter().all(|key| (key.center().x - keys[0].center().x).abs() < 0.5), "all end at the same place: {keys:?}");
    for (key, words) in keys.iter().zip(words) {
        assert!((key.center().y - words.y).abs() < 1.5, "{key} {words}");
    }
}

/// Without the mouse over it, because nobody looks for more where nothing tells that there is some.
#[test]
fn a_list_that_goes_on_below_the_edge_shows_it() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.app.shared.show_details(false);
    let has_bar = |screen: &mut Screen| {
        screen.wait();
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen.size)), ..Default::default() };
        let mut output = screen.context.clone().run_ui(input, |ui| screen.app.frame(ui));
        output.textures_delta.clear();
        output.shapes.iter().any(|clipped| match &clipped.shape {
            Shape::Rect(bar) => bar.rect.right() > SIZE.x - 3.0 && bar.rect.width() < 8.0 && bar.fill.a() > 0,
            _ => false,
        })
    };
    assert!(!has_bar(&mut screen), "three rows need none");
    for i in 0..20 {
        assert!(screen.state().add(&stone(&format!("Stone {i}"))));
    }
    assert!(has_bar(&mut screen));
}

#[test]
fn the_list_begins_at_the_same_place_whatever_is_in_it() {
    let mut screen = Screen::new(Settings::default());
    let above = screen.find("Monster Rarity");
    let mut first = None;
    for (text, name) in [(TABLET, "Breach Tablet"), (&stone("First Stone"), "First Stone"), (TABLET, "Breach Tablet")] {
        assert!(screen.state().add(text));
        screen.wait();
        assert_eq!(screen.find("Monster Rarity"), above);
        assert_eq!(screen.find(name).y, *first.get_or_insert(screen.find(name).y));
        screen.state().clear();
        screen.wait();
    }
}

#[test]
fn the_list_scrolls_only_to_what_the_player_has_picked() {
    let mut screen = Screen::with_stones(Settings::default());
    for i in 0..20 {
        assert!(screen.state().add(&stone(&format!("Stone {i}"))));
    }
    screen.wait();
    assert!(screen.sees("Stone 19") && !screen.sees("First Stone"));
    // The player looks at the end of the list, and nothing pulls it back.
    screen.frame(vec![Event::PointerMoved(screen.find("Stone 19"))]);
    for _ in 0..100 {
        let delta = vec2(0.0, -30.0);
        screen.frame(vec![wheel(delta)]);
    }
    screen.wait();
    let count = |screen: &Screen, name: &str| screen.texts.iter().filter(|(text, _)| text == name).count();
    screen.click("Sort");
    assert_eq!(count(&screen, "Stone 19"), 1, "the selected one is only in the details");
    let picture = screen.texts.clone();
    assert!(screen.sees("First Stone") && !screen.sees("Stone 18"));
    for id in [23, 1, 10] {
        screen.price(id, 40.0);
        assert_eq!(screen.moved(&picture), Vec::<String>::new());
    }
    // The next one is selected when it leaves, and stays selected when it comes back.
    screen.state().remove(23);
    screen.wait();
    let selected = screen.state().selected().unwrap().item.name.clone();
    assert_eq!(count(&screen, &selected), 1);
    screen.click("Undo");
    assert_eq!((count(&screen, &selected), screen.rows().len()), (1, 23));
    // Something was pressed in the game: a new one, and one from the list again.
    for (name, other) in [("New Stone", "First Stone"), ("First Stone", "New Stone"), ("New Stone", "First Stone")] {
        assert!(screen.state().add(&stone(name)));
        screen.wait();
        assert_eq!((count(&screen, name), count(&screen, other)), (2, 0), "in the list and in the details");
    }
    // Pressed again, it comes into sight again.
    let elsewhere = |screen: &mut Screen| {
        screen.frame(vec![Event::PointerMoved(pos2(200.0, 150.0))]);
        for _ in 0..100 {
            let delta = vec2(0.0, -30.0);
            screen.frame(vec![wheel(delta)]);
        }
        screen.wait();
        count(screen, "New Stone")
    };
    assert_eq!(elsewhere(&mut screen), 1);
    assert!(screen.state().add(&stone("New Stone")));
    screen.wait();
    assert_eq!(count(&screen, "New Stone"), 2);
}

#[test]
fn a_row_at_the_lower_edge_is_not_hidden_by_its_details() {
    let mut screen = Screen::with_stones(Settings::default());
    for i in 0..20 {
        assert!(screen.state().add(&stone(&format!("Stone {i}"))));
    }
    screen.wait();
    screen.click("Stone 19"); // the details are closed, and there is more room for the list
    let last = screen.texts.iter().rev().find(|(text, _)| text.starts_with("Stone ")).unwrap().0.clone();
    screen.click(&last);
    assert_eq!(screen.texts.iter().filter(|(text, _)| *text == last).count(), 2, "{last} is in the list and in the details");
}

/// Its price comes from a search, but a stack of it is counted like one of currency.
#[test]
fn what_is_sold_only_on_trade_is_a_row_like_any_other() {
    let mut screen = Screen::with_stones(Settings::default());
    let text = "Item Class: Map Fragments\nRarity: Normal\nRaven's Reflection\n--------\nStack Size: 3/10\n";
    assert!(screen.state().add(text));
    screen.wait();
    assert!(screen.sees("Raven's Reflection") && screen.sees("Queued"));
    let id = screen.state().entries[0].id;
    screen.price(id, 40.0);
    let price = screen.state().entries[0].price_ex();
    assert_eq!(price, Some(120.0), "the sellers ask for one");
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("3 × 40")), "{:?}", screen.texts);
    assert!(screen.sees("Sold only on the trade site"));
    // What the others ask is told for one too.
    assert!(screen.texts.iter().any(|(text, _)| text.contains("1 seller at 40 ex")), "{:?}", screen.texts);
    screen.asked();
    screen.click("Note");
    assert_eq!(screen.asked(), ["copy ~b/o 40 exalted"]);
    assert!(screen.state().add(&text.replace("Stack Size: 3/10", "Can be used in a Map Device")));
    screen.wait();
    assert!(!screen.sees("No bonuses"));
}
