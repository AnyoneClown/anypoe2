//! The Proxies tab, and what the footer says about the network.

use super::*;
use net::{Health, Network, RouteStatus};

#[test]
fn proxies_are_added_and_removed() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Proxies");
    assert!(!screen.sees("Use my own connection too"));
    screen.click(crate::proxies::EXAMPLE);
    screen.frame(vec![Event::Paste("10.0.0.1:80:me:secret\nwrong\nsocks5://10.0.0.2:1080\n".into())]);
    screen.wait();
    screen.click("Add");
    screen.wait();
    let proxies = |screen: &Screen| screen.state().settings.proxies.clone();
    assert_eq!(proxies(&screen), ["http://me:secret@10.0.0.1:80", "socks5://10.0.0.2:1080"]);
    // The wrong line stays to be corrected, and passwords are never shown.
    assert!(screen.sees("wrong") && screen.sees("10.0.0.1:80: loading…"));
    assert!(!screen.texts.iter().any(|(t, _)| t.contains("secret")));
    let unused = vec![("socks5://10.0.0.2:1080".to_string(), "already used by another line")];
    screen.state().network = Network { unused, ..Default::default() };
    screen.wait();
    assert!(screen.sees("10.0.0.2:1080: already used by another line"));

    // It would be lost, so Save waits for a decision.
    assert!(screen.sees("Press Add on the Proxies tab, or clear the field there"));
    screen.click("Save");
    assert!(screen.sees("wrong"));

    // They are in use before the settings are saved, and stay when they are not.
    screen.click("Use my own connection too");
    screen.click("Cancel");
    screen.wait();
    assert!(!screen.state().settings.own_connection && proxies(&screen).len() == 2);

    screen.open_settings("Proxies");
    screen.click("Reset to defaults");
    screen.click("Save");
    screen.wait();
    assert_eq!(proxies(&screen).len(), 2);
    screen.open_settings("Proxies");
    // Nothing brings them back, so one hasty click is not enough.
    let question = "Click again to remove all the proxies and their passwords";
    screen.double_click(screen.find("Remove all"));
    assert!(screen.sees(question) && proxies(&screen).len() == 2);
    screen.time += NOTICE_TIME.as_secs_f64();
    screen.click("Remove all");
    assert_eq!(proxies(&screen).len(), 2, "the first click was too long ago");
    screen.wait();
    screen.click("Remove all");
    assert!(!screen.sees(question));
    // Without proxies the own connection is needed again.
    assert!(proxies(&screen).is_empty() && screen.state().settings.own_connection);

    // More than can be used are not taken.
    screen.click(crate::proxies::EXAMPLE);
    let many: Vec<String> = (0..103).map(|n| format!("10.0.1.{n}:80")).collect();
    screen.frame(vec![Event::Paste(many.join("\n"))]);
    screen.wait();
    screen.click("Add");
    screen.wait();
    assert_eq!(proxies(&screen).len(), 100);
    assert!(screen.sees("Press Add on the Proxies tab, or clear the field there"), "the rest stays in the field");
}

#[test]
fn the_state_of_the_proxies_moves_nothing() {
    let proxies = ["http://10.0.0.1:80", "http://10.0.0.2:80"].map(String::from).to_vec();
    let mut screen = Screen::new(Settings { proxies: proxies.clone(), ..Default::default() });
    screen.open_settings("Proxies");
    let places = |screen: &Screen| ["Check again", "Remove all", "Add"].map(|text| screen.find(text));
    let before = places(&screen);
    let later = Instant::now() + Duration::from_secs(59);
    let down = Health::Down { until: later, why: "no connection".into() };
    for (health, limited_until) in [(Health::Checking, None), (Health::Works, None), (Health::Works, Some(later)), (down, None)] {
        let route = |source: &String| RouteStatus {
            source: source.clone(),
            name: source.trim_start_matches("http://").into(),
            health: health.clone(),
            limited_until,
            usage: Vec::new(),
        };
        screen.state().network = Network { routes: proxies.iter().map(route).collect(), ..Default::default() };
        screen.wait();
        assert!(screen.sees("10.0.0.2:80"));
        assert_eq!(places(&screen), before);
    }
}

#[test]
fn the_footer_tells_what_the_queue_waits_for() {
    let mut screen = Screen::with_stones(Settings::default());
    let later = Instant::now() + Duration::from_secs(59);
    let route = |health, limited_until| RouteStatus {
        source: "http://10.0.0.1:80".into(),
        name: "10.0.0.1:80".into(),
        health,
        limited_until,
        usage: Vec::new(),
    };
    let down = Health::Down { until: later, why: "no connection".into() };
    screen.state().waiting_until = Some(later);
    /// The line without the time at its end.
    fn footer(screen: &mut Screen, routes: Vec<RouteStatus>) -> String {
        screen.state().network = Network { routes, ..Default::default() };
        screen.wait();
        screen.footer()[0].trim_end_matches(|c: char| c.is_ascii_digit() || c == ':').trim_end().to_string()
    }
    let used_up = || route(Health::Works, Some(later));
    assert_eq!(footer(&mut screen, vec![used_up()]), "2 waiting, trade limit");
    assert_eq!(footer(&mut screen, vec![used_up(), route(down.clone(), None)]), "2 waiting, trade limit");
    assert_eq!(footer(&mut screen, vec![route(down.clone(), None)]), "No connection works, next try in");
    assert_eq!(footer(&mut screen, vec![route(Health::Checking, None)]), "2 waiting, checking the proxies");
    assert_eq!(footer(&mut screen, vec![used_up(), route(Health::Checking, None)]), "2 waiting, checking the proxies");
    screen.state().trade_problem = Some("trade answered 503".into());
    assert_eq!(footer(&mut screen, vec![used_up()]), "Trade answered 503, next try in");
    screen.state().waiting_until = None;
    assert_eq!(footer(&mut screen, vec![route(Health::Works, None)]), "Trade answered 503, trying again");
    screen.state().trade_problem = None;
    assert_eq!(footer(&mut screen, vec![route(Health::Works, None)]), "Pricing, 2 left");
    // A hotkey that does not work is no reason for the prices to be late, so it waits for its turn.
    screen.state().game_problem = Some("The game runs as administrator. So it accepts no key presses.".into());
    assert_eq!(footer(&mut screen, vec![route(Health::Works, None)]), "The game runs as administrator", "it comes before the queue");
    screen.state().game_problem = None;
    screen.state().hotkey_problem = Some("Another program is using Ctrl+Q. Close it.".into());
    assert_eq!(footer(&mut screen, vec![route(Health::Works, None)]), "Pricing, 2 left");
    screen.state().entries.iter_mut().for_each(|e| e.status = Status::Done);
    assert_eq!(footer(&mut screen, vec![route(Health::Works, None)]), "Another program is using Ctrl+Q");
    screen.hover(screen.find("Another program is using Ctrl+Q"));
    assert!(screen.sees("Another program is using Ctrl+Q. Close it."));
    screen.state().hotkey_problem = None;
    assert_eq!(footer(&mut screen, vec![route(Health::Works, None)]), "3 waystones");
}
