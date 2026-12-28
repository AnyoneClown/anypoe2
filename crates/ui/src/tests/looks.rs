//! Every page in every look, with the longest texts there are.

use super::*;
use net::{Health, Network, RouteStatus, Usage};

/// A route in every state there is, with the longest texts.
fn every_state() -> Network {
    let source = "http://a.very.long.name.of.a.proxy.example.com:8080";
    let later = Instant::now() + Duration::from_secs(3500);
    let down = Health::Down { until: later, why: "this is not an HTTP proxy, or it is out of order".into() };
    let usage = |used, max, period| Usage { max, allowed: max, period, ends: vec![later; used] };
    let usage = vec![usage(5, 5, 10), usage(599, 600, 21600)];
    let route = |source: &str, health, limited_until, usage| RouteStatus {
        source: source.into(),
        name: if source.is_empty() { "Your own connection".into() } else { source[7..].into() },
        health,
        limited_until,
        usage,
    };
    let list = "https://example.com/list";
    let routes = vec![
        route("", Health::Works, Some(later), usage.clone()),
        route(source, down, None, usage),
        route(list, Health::Checking, None, Vec::new()),
        route(list, Health::Works, None, Vec::new()),
    ];
    Network { routes, failed_lists: vec![(list.into(), "the address was not found".into())], unused: Vec::new() }
}

/// egui writes a warning over the panel when two widgets have the same id, and a text that is too
/// wide is cut off by the edge.
#[test]
fn every_page_fits_in_every_look() {
    for compact in [false, true] {
        for (theme, height) in [(ThemeName::Ember, 820.0), (ThemeName::Slate, 540.0), (ThemeName::Abyss, 1400.0)] {
            let mut warn_mods = std::collections::BTreeSet::new();
            warn_mods.insert("Monsters are #% Armoured".to_string());
            let proxies = vec!["http://a.very.long.name.of.a.proxy.example.com:8080".into(), "https://example.com/list".into()];
            let mut screen = Screen::with_stones(Settings { compact, theme, warn_mods, proxies, ..Default::default() });
            screen.state().network = every_state();
            screen.size.y = height;
            screen.wait();
            let mut pages = vec![screen.texts.clone()];
            screen.click("Modifiers 1");
            pages.push(screen.texts.clone());
            // Every type of tablets, and the longest names of their modifiers.
            for tablet in item::table::types() {
                assert!(screen.state().add(&TABLET.replace("Breach Tablet", tablet.name())));
            }
            screen.wait();
            pages.push(screen.texts.clone());
            let settings = screen.state().settings.clone();
            let mut priced = Screen::with_tablet(settings);
            priced.size.y = height;
            priced.wait();
            pages.push(priced.texts.clone());
            priced.click("Modifiers 4");
            pages.push(priced.texts.clone());
            for tab in ["Search", "Pricing", "Panel", "Hotkeys", "Proxies"] {
                screen.open_settings(tab);
                pages.push(screen.texts.clone());
            }
            for (text, place) in pages.iter().flatten() {
                assert!(!text.contains("use of"), "{text}");
                assert!(place.left() >= 0.0 && place.right() <= SIZE.x - 4.0, "{text:?} at {place:?}");
            }
        }
    }
}

/// On the first start this is all there is to tell what to do.
#[test]
fn the_empty_page_has_room_for_everything() {
    for compact in [false, true] {
        for height in [540.0, 820.0, 1400.0] {
            let mut screen = Screen::new(Settings { compact, ..Settings::default() });
            screen.size.y = height;
            screen.wait();
            let place = |text: &str| screen.texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text:?} at {height}")).1;
            let lines = [
                "Pack Size",
                "Nothing to price yet",
                "One press adds a waystone, a tablet, currency, a rare or a unique item.",
                "Hold the hotkey and move over waystones and tablets to price all of them.",
                "price the item under the cursor",
                "add up the prices in the inventory",
                "show or hide this panel",
                "Waiting for Path of Exile 2",
                "The game has to be in Windowed Fullscreen.",
            ];
            let places = lines.map(place);
            assert!(places.windows(2).all(|two| two[0].bottom() <= two[1].top()), "{height}: {places:?}");
            // The line with the messages is above the buttons.
            assert!(places[8].bottom() + 4.0 < place("Sort").top() - 26.0, "{height}: {places:?} {}", place("Sort"));
            assert!(places.iter().all(|place| place.left() >= 0.0 && place.right() <= SIZE.x), "{places:?}");
            assert!(places.iter().all(|place| place.height() > 11.0 && place.height() < 32.0), "nothing is cut or has two lines");
        }
    }
    for hotkey_add in ["", "Ctrl+Shift+W", "Alt+W"] {
        let screen = Screen::new(Settings { hotkey_add: hotkey_add.into(), ..Settings::default() });
        assert!(!screen.texts.iter().any(|(text, _)| text.starts_with("Hold the hotkey")), "{hotkey_add:?} cannot be held");
    }
}

/// They are in the middle, and do not run from one edge of the panel to the other.
#[test]
fn the_words_of_an_empty_page_keep_away_from_the_edges() {
    let mut screen = Screen::new(Settings { account: "Me#1234".into(), ..Settings::default() });
    let look = |screen: &mut Screen, beginning: &str| {
        screen.wait();
        let found = screen.texts.iter().find(|(text, _)| text.starts_with(beginning));
        let place = found.unwrap_or_else(|| panic!("{beginning:?} is missing: {:?}", screen.texts)).1;
        assert!(place.width() <= 340.0 && (place.center().x - SIZE.x / 2.0).abs() < 2.0, "{beginning:?}: {place}");
    };
    screen.click("Shop");
    look(&mut screen, "The check tells");
    screen.click("Sales");
    look(&mut screen, "Trade does not tell");
    screen.click("For sale");
    screen.state().settings.account.clear();
    look(&mut screen, "Write the name of your account");
    screen.click("Maps");
    look(&mut screen, "The maps are counted from the log");
}

/// Whoever goes through the panel with Tab sees what Space and Enter would do.
#[test]
fn every_stop_of_the_keyboard_is_marked() {
    for modifiers in [None, Some("Modifiers 1"), Some("Modifiers 4")] {
        let settings = Settings::default();
        let mut screen = if modifiers == Some("Modifiers 4") { Screen::with_tablet(settings) } else { Screen::with_stones(settings) };
        if let Some(tab) = modifiers {
            screen.click(tab);
        }
        screen.state().entries[0].priced_at = Some(unix_now() - 3600);
        let mut stops = 0;
        for _ in 0..40 {
            screen.key(Key::Tab, Modifiers::NONE);
            let Some(place) = screen.context.memory(|m| m.focused()).and_then(|id| screen.context.read_response(id)) else { continue };
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), ..Default::default() };
            let mut output = screen.context.clone().run_ui(input, |ui| screen.app.frame(ui));
            output.textures_delta.clear();
            if place.rect.height() == TITLE_HEIGHT && place.rect.width() == SIZE.x {
                continue; // the panel is dragged by its title, and no key does that
            }
            let is_row = place.rect.width() == SIZE.x;
            let is_mark = |shape: &Shape| {
                let Shape::Rect(shape) = shape else { return false };
                let is_accent = crate::theme::THEMES.iter().any(|t| [t.accent, t.accent.gamma_multiply(0.8)].contains(&shape.stroke.color));
                is_accent && shape.rect.intersects(place.rect) && (shape.stroke.width == 1.5 || is_row && shape.rect.height() > 40.0)
            };
            assert!(output.shapes.iter().any(|clipped| is_mark(&clipped.shape)), "nothing marks {}", place.rect);
            stops += 1;
        }
        assert!(stops > 30, "{stops}");
    }
}

const BACK: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };

/// Or Space and Enter would change something that nobody sees.
#[test]
fn whatever_the_keyboard_comes_to_is_in_sight() {
    let regexes: Vec<_> = (0..20).map(|n| settings::SavedRegex::new("", &format!("tier {n}")).unwrap()).collect();
    let proxies: Vec<_> = (0..12).map(|n| format!("http://1.2.3.{n}:8080")).collect();
    let of = |page: &str| {
        let mut screen = Screen::with_tablet(Settings { regexes: regexes.clone(), proxies: proxies.clone(), ..Settings::default() });
        screen.size.y = 690.0;
        match page {
            "Prices" => (0..12).for_each(|n| assert!(screen.state().add(&stone(&format!("Stone {n}"))))),
            "Regex" | "Modifiers 4" => screen.click(page),
            _ => screen.open_settings(page),
        }
        screen.wait();
        screen
    };
    std::thread::scope(|scope| {
        for (page, least) in [("Prices", 25), ("Modifiers 4", 25), ("Regex", 25), ("Search", 20), ("Panel", 25), ("Proxies", 25)] {
            scope.spawn(move || {
                assert!(of(page).stops(Key::Tab, Modifiers::NONE) >= least, "{page}");
                assert!(of(page).stops(Key::Tab, BACK) >= least, "{page}");
                let mut screen = of(page);
                screen.key(Key::Tab, Modifiers::NONE);
                screen.stops(Key::ArrowDown, Modifiers::NONE);
            });
        }
    });
}

/// Only the key that brings the keyboard somewhere scrolls to that place.
#[test]
fn nobody_is_pulled_back_to_where_the_keyboard_is() {
    let mut screen = Screen::new(Settings::default());
    screen.size.y = 690.0;
    screen.has_keyboard = Some(true);
    screen.open_settings("Search");
    let (first, switch) = ("What to search", "Accept weaker ones when there are too few");
    (0..20).for_each(|_| screen.key(Key::Tab, Modifiers::NONE));
    assert!(!screen.sees(first), "{:?}", screen.texts);
    screen.scroll(Pos2::new(200.0, 400.0), 2000.0);
    assert!(screen.sees(first), "{:?}", screen.texts);
    let picture = screen.texts.clone();
    // The game is clicked, and then a switch in the panel.
    for has_keyboard in [false, true] {
        screen.has_keyboard = Some(has_keyboard);
        screen.wait();
    }
    screen.click(switch);
    assert_eq!(screen.moved(&picture), Vec::<String>::new());
}

/// New fonts are there only from the next pass on, so the first picture with such a name needs two of them.
#[test]
fn a_name_in_an_asian_language_is_readable_at_once() {
    if paint::system_fonts().len() < 4 {
        return; // not every Windows has all of them
    }
    let mut screen = Screen::new(Settings::default());
    for (name, letters) in [("고요한", 3), ("換界石", 3), ("ウェイス", 4)] {
        assert!(screen.state().add(&stone(name)));
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), ..Default::default() };
        let mut output = screen.context.clone().run_ui(input, |ui| screen.app.frame(ui));
        output.textures_delta.clear();
        let drawn = output.shapes.iter().find_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.text() == name => Some(&text.galley.rows[0].glyphs),
            _ => None,
        });
        // A letter that no font has is drawn as the same sign every time.
        let places: std::collections::HashSet<_> = drawn.unwrap().iter().map(|glyph| glyph.uv_rect.min).collect();
        assert_eq!(places.len(), letters, "{name}");
    }
}

/// The prices over the items of the game are looked over again after every change of the state.
#[test]
fn a_frame_changes_nothing_by_itself() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().notify("Something to read");
    let before = screen.app.shared.revision();
    screen.wait();
    assert!(screen.sees("Something to read"));
    screen.hover(screen.find("First Stone"));
    assert_eq!(screen.app.shared.revision(), before);
}
