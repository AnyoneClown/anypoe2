//! The interface without a window: every test clicks on the text it sees, like a person.
//!
//! Here is only the screen the tests look at. Each page has its own file with tests, so that whoever
//! changes one page changes one of these files. The screens are a little higher than the panel needs, so
//! that another line in it does not break the tests of other pages.

mod clicks;
mod details;
mod exit;
mod gear;
mod hotkeys;
mod language;
mod list;
mod looks;
mod maps;
mod notices;
mod proxies;
mod regexes;
mod settings_page;
mod shop;
mod tablets;
mod tabs;
mod updates;
mod window;
mod xp;

use super::*;
use app::{Status, Trouble};
use eframe::egui::{Event, Key, Modifiers, PointerButton, RawInput, Shape};
use item::Measure;
use pricing::testing::{found, priced};
use settings::Settings;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use trade::{unix_now, Listing, Rates};

const SIZE: egui::Vec2 = vec2(460.0, 900.0);

/// Three modifiers that trade knows and one that it does not.
const TABLET: &str = "Item Class: Tablet\nRarity: Rare\nPlanar Challenge\nBreach Tablet\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\nAdds an Otherworldly Breach to a Map\n7 uses remaining\n--------\n{ Prefix Modifier }\n20(15-25)% increased Pack Size in Map\n{ Prefix Modifier }\nRunic Monsters in your Maps are Duplicated\n{ Suffix Modifier }\nRerolling Favours at Ritual Altars in Map costs 20(30-20)% reduced Tribute\n{ Suffix Modifier }\nSomething that was added to the game yesterday\n";

/// Writes down what the panel asks the system for. On its clipboard is the second one, and at first a tablet. The third one
/// tells whether the panel is hidden.
#[derive(Clone, Default)]
struct Asked(Arc<Mutex<Vec<String>>>, Arc<Mutex<Option<String>>>, Arc<AtomicBool>);

impl Asked {
    fn note(&self, what: impl Into<String>) {
        self.0.lock().unwrap().push(what.into());
    }
}

impl Desktop for Asked {
    fn show(&self) {
        self.note("show");
        self.2.store(false, SeqCst);
    }

    fn hide(&self) {
        self.note("hide");
        self.2.store(true, SeqCst);
    }

    fn is_hidden(&self) -> bool {
        self.2.load(SeqCst)
    }

    fn begin_drag(&self) {
        self.note("begin to drag");
    }

    fn drag(&self) -> bool {
        self.note("drag");
        true
    }

    fn end_drag(&self) -> Option<Option<[i32; 2]>> {
        let is_moved = self.0.lock().unwrap().last().is_some_and(|call| call == "drag");
        self.note("drop");
        is_moved.then_some(Some([7, 8]))
    }

    fn open_url(&self, url: &str) -> bool {
        self.note(format!("open {url}"));
        true
    }

    fn copy(&self, text: &str) -> bool {
        self.note(format!("copy {text}"));
        true
    }

    fn copied(&self, _: Duration) -> Option<String> {
        self.note("paste");
        Some(self.1.lock().unwrap().clone().unwrap_or(TABLET.into()))
    }

    fn start_setup(&self, setup: &std::path::Path) -> bool {
        self.note(format!("start {}", setup.display()));
        true
    }

    fn apply_settings(&self, settings: &Settings) {
        self.note(format!("look {}% {}%", settings.scale, settings.opacity));
    }

    fn set_editing(&self, editing: bool) {
        self.note(if editing { "take the keyboard" } else { "give the keyboard back" });
    }

    fn settings_changed(&self) {
        self.note("read the settings");
    }
}

struct Screen {
    app: App,
    asked: Asked,
    context: egui::Context,
    /// Every text on the screen and the visible part of its place.
    texts: Vec<(String, Rect)>,
    time: f64,
    /// Those that are held.
    modifiers: Modifiers,
    size: egui::Vec2,
    /// The game is in front, and the panel gets the keyboard only when it asks for it. `None`: it has it all the time.
    has_keyboard: Option<bool>,
    /// The panel has asked to be closed.
    is_closed: bool,
    /// When it is drawn again if nothing happens.
    next_frame: Duration,
}

impl Screen {
    fn new(settings: Settings) -> Self {
        let context = egui::Context::default();
        let asked = Asked::default();
        let app = App::new(Shared::new(settings), &context, asked.clone());
        let mut screen = Self {
            app,
            asked,
            context,
            texts: Vec::new(),
            time: 0.0,
            modifiers: Modifiers::NONE,
            size: SIZE,
            has_keyboard: None,
            is_closed: false,
            next_frame: Duration::ZERO,
        };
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
            values: [42, 20, 0, 0, 0].into_iter().enumerate().map(|(i, value)| (Measure::Property(i), value)).collect(),
            ..Listing::default()
        };
        let settings = state.settings.clone();
        let entry = &mut state.entries[0];
        let (result, conditions) = found(&entry.item, (0..12).map(listing), &rates, &settings, 0);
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
            ..Listing::default()
        };
        let (result, conditions) = found(&entry.item, (0..12).map(listing), &rates, &settings, 1);
        entry.set_result(result, conditions, &settings);
        // While anything is queued, the footer tells about that instead of the number of items.
        state.entries.iter_mut().for_each(|entry| entry.status = Status::Done);
        drop(state);
        screen.wait();
        screen
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.draw(events, Vec::new());
    }

    /// The icon beside the clock or another program asks the window to close.
    fn close_from_outside(&mut self) {
        self.draw(Vec::new(), vec![egui::ViewportEvent::Close]);
    }

    /// The window library draws a hidden window too.
    fn hidden_frame(&mut self) {
        let is_hidden = self.asked.2.swap(true, SeqCst);
        self.frame(Vec::new());
        self.asked.2.store(is_hidden, SeqCst);
    }

    fn draw(&mut self, events: Vec<Event>, news: Vec<egui::ViewportEvent>) {
        self.time += 0.05;
        let has_keyboard = self.has_keyboard.unwrap_or(true);
        let is_key = |event: &Event| matches!(event, Event::Text(_) | Event::Key { .. });
        let events: Vec<Event> = events.into_iter().filter(|event| has_keyboard || !is_key(event)).collect();
        let modifiers =
            events.iter().find_map(|e| if let Event::Key { modifiers, .. } = e { Some(*modifiers) } else { None }).unwrap_or_default();
        // The window library tells about them only when others are held than before.
        let changed = (self.modifiers != modifiers).then_some(Event::ModifiersChanged(modifiers));
        self.modifiers = modifiers;
        let events = changed.into_iter().chain(events).collect();
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            focused: has_keyboard,
            events,
            ..Default::default()
        };
        // As the window library does it.
        let is_asked_to_close = !news.is_empty();
        input.viewports.entry(input.viewport_id).or_default().events = news;
        eframe::App::raw_input_hook(&mut self.app, &self.context, &mut input);
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = self.context.clone().run_ui(input, |ui| {
            eframe::App::logic(&mut self.app, ui.ctx(), &mut frame);
            eframe::App::ui(&mut self.app, ui, &mut frame);
        });
        output.textures_delta.clear(); // there is no graphics card to give them to
        if self.has_keyboard.is_some() {
            let asked = self.asked.0.lock().unwrap();
            let last = asked.iter().rev().find(|call| call.ends_with("the keyboard") || call.ends_with("the keyboard back"));
            self.has_keyboard = last.map(|call| call.starts_with("take")).or(self.has_keyboard);
        }
        self.next_frame = output.viewport_output.values().map(|viewport| viewport.repaint_delay).min().unwrap();
        let has = |wanted: egui::ViewportCommand| output.viewport_output.values().any(|viewport| viewport.commands.contains(&wanted));
        self.is_closed |= has(egui::ViewportCommand::Close) || is_asked_to_close && !has(egui::ViewportCommand::CancelClose);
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
        let footer = if self.sees("Sort") { self.footer() } else { Vec::new() };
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

    /// Turns the mouse wheel over this place, by so many points.
    fn scroll(&mut self, pos: Pos2, points: f32) {
        self.frame(vec![Event::PointerMoved(pos), wheel(vec2(0.0, points))]);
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

    /// Presses this key again and again, and tells how many stops the keyboard makes. Each of them has to be in sight.
    #[track_caller]
    fn stops(&mut self, key: Key, modifiers: Modifiers) -> usize {
        let mut all = std::collections::HashSet::new();
        for _ in 0..32 {
            self.key(key, modifiers);
            self.frame(Vec::new()); // the places that are told are those of the picture before
            let id = self.context.memory(|memory| memory.focused()).expect("the keyboard has got lost");
            let stop = self.context.read_response(id).unwrap();
            assert!(stop.interact_rect.expand(1.0).contains_rect(stop.rect), "{} of {} is in sight", stop.interact_rect, stop.rect);
            all.insert(id);
        }
        all.len()
    }

    fn on_the_clipboard(&self, text: &str) {
        *self.asked.1.lock().unwrap() = Some(text.into());
    }

    /// What the panel has asked the system for since the last time.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.0.lock().unwrap())
    }

    fn state(&self) -> app::LockedState<'_> {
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

/// The wheel of the mouse has turned by so many points.
fn wheel(delta: egui::Vec2) -> Event {
    let (unit, phase) = (egui::MouseWheelUnit::Point, egui::TouchPhase::Move);
    Event::MouseWheel { unit, delta, phase, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE }
}

fn stone(name: &str) -> String {
    format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nItem Rarity: +42%\nPack Size: +20%\n--------\n{{ Prefix Modifier }}\nMonsters are 15(10-20)% Armoured\n")
}
