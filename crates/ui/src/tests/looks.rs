//! Every page in every look, with the longest texts there are.

use super::*;
use net::{Health, Network, RouteStatus, Usage};

/// A route in every state there is, with the longest texts.
fn every_state() -> Network {
    let source = "http://a.very.long.name.of.a.proxy.example.com:8080";
    let later = Instant::now() + Duration::from_secs(3500);
    let down = Health::Down { until: later, why: "this is not an HTTP proxy, or it is out of order".into() };
    let usage = |used, max, period| Usage { max, period, ends: vec![later; used] };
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
            let mut priced = Screen::with_tablet(screen.state().settings.clone());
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
        let output = screen.context.clone().run(input, |context| screen.app.frame(context));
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
