//! The interface without a window: every test clicks on the text it sees, like a person.

use super::*;
use crate::app::Status;
use crate::item::Measure;
use crate::net::{Health, Network, RouteStatus, Usage};
use crate::pricing::testing::{priced, wanting, IDLE_MODS};
use crate::pricing::{estimate, Conditions, PriceResult, QuerySpec};
use crate::settings::{Choice, ListingStatus, Settings};
use crate::trade::{unix_now, Listing, Rates};
use eframe::egui::pos2;
use eframe::egui::{Event, Key, Modifiers, PointerButton, RawInput, Shape};

const SIZE: egui::Vec2 = vec2(460.0, 820.0);

/// Three modifiers that trade knows and one that it does not.
const TABLET: &str = "Item Class: Tablet\nRarity: Rare\nPlanar Challenge\nBreach Tablet\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\nAdds an Otherworldly Breach to a Map\n7 uses remaining\n--------\n{ Prefix Modifier }\n20(15-25)% increased Pack Size in Map\n{ Prefix Modifier }\nRunic Monsters in your Maps are Duplicated\n{ Suffix Modifier }\nRerolling Favours at Ritual Altars in Map costs 20(30-20)% reduced Tribute\n{ Suffix Modifier }\nSomething that was added to the game yesterday\n";

struct Screen {
    app: App,
    context: egui::Context,
    /// Every text on the screen and the visible part of its place.
    texts: Vec<(String, Rect)>,
    time: f64,
    size: egui::Vec2,
    /// The panel has asked to be closed.
    is_closed: bool,
}

impl Screen {
    fn new(settings: Settings) -> Self {
        let context = egui::Context::default();
        let app = App::new(Shared::new(settings), &context);
        let mut screen = Self { app, context, texts: Vec::new(), time: 0.0, size: SIZE, is_closed: false };
        screen.wait();
        screen
    }

    /// Three waystones, the last one with a price and one dangerous modifier. Its details are open.
    fn with_stones(settings: Settings) -> Self {
        let mut screen = Self::new(Settings { details_open: true, ..settings });
        let mut state = screen.app.shared.lock();
        state.leagues = vec!["Standard".into(), "Hardcore".into()];
        for name in ["First Stone", "Second Stone", "Third Stone"] {
            assert!(state.add(&stone(name)));
        }
        let rates = Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)]);
        let listing = |i: usize| Listing {
            seller: format!("Seller {i}"),
            amount: 20.0 + i as f64,
            currency: "chaos".into(),
            indexed: Some(unix_now() - 60 * i as i64),
            instant: true,
            corrupted: false,
            values: [42, 20, 0, 0, 0].into_iter().enumerate().map(|(i, value)| (Measure::Property(i), value)).collect(),
        };
        let listings: Vec<Arc<Listing>> = (0..12).map(listing).map(Arc::new).collect();
        let settings = state.settings.clone();
        let entry = &mut state.entries[0];
        let conditions = Conditions::new(&entry.item, None, &settings);
        let result = PriceResult {
            spec: QuerySpec::new(&entry.item, 100, 0, &settings),
            url: String::new(),
            total: Some(12),
            stage: 0,
            own: Vec::new(),
            estimate: estimate(&listings, &[], &rates, &settings, 0),
            listings: listings.clone(),
            found_at: Instant::now(),
        };
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
        state.rates = Some(rates);
        drop(state);
        screen.wait();
        screen
    }

    /// The same with a rare tablet on top, which has a price too.
    fn with_tablet(settings: Settings) -> Self {
        let mut screen = Self::with_stones(settings);
        let mut state = screen.app.shared.lock();
        assert!(state.add(TABLET));
        let (rates, settings) = (state.rates.unwrap(), state.settings.clone());
        let entry = &mut state.entries[0];
        let listing = |i: usize| Listing {
            seller: format!("Seller {i}"),
            amount: 20.0 + i as f64,
            currency: "chaos".into(),
            indexed: None,
            instant: false,
            corrupted: true,
            values: entry.item.measures(),
        };
        let listings: Vec<Arc<Listing>> = (0..12).map(listing).map(Arc::new).collect();
        let conditions = Conditions::new(&entry.item, None, &settings);
        let result = PriceResult {
            spec: QuerySpec::new(&entry.item, 90, 1, &settings),
            own: QuerySpec::new(&entry.item, 100, 0, &settings).limits,
            url: String::new(),
            total: Some(12),
            stage: 1,
            estimate: estimate(&listings, &[], &rates, &settings, 1),
            listings,
            found_at: Instant::now(),
        };
        entry.set_result(result, conditions, &settings);
        // While anything is queued, the footer tells about that instead of the number of items.
        state.entries.iter_mut().for_each(|entry| entry.status = Status::Done);
        drop(state);
        screen.wait();
        screen
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let modifiers = events.iter().find_map(|e| if let Event::Key { modifiers, .. } = e { Some(*modifiers) } else { None });
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            modifiers: modifiers.unwrap_or_default(),
            events,
            ..Default::default()
        };
        // As the window library does it.
        eframe::App::raw_input_hook(&mut self.app, &self.context, &mut input);
        let output = self.context.clone().run(input, |context| self.app.frame(context));
        let mut commands = output.viewport_output.values().flat_map(|viewport| &viewport.commands);
        self.is_closed |= commands.any(|command| *command == egui::ViewportCommand::Close);
        self.texts.clear();
        for clipped in output.shapes {
            self.collect(&clipped.shape, clipped.clip_rect);
        }
    }

    fn collect(&mut self, shape: &Shape, clip: Rect) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| self.collect(s, clip)),
            Shape::Text(text) => {
                let visible = text.galley.rect.translate(text.pos.to_vec2()).intersect(clip);
                if visible.is_positive() {
                    self.texts.push((text.galley.text().to_string(), visible));
                }
            }
            _ => {}
        }
    }

    /// Lets the panel settle after a change, and then nobody clicks for a moment.
    fn wait(&mut self) {
        for _ in 0..3 {
            self.frame(Vec::new());
        }
        self.time += DOUBLE_CLICK;
    }

    /// The texts that are at another place than in the picture before. Those that are not in both of
    /// them, or are there several times, do not count, and neither does the footer: it has other news.
    fn moved(&self, before: &[(String, Rect)]) -> Vec<String> {
        let footer = self.footer();
        let place = |texts: &[(String, Rect)], text: &str| {
            let mut places = texts.iter().filter(|(t, _)| t == text).map(|(_, r)| r.min);
            places.next().filter(|_| places.next().is_none())
        };
        let is_moved = |text: &String| place(before, text).zip(place(&self.texts, text)).is_some_and(|(old, new)| old != new);
        let texts = self.texts.iter().map(|(text, _)| text).filter(|text| !footer.contains(text));
        texts.filter(|text| is_moved(text)).cloned().collect()
    }

    /// The line above the buttons, from left to right.
    fn footer(&self) -> Vec<String> {
        let buttons = self.find("Sort").y;
        let mut line: Vec<_> = self.texts.iter().filter(|(_, r)| (buttons - 40.0..buttons - 14.0).contains(&r.center().y)).collect();
        line.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        line.into_iter().map(|(text, _)| text.clone()).collect()
    }

    /// What they say about each of the waystones in these tests, below its name.
    fn shows_details(&self) -> bool {
        self.texts.iter().any(|(text, _)| text.starts_with("Tier 15"))
    }

    /// Trade has answered.
    fn price(&mut self, id: u64, ex: impl Into<Option<f64>>) {
        let mut state = self.state();
        let settings = state.settings.clone();
        let entry = state.entries.iter_mut().find(|e| e.id == id).unwrap();
        let (result, conditions) = priced(&entry.item, ex.into(), &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
        drop(state);
        self.wait();
    }

    fn sees(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t == text)
    }

    #[track_caller]
    fn find(&self, text: &str) -> Pos2 {
        let place = self.texts.iter().rev().find(|(t, _)| t == text);
        place
            .unwrap_or_else(|| panic!("{text:?} is not on the screen: {:?}", self.texts.iter().map(|t| &t.0).collect::<Vec<_>>()))
            .1
            .center()
    }

    #[track_caller]
    fn click(&mut self, text: &str) {
        self.click_at(self.find(text));
    }

    fn click_at(&mut self, pos: Pos2) {
        self.press_button(pos, PointerButton::Primary);
    }

    /// Points at something for long enough to see its hint.
    fn hover(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        (0..20).for_each(|_| self.frame(Vec::new()));
    }

    /// The second click comes 0.2 seconds after the first one, and by then the panel has been drawn anew.
    fn quick_clicks(&mut self, places: [Pos2; 2]) {
        for pos in places {
            self.frame(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
            }
            self.frame(Vec::new());
        }
        self.wait();
    }

    fn double_click(&mut self, pos: Pos2) {
        self.quick_clicks([pos, pos]);
    }

    fn press_button(&mut self, pos: Pos2, button: PointerButton) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]);
        }
        self.wait();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        self.wait();
    }

    fn state(&self) -> crate::app::LockedState<'_> {
        self.app.shared.lock()
    }

    /// The names of the waystones and the tablets from top to bottom.
    fn rows(&self) -> Vec<String> {
        self.state().shown().iter().map(|e| e.item.name.clone()).collect()
    }

    fn open_settings(&mut self, tab: &str) {
        self.app.apply(&self.context.clone(), Action::OpenSettings);
        self.wait();
        self.click(tab);
    }
}

fn stone(name: &str) -> String {
    format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nItem Rarity: +42%\nPack Size: +20%\n--------\n{{ Prefix Modifier }}\nMonsters are 15(10-20)% Armoured\n")
}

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
fn a_double_click_only_opens_the_details() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Third Stone");
    screen.size.y = 540.0;
    screen.wait();
    for name in ["First Stone", "Second Stone", "Third Stone"] {
        let settings = screen.state().settings.clone();
        screen.double_click(screen.find(name));
        assert!(screen.shows_details(), "the second click has not closed them");
        assert_eq!(screen.state().settings, Settings { details_open: true, ..settings }, "and has hit nothing else");
        screen.click(name);
        assert!(!screen.shows_details(), "a later click counts");
    }
    screen.click("Third Stone");
    screen.double_click(screen.find("Second Stone"));
    assert!(screen.shows_details(), "they are about another item now");
    assert_eq!(screen.state().selected, Some(2));
    screen.double_click(screen.find("Second Stone"));
    assert!(!screen.shows_details(), "the second click has not opened them again");
}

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
fn a_double_click_removes_only_one() {
    let mut screen = Screen::with_stones(Settings::default());
    // The button has no text. It is on the right of the name in the details.
    let y = screen.texts.iter().filter(|(text, _)| text == "Third Stone").map(|(_, r)| r.center().y).fold(0.0, f32::max);
    let trash = pos2(SIZE.x - 51.0, y);
    screen.double_click(trash);
    assert_eq!(screen.rows(), ["Second Stone", "First Stone"]);
    screen.click_at(trash);
    assert_eq!(screen.rows(), ["First Stone"], "a later click removes the next one");

    // Rows are removed one after another without moving the mouse, as quickly as the player likes.
    let mut screen = Screen::with_stones(Settings::default());
    let row = screen.find("Third Stone");
    screen.frame(vec![Event::PointerMoved(row)]);
    for _ in 0..2 {
        for pressed in [true, false] {
            screen.frame(vec![Event::PointerButton { pos: row, button: PointerButton::Middle, pressed, modifiers: Modifiers::NONE }]);
        }
        screen.frame(Vec::new());
    }
    assert_eq!(screen.rows(), ["First Stone"]);

    let mut screen = Screen::new(Settings {
        proxies: ["http://10.0.0.1:80", "http://10.0.0.2:80", "http://10.0.0.3:80"].map(String::from).to_vec(),
        ..Default::default()
    });
    screen.open_settings("Proxies");
    screen.double_click(pos2(SIZE.x - 27.0, screen.find("10.0.0.1:80: loading…").y));
    assert_eq!(screen.state().settings.proxies, ["http://10.0.0.2:80", "http://10.0.0.3:80"]);

    let marks = ["Monsters are #% Armoured", "Monsters have #% more Life", "Players are Cursed"].map(String::from);
    let mut screen = Screen::new(Settings { warn_mods: marks.clone().into(), ..Default::default() });
    screen.open_settings("Search");
    screen.size.y = 1400.0;
    screen.wait();
    screen.double_click(pos2(screen.find("Remove").x, screen.find(&marks[0]).y));
    assert!(screen.state().settings.warn_mods.iter().eq(&marks[1..]));
}

#[test]
fn a_quick_click_somewhere_else_counts() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Third Stone");
    screen.quick_clicks([screen.find("Second Stone"), screen.find("First Stone")]);
    assert!(screen.shows_details());
    assert_eq!(screen.state().selected, Some(1), "the list was not deaf to the second one");
}

#[test]
fn a_double_click_only_closes_the_settings() {
    let mut screen = Screen::new(Settings::default());
    let cross = pos2(SIZE.x - 17.0, 17.0);
    screen.open_settings("Panel");
    screen.double_click(cross);
    assert!(screen.sees("Nothing to price yet") && !screen.is_closed, "without a list the program would have ended");

    let mut screen = Screen::with_stones(Settings::default());
    screen.price(1, 500.0);
    let rows = screen.rows();
    for button in ["Save", "Cancel"] {
        screen.open_settings("Panel");
        screen.double_click(screen.find(button));
        assert!(screen.sees("Third Stone"));
        assert_eq!(screen.rows(), rows, "the list has not been sorted");
    }
    // After Cancel everything is where it was, so a quick click on something else counts.
    let (row, clear) = (screen.find("Third Stone"), screen.find("Clear"));
    assert!(screen.shows_details());
    screen.open_settings("Panel");
    screen.quick_clicks([screen.find("Cancel"), row]);
    assert!(!screen.shows_details());
    // When the panel gets another size, the same point of the screen is another one of the panel.
    screen.open_settings("Panel");
    screen.quick_clicks([screen.find("Save"), clear]);
    assert_eq!(screen.rows(), rows);
    // After a key, a click is just a click, also where the mouse was at that moment.
    screen.open_settings("Panel");
    screen.frame(vec![Event::PointerMoved(clear)]);
    let key = Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    screen.frame(vec![key]);
    screen.click_at(clear);
    assert!(screen.sees("Nothing to price yet"));
    screen.click("Undo");
    assert_eq!(screen.rows(), rows);
    // Under the button that opens them there is nothing to press, and they stay open.
    screen.double_click(pos2(SIZE.x - 85.0, 17.0));
    assert!(screen.sees("Save"));
}

#[test]
fn a_double_click_only_chooses_from_a_list() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Search");
    let mut wanted = Settings::default();
    for (choice, label) in ListingStatus::ALL {
        // The first one opens the list, and it does not close at once.
        screen.double_click(screen.find(wanted.listing_status.label()));
        screen.double_click(screen.find(label));
        wanted.listing_status = *choice;
        assert_eq!(screen.app.settings.as_ref().unwrap().draft, wanted, "nothing below {label:?} has been pressed");
    }
    // The first one closes the list that is open and opens another.
    let label = wanted.listing_status.label();
    screen.click("Any time");
    screen.double_click(screen.find(label));
    let (_, other) = ListingStatus::ALL.iter().find(|(_, other)| *other != label).unwrap();
    assert!(!screen.sees("Last hour") && screen.sees(other));
}

#[test]
fn a_double_click_is_one_click_however_long_a_frame_takes() {
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    // How many of its four events come together, one frame after another.
    for frames in [&[1, 1, 1, 1][..], &[1, 2, 1], &[2, 2], &[2, 1, 1], &[3, 1], &[1, 3], &[4]] {
        let mut screen = Screen::with_stones(Settings::default());
        screen.click("Third Stone");
        assert!(!screen.shows_details());
        let double_click = |screen: &mut Screen, pos: Pos2| {
            let mut events = [true, false, true, false].map(|pressed| button(pos, pressed)).into_iter();
            screen.frame(vec![Event::PointerMoved(pos)]);
            for together in frames {
                screen.time += if *together > 1 { 0.5 } else { 0.0 };
                screen.frame(events.by_ref().take(*together).collect());
            }
            screen.wait();
        };
        let row = screen.find("Second Stone");
        double_click(&mut screen, row);
        assert!(screen.shows_details(), "{frames:?}");
        let y = screen.texts.iter().filter(|(text, _)| text == "Second Stone").map(|(_, r)| r.center().y).fold(0.0, f32::max);
        double_click(&mut screen, pos2(SIZE.x - 51.0, y));
        assert_eq!(screen.rows(), ["Third Stone", "First Stone"], "{frames:?}");
        // Two clicks on different things are two clicks.
        let [undo, sort] = ["Undo", "Clear"].map(|text| screen.find(text));
        screen.frame(vec![Event::PointerMoved(undo), button(undo, true), button(undo, false), button(sort, true), button(sort, false)]);
        screen.wait();
        assert!(screen.sees("Nothing to price yet"));
        screen.click("Undo");
        assert_eq!(screen.rows(), ["Third Stone", "Second Stone", "First Stone"], "the first one counted too");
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

#[test]
fn the_hint_tells_how_many_are_searched_for_again() {
    let mut screen = Screen::with_stones(Settings::default());
    let place = |screen: &Screen| screen.texts.iter().find(|(text, _)| text == "Reprice").unwrap().1;
    let before = place(&screen);
    let mut hint = |status: Status, wanted: &str| {
        screen.state().entries.iter_mut().skip(1).for_each(|e| e.status = status.clone());
        screen.wait();
        assert_eq!(place(&screen), before, "{status:?}");
        screen.hover(before.center());
        assert!(screen.sees(wanted), "{status:?}");
    };
    hint(Status::Pending, "Search again for items with an old price or a failed search");
    hint(Status::Failed("trade answered 400".into()), "Search again for 2 waystones with an old price or a failed search");
    screen.state().entries.truncate(1);
    screen.wait();
    screen.hover(before.center());
    assert!(screen.sees("Everything was searched for less than 10 minutes ago"));
}

#[test]
fn a_long_text_pushes_nothing_away() {
    const LONG: &str = "No price on the item: see Settings, Panel. If this is your stash, choose the right kind of its tab there.";
    let place =
        |screen: &Screen, start: &str| screen.texts.iter().rev().find(|(text, _)| text.starts_with(start)).map(|(_, r)| *r).unwrap();
    for compact in [false, true] {
        let mut screen = Screen::with_stones(Settings { compact, ..Default::default() });
        screen.press_button(screen.find("First Stone"), PointerButton::Middle);
        // The buttons are below the line and the sum is at its end.
        let before = ["Sort", "≈ ", "1 priced"].map(|text| place(&screen, text));
        screen.state().notify(LONG);
        screen.wait();
        assert_eq!(["Sort", "≈ ", "1 priced"].map(|text| place(&screen, text)), before);
        let (undo, message) = (place(&screen, "Undo"), place(&screen, "No price on the item"));
        assert!(message.right() <= undo.left() && undo.right() <= before[2].left(), "{message} {undo} {}", before[2]);
        screen.click("Undo");
        assert!(screen.sees("First Stone"));

        // The name of an item is cut where its price is going to be, and its numbers before the range below.
        let long_name = stone("Terror Edge with a Very Long Name That Goes On and On");
        for (id, item, start) in [(4, long_name.as_str(), "Terror"), (5, TABLET, "7 uses")] {
            assert!(screen.state().add(item));
            screen.wait();
            let before = place(&screen, start);
            for ex in [None, Some(250.0), Some(250.0)] {
                for status in [Status::Working, Status::Failed("trade answered 400".into())] {
                    screen.state().entries.iter_mut().find(|e| e.id == id).unwrap().status = status.clone();
                    screen.wait();
                    assert_eq!(place(&screen, start), before, "{status:?}");
                }
                screen.price(id, ex);
                assert_eq!(place(&screen, start), before, "{ex:?}");
            }
        }
    }
}

#[test]
fn a_row_tells_why_there_is_no_price() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.state().entries[1].status = Status::Failed("trade answered 400".into());
    screen.wait();
    screen.hover(screen.find("Failed"));
    assert!(screen.sees("trade answered 400"));
}

#[test]
fn a_removed_waystone_comes_back() {
    let mut screen = Screen::with_stones(Settings::default());
    let rows = screen.rows();
    screen.press_button(screen.find("Second Stone"), PointerButton::Middle);
    assert!(!screen.sees("Second Stone") && screen.sees("Removed Second Stone"));
    // Something else that is said in the meantime does not take the chance away.
    screen.state().notify("Copied ~price 3 exalted");
    screen.wait();
    assert!(screen.sees("Copied ~price 3 exalted"));
    screen.click("Undo");
    assert_eq!(screen.rows(), rows);
    screen.click("Clear");
    assert!(screen.sees("Nothing to price yet") && screen.sees("Cleared 3 waystones"));
    screen.click("Undo");
    assert_eq!(screen.rows(), rows);
    assert!(!screen.sees("Undo"));

    // Each of them leaves in its own time.
    let ago = |time: Duration| Instant::now().checked_sub(time).unwrap();
    screen.click("Clear");
    screen.state().notify("Copied ~price 3 exalted");
    screen.state().notice.as_mut().unwrap().at = ago(NOTICE_TIME);
    screen.wait();
    assert!(!screen.sees("Copied ~price 3 exalted") && screen.sees("Undo"));
    screen.state().removal.as_mut().unwrap().at = ago(UNDO_TIME);
    screen.wait();
    assert!(!screen.sees("Undo") && !screen.state().remembers(1));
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
fn a_tablet_shows_its_type_and_uses() {
    let screen = Screen::with_tablet(wanting(&IDLE_MODS));
    for text in ["Breach Tablet", "Planar Challenge", "Uses left", "≥ 6", "≥ 18%", "≤ −18%", "required", "With 2 of 3 modifiers", "4 items"]
    {
        assert!(screen.sees(text), "{text}");
    }
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("7 uses  Pack Size 20%")));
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
fn limits_of_a_tablet_are_changed_by_hand() {
    let mut screen = Screen::with_tablet(wanting(&IDLE_MODS));
    let measures = screen.state().entries[0].item.measures();
    let [uses, pack, reroll] = [0, 1, 3].map(|i| measures[i].0);
    screen.click_at(screen.find("≥ 6") + vec2(28.0, 0.0));
    assert!(screen.sees("≥ 7"));
    let limit = screen.find("≤ −18%");
    // It is alone in its line, so its plus is far away. More of what is reduced is worse.
    screen.click_at(pos2(SIZE.x - 23.0, limit.y));
    assert!(screen.sees("≤ −16%"));
    // A modifier without a number is either needed or not.
    screen.click("required");
    assert!(!screen.sees("required"));
    screen.click("any");
    assert!(screen.sees("required"));
    screen.click("required");
    screen.click("Search again");
    assert_eq!(screen.state().entries[0].custom, Some(vec![(uses, 7), (pack, 18), (reroll, -16)]));
    screen.click("Reset");
    assert!(screen.sees("≤ −18%") && screen.sees("required") && !screen.sees("Reset"));
}

#[test]
fn a_tablet_found_without_one_of_its_modifiers_says_so() {
    let mut screen = Screen::with_tablet(wanting(&IDLE_MODS));
    assert!(screen.sees("With 2 of 3 modifiers"));
    // The game says "reduced", and trade calls the same a negative increase.
    screen.hover(screen.find("Reroll Cost"));
    assert!(screen.sees("Rerolling Favours at Ritual Altars in Map costs 20% reduced Tribute"));
    assert!(screen.sees("They may lack 1 of the modifiers."));
    // Limits chosen by hand are what a listing must have.
    screen.click_at(screen.find("≥ 6") + vec2(28.0, 0.0));
    assert!(screen.sees("All needed") && !screen.sees("With 2 of 3 modifiers"));
    screen.click("Reset");
    assert!(!screen.sees("All needed"));
    // The listings that are left out do not hide it.
    screen.state().entries[0].result.as_mut().unwrap().estimate.unknown_currency = 2;
    screen.wait();
    assert!(screen.sees("With 2 of 3 modifiers") && screen.sees("2 skipped"));
}

#[test]
fn a_unique_tablet_that_is_not_known_says_so() {
    let mut screen = Screen::with_tablet(Settings::default());
    let notice = "Compared with other unique ones";
    for (name, known) in [("Visions of Paradise", true), ("Something New", false)] {
        let text = format!("Item Class: Tablet\nRarity: Unique\n{name}\nRitual Tablet\n--------\n5 uses remaining\n");
        assert!(screen.state().add(&text));
        screen.wait();
        let told = screen.texts.iter().any(|(text, _)| text.contains(notice));
        assert_eq!((screen.sees(name), told), (true, !known), "{name}");
    }
}

#[test]
fn a_modifier_nobody_pays_for_is_off_until_it_is_wanted() {
    let mut screen = Screen::with_tablet(Settings::default());
    assert!(screen.sees("any") && !screen.sees("required") && !screen.sees("With 2 of 3 modifiers"));
    screen.hover(screen.find("Reroll Cost"));
    assert!(screen.sees("Hardly anybody pays for it on tablets of this type."));
    screen.click("Modifiers 4");
    assert!(screen.sees("left out"));
    let line = "Rerolling Favours at Ritual Altars in Map costs 20% reduced Tribute";
    screen.click(line);
    assert_eq!(screen.state().settings.wanted_mods.len(), 1);
    assert!(screen.state().entries[0].is_outdated());
    // Trade does not know this one, and it is not a warning of the waystones either.
    assert!(screen.sees("not on trade"));
    screen.click("Something that was added to the game yesterday");
    assert!(screen.state().settings.warn_mods.is_empty());

    screen.open_settings("Search");
    screen.size.y = 1400.0;
    screen.wait();
    assert!(screen.sees("Modifiers of tablets added to the search"));
    screen.click("Remove");
    assert!(screen.state().settings.wanted_mods.is_empty());
    screen.click("Save");
    assert!(screen.state().settings.wanted_mods.is_empty(), "the page does not bring it back");
    screen.click(line);
    screen.click(line);
    assert_eq!(screen.state().settings.wanted_mods, Default::default());
}

#[test]
fn a_modifier_of_a_tablet_is_left_out_of_the_search() {
    let mut screen = Screen::with_tablet(Settings::default());
    let rarity = "12% increased Rarity of Items found in Map";
    let text = TABLET.replace("20(15-25)% increased Pack Size in Map", rarity);
    assert!(screen.state().add(&text));
    let id = screen.state().entries[0].id;
    screen.price(id, Some(20.0));
    screen.click("Modifiers 4");
    screen.click(rarity);
    assert_eq!(screen.state().settings.ignored_mods.len(), 1);
    assert!(screen.state().entries[0].is_outdated());
    screen.open_settings("Search");
    screen.size.y = 1400.0;
    screen.wait();
    assert!(screen.sees("Modifiers of tablets left out of the search"));
    screen.click("Remove");
    assert!(screen.state().settings.ignored_mods.is_empty());
}

#[test]
fn closing_a_full_list_needs_two_clicks() {
    let mut screen = Screen::with_stones(Settings::default());
    let cross = pos2(SIZE.x - 17.0, TITLE_HEIGHT / 2.0);
    let click = |screen: &mut Screen| {
        for pressed in [true, false] {
            let button = PointerButton::Primary;
            screen
                .frame(vec![Event::PointerMoved(cross), Event::PointerButton { pos: cross, button, pressed, modifiers: Modifiers::NONE }]);
        }
    };
    let warning = "Click again to close the program and lose 3 waystones";
    click(&mut screen);
    click(&mut screen);
    assert!(!screen.is_closed, "a double click is one click");
    screen.wait();
    assert!(screen.sees(warning));
    // Too late: this is the first click again.
    screen.time += NOTICE_TIME.as_secs_f64();
    click(&mut screen);
    assert!(!screen.is_closed);
    // On the settings page the same button only leaves the page.
    screen.open_settings("Search");
    screen.click_at(cross);
    assert!(screen.sees("Third Stone"));
    screen.wait();
    click(&mut screen);
    assert!(screen.is_closed, "the player has read it and clicks again");
    // There is nothing to lose here.
    let mut screen = Screen::new(Settings::default());
    click(&mut screen);
    assert!(screen.is_closed);
}

#[test]
fn a_hotkey_is_set_by_pressing_it() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Hotkeys");
    screen.click("Q"); // The last "Q" on the page is the one of the second hotkey.
    assert!(screen.sees("Press the keys…"));
    screen.key(Key::W, Modifiers::NONE);
    assert!(screen.sees("Press the keys…"), "a letter alone cannot be a hotkey");
    screen.key(Key::W, Modifiers { ctrl: true, shift: true, command: true, ..Default::default() });
    assert!(!screen.sees("Press the keys…") && screen.sees("W"));
    assert_eq!(screen.state().settings.hotkey_toggle, "Ctrl+Shift+Q", "nothing changes before Save");
    screen.click("Save");
    assert_eq!(screen.state().settings.hotkey_toggle, "Ctrl+Shift+W");
    assert!(screen.sees("Third Stone"));
}

#[test]
fn the_same_hotkey_twice_cannot_be_saved() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Hotkeys");
    screen.click("Not set");
    screen.key(Key::Q, Modifiers { ctrl: true, command: true, ..Default::default() });
    assert!(screen.sees("Two actions have the same hotkey"));
    screen.click("Save");
    assert!(screen.sees("Settings"), "the page stays open");
    screen.click("Remove");
    assert!(!screen.sees("Two actions have the same hotkey"));
}

#[test]
fn escape_closes_one_thing_at_a_time() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Search");
    screen.click("Instant buyout");
    assert!(screen.sees("Instant buyout and in person"), "the list of choices is open");
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Settings") && !screen.sees("Instant buyout and in person"));
    screen.click("Hotkeys");
    screen.click("Not set");
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Settings") && !screen.sees("Press the keys…"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(!screen.sees("Settings") && screen.sees("Third Stone"));
}

#[test]
fn escape_leaves_a_text_field_first() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Search");
    screen.click("Name#1234");
    screen.frame(vec![Event::Text("Bob".into())]);
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(screen.sees("Bob"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(!screen.sees("Settings"));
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
    assert!(footer - last(&screen) < 80.0, "no gap below the last listing");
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
        screen.frame(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, modifiers: Modifiers::NONE }]);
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
            screen.frame(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, modifiers: Modifiers::NONE }]);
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

#[test]
fn a_place_chosen_by_dragging_is_kept_until_everything_is_reset() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Panel");
    // The panel is dragged by its title while the page is open.
    screen.app.change_settings(|s| s.free_position = Some([10, 20]));
    screen.wait();
    screen.click("Compact list");
    screen.click("Save");
    let saved = screen.state().settings.clone();
    assert_eq!((saved.free_position, saved.compact), (Some([10, 20]), true));
    screen.open_settings("Panel");
    screen.click("Reset to defaults");
    screen.click("Cancel");
    assert_eq!(screen.state().settings.free_position, Some([10, 20]));
    // What is done last counts.
    screen.open_settings("Panel");
    screen.click("Reset to defaults");
    screen.app.change_settings(|s| s.free_position = Some([30, 40]));
    screen.click("Save");
    assert_eq!(screen.state().settings.free_position, Some([30, 40]));
    screen.open_settings("Panel");
    screen.click("Reset to defaults");
    screen.click("Save");
    assert_eq!(screen.state().settings.free_position, None);
}

#[test]
fn defaults_come_back_except_what_is_personal() {
    let warn_mods = std::collections::BTreeSet::from(["Monsters are #% Armoured".to_string()]);
    let personal = Settings { league: "Standard".into(), account: "Me".into(), warn_mods, details_open: true, ..Default::default() };
    let changed = Settings { compare_by: vec!["pack".into()], undercut: 10, ..personal.clone() };
    let mut screen = Screen::with_stones(changed);
    screen.open_settings("Pricing");
    screen.click("Reset to defaults");
    screen.click("Save");
    assert_eq!(screen.state().settings, personal);
}

#[test]
fn cancel_discards_everything() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Panel");
    screen.click("Abyss");
    screen.click("Compact list");
    screen.click("Cancel");
    assert_eq!(screen.state().settings, Settings { details_open: true, ..Default::default() });
}

#[test]
fn saved_choices_reach_the_settings() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Pricing");
    screen.click("Quick sale");
    screen.click("Leave out suspiciously cheap listings");
    screen.click("Search");
    screen.click("Detected automatically");
    screen.click("Hardcore");
    screen.click("Save");
    let state = screen.state();
    let s = &state.settings;
    assert_eq!((s.price_target, s.skip_bait, s.league.as_str()), (crate::settings::PriceTarget::Quick, false, "Hardcore"));
}

#[test]
fn proxies_are_added_and_removed() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Proxies");
    assert!(!screen.sees("Use my own connection too"));
    screen.click(super::proxies::EXAMPLE);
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
    screen.click("Remove all");
    screen.wait();
    // Without proxies the own connection is needed again.
    assert!(proxies(&screen).is_empty() && screen.state().settings.own_connection);

    // More than can be used are not taken.
    screen.click(super::proxies::EXAMPLE);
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
fn the_leagues_move_nothing_when_they_arrive() {
    let mut screen = Screen::new(Settings::default());
    screen.open_settings("Search");
    let before = screen.texts.clone();
    screen.state().leagues = vec!["Standard".into()];
    screen.wait();
    assert_eq!(screen.texts, before);
    screen.state().leagues.clear();
    screen.wait();
    screen.click("Detected automatically");
    screen.wait();
    assert!(screen.sees("The list has not loaded yet"), "why there is so little to choose from");
}

#[test]
fn a_message_stays_while_it_is_read() {
    let mut screen = Screen::with_stones(Settings::default());
    let long_ago = Instant::now().checked_sub(UNDO_TIME * 2).unwrap();
    for in_settings in [false, true] {
        if in_settings {
            screen.open_settings("Panel");
        }
        screen.state().notify("Something that is long");
        screen.wait();
        screen.hover(screen.find("Something that is long"));
        screen.state().notice.as_mut().unwrap().at = long_ago;
        screen.wait();
        assert_eq!(screen.texts.iter().filter(|(text, _)| text == "Something that is long").count(), 2, "the line and its hint");
        screen.frame(vec![Event::PointerMoved(pos2(200.0, 200.0))]);
        assert!(!screen.sees("Something that is long"), "and leaves together with the mouse");
    }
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

#[test]
fn what_does_not_work_is_told_in_the_settings_too() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.open_settings("Search");
    let save = screen.find("Save");
    for (problem, text) in [("Another program is using Ctrl+Q. Close it.", "Another program is using Ctrl+Q"), ("", "")] {
        screen.state().hotkey_problem = (!problem.is_empty()).then(|| problem.into());
        screen.wait();
        assert!(text.is_empty() || screen.sees(text));
        assert_eq!(screen.find("Save"), save, "the buttons stay where they are");
    }
    screen.state().notify("Copied");
    screen.wait();
    assert!(screen.sees("Copied") && screen.find("Save") == save);
}

#[test]
fn a_private_league_needs_its_number() {
    let mut screen = Screen::with_stones(Settings { league: "Standard".into(), ..Default::default() });
    screen.open_settings("Search");
    screen.click("Standard");
    screen.click("Private league…");
    assert!(screen.sees("The name of a private league ends with its number, for example (PL12345)"));
    assert!(screen.sees("Exactly as it is written on the trade site"));
    screen.click("Cancel");
    assert_eq!(screen.state().settings.league, "Standard");
}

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
            for tablet in crate::item::table::types() {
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
