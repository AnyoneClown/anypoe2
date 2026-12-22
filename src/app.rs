//! Спільний стан програми та потік, який по черзі оцінює камені.

use crate::parser::{self, Waystone};
use crate::pricing::{Engine, PriceResult};
use crate::settings::Settings;
use crate::trade::{Rates, TradeError, Waiter};
use eframe::egui;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

pub enum Status {
    Pending,
    Working,
    Done(PriceResult),
    Failed(String),
}

pub struct Entry {
    pub id: u64,
    pub stone: Waystone,
    pub status: Status,
    /// Зростає, коли камінь ставлять у чергу знову; старий результат тоді відкидається.
    version: u64,
}

#[derive(Default)]
pub struct State {
    /// Найновіші — першими.
    pub entries: Vec<Entry>,
    pub selected: Option<u64>,
    pub settings: Settings,
    pub leagues: Vec<String>,
    pub rates: Option<Rates>,
    /// До якого моменту чекаємо ліміт trade.
    pub waiting_until: Option<Instant>,
    pub notice: Option<(String, Instant)>,
    next_id: u64,
}

impl State {
    pub fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    fn entry(&mut self, id: u64, version: u64) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.id == id && e.version == version)
    }

    pub fn requeue_all(&mut self) {
        for entry in &mut self.entries {
            entry.status = Status::Pending;
            entry.version += 1;
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.entries.retain(|e| e.id != id);
        if self.selected == Some(id) {
            self.selected = self.entries.first().map(|e| e.id);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.selected = None;
    }

    /// Додає камінь і вибирає його. Той самий камінь двічі не додається.
    /// Повертає `false`, якщо текст не є waystone.
    pub fn add(&mut self, text: &str) -> bool {
        let Some(stone) = parser::parse(text) else {
            return false;
        };
        if let Some(existing) = self.entries.iter_mut().find(|e| e.stone.raw == stone.raw) {
            if matches!(existing.status, Status::Failed(_)) {
                existing.status = Status::Pending;
                existing.version += 1;
            }
            self.selected = Some(existing.id);
            return true;
        }
        self.next_id += 1;
        self.selected = Some(self.next_id);
        self.entries.insert(0, Entry { id: self.next_id, stone, status: Status::Pending, version: 0 });
        true
    }
}

#[derive(Default)]
pub struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    context: OnceLock<egui::Context>,
}

impl Shared {
    pub fn new(settings: Settings) -> Arc<Self> {
        let shared = Self::default();
        shared.lock().settings = settings;
        Arc::new(shared)
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        // Паніка в іншому потоці не робить список непридатним.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn attach(&self, context: &egui::Context) {
        let _ = self.context.set(context.clone());
    }

    /// Будить потік оцінювання та перемальовує вікно.
    pub fn changed(&self) {
        self.wake.notify_all();
        if let Some(context) = self.context.get() {
            context.request_repaint();
        }
    }
}

struct EntryWaiter<'a> {
    shared: &'a Shared,
    id: u64,
    version: u64,
}

impl Waiter for EntryWaiter<'_> {
    fn waiting(&self, left: Option<Duration>) {
        self.shared.lock().waiting_until = left.map(|d| Instant::now() + d);
        self.shared.changed();
    }

    fn cancelled(&self) -> bool {
        self.shared.lock().entry(self.id, self.version).is_none()
    }
}

/// Працює весь час, поки відкрито програму.
pub fn run_worker(shared: Arc<Shared>) {
    let mut engine = Engine::default();
    load_leagues(&shared, &engine);
    loop {
        let (id, version, stone, settings) = next_job(&shared);

        let rates = engine.rates(&settings.league);
        if let Ok(rates) = &rates {
            shared.lock().rates = Some(rates.clone());
        }
        let waiter = EntryWaiter { shared: &shared, id, version };
        let result = rates.and_then(|_| engine.price(&stone, &settings, &waiter));

        let mut state = shared.lock();
        let mut pause = false;
        match result {
            Err(TradeError::Cancelled) => {}
            Ok(result) => {
                if let Some(entry) = state.entry(id, version) {
                    entry.status = Status::Done(result);
                }
            }
            Err(TradeError::Temporary(message)) => {
                if let Some(entry) = state.entry(id, version) {
                    entry.status = Status::Failed(message);
                }
                pause = true;
            }
            Err(TradeError::Rejected(message)) => {
                for entry in state.entries.iter_mut().filter(|e| matches!(e.status, Status::Pending | Status::Working)) {
                    entry.status = Status::Failed(message.clone());
                }
            }
        }
        drop(state);
        shared.changed();
        if pause {
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

fn next_job(shared: &Shared) -> (u64, u64, Waystone, Settings) {
    let mut state = shared.lock();
    loop {
        let settings = state.settings.clone();
        // Останній доданий камінь — перший: саме на нього зараз дивиться гравець.
        if let Some(entry) = state.entries.iter_mut().find(|e| matches!(e.status, Status::Pending)) {
            entry.status = Status::Working;
            return (entry.id, entry.version, entry.stone.clone(), settings);
        }
        state = shared.wake.wait(state).unwrap_or_else(|e| e.into_inner());
    }
}

fn load_leagues(shared: &Shared, engine: &Engine) {
    loop {
        match engine.client.leagues() {
            Ok(leagues) if !leagues.is_empty() => {
                let mut state = shared.lock();
                if !leagues.contains(&state.settings.league) {
                    // Перша в списку — поточна тимчасова ліга.
                    state.settings.league = leagues[0].clone();
                }
                state.leagues = leagues;
                drop(state);
                shared.changed();
                return;
            }
            Ok(_) => shared.lock().notify("trade не повернув жодної ліги"),
            Err(TradeError::Temporary(m) | TradeError::Rejected(m)) => shared.lock().notify(m),
            Err(TradeError::Cancelled) => {}
        }
        shared.changed();
        std::thread::sleep(Duration::from_secs(30));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(name: &str) -> String {
        format!("Item Class: Waystones\nRarity: Rare\n{name}\nWaystone (Tier 15)\n--------\nPack Size: +20%\n")
    }

    #[test]
    fn same_stone_is_added_once() {
        let mut s = State::default();
        assert!(s.add(&text("A")) && s.add(&text("B")) && s.add(&text("A")));
        let names: Vec<&str> = s.entries.iter().map(|e| e.stone.name.as_str()).collect();
        assert_eq!(names, ["B", "A"]);
        assert_eq!(s.selected, Some(1)); // повторне натискання показує вже оцінений камінь
        assert!(!s.add("не waystone"));
    }

    #[test]
    fn failed_stone_is_retried_and_stale_results_are_dropped() {
        let mut s = State::default();
        s.add(&text("A"));
        s.entries[0].status = Status::Failed("x".into());
        s.add(&text("A"));
        assert!(matches!(s.entries[0].status, Status::Pending));
        assert!(s.entry(1, 0).is_none() && s.entry(1, 1).is_some());
        s.requeue_all();
        assert!(s.entry(1, 1).is_none());
    }

    #[test]
    fn removing_the_selected_stone_selects_another() {
        let mut s = State::default();
        s.add(&text("A"));
        s.add(&text("B"));
        s.remove(2);
        assert_eq!(s.selected, Some(1));
        s.clear();
        assert!(s.selected.is_none() && s.entries.is_empty());
    }
}
