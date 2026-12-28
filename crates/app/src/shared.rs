//! The state as the threads share it.

use super::watched::{Held, Locked};
use super::worker::News;
use super::{must_be_unlocked, State, Trouble};
use settings::file::Damaged;
use settings::Settings;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use trade::History;

pub type LockedState<'a> = Locked<'a, MutexGuard<'a, State>>;

type Save = dyn Fn(&Settings) -> io::Result<()> + Send + Sync;
type SaveList = dyn Fn(&str) -> io::Result<()> + Send + Sync;

/// How often the list is written down, if there is anything new. Whatever ends the program in another way than the
/// player loses no more than this.
const KEEP_EVERY: Duration = Duration::from_secs(10);
/// While the computer sleeps, the time of a pause stands still, but the limits of trade go on. So nobody sleeps for longer
/// than this without looking at the clock.
const LONGEST_PAUSE: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Shared {
    state: Mutex<State>,
    /// How many times the state may have been changed.
    revision: AtomicU64,
    wake: Condvar,
    /// How everybody who shows the state is told that it has changed.
    viewers: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
    /// Writes the settings down. Only the program has a file for them, so without this nothing is written.
    save: OnceLock<Box<Save>>,
    /// What is in that file. Locked while it is being written: two threads do that, and whoever comes last
    /// must write the last ones.
    saved: Mutex<Settings>,
    /// The same for the list. Of what is in its file only the number of the state and a sum are remembered.
    save_list: OnceLock<Box<SaveList>>,
    saved_list: Mutex<Option<(u64, u64)>>,
    /// The same for the history of the exchange.
    save_history: OnceLock<Box<SaveList>>,
    /// What could not be saved when the panel was closed. There is no place in it any more to tell that.
    pub unsaved: OnceLock<String>,
}

impl Shared {
    pub fn new(settings: Settings) -> Arc<Self> {
        let shared = Self { saved: Mutex::new(settings.clone()), ..Self::default() };
        {
            let mut state = shared.lock();
            if !settings.league_message.is_empty() {
                state.troubles.insert(Trouble::LeagueOver, settings.league_message.clone());
            }
            state.settings = settings;
            state.news.push(News::Network); // nothing is known about it yet
        }
        Arc::new(shared)
    }

    #[track_caller]
    pub fn lock(&self) -> LockedState<'_> {
        let held = Held::new(self);
        // A panic in another thread does not make the list unusable.
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        Locked { guard, revision: &self.revision, held }
    }

    /// While this stays the same, so does the state. Does not wait for whoever holds the lock.
    pub fn revision(&self) -> u64 {
        self.revision.load(SeqCst)
    }

    /// Lets the others have the state until something in it changes, or until this moment, but not for long.
    pub(super) fn wait<'a>(&'a self, state: LockedState<'a>, until: Option<Instant>) -> LockedState<'a> {
        let guard = match until {
            Some(until) => {
                let pause = until.saturating_duration_since(Instant::now()).min(LONGEST_PAUSE);
                let wait = self.wake.wait_timeout(state.guard, pause);
                wait.unwrap_or_else(|e| e.into_inner()).0
            }
            None => self.wake.wait(state.guard).unwrap_or_else(|e| e.into_inner()),
        };
        Locked { guard, revision: &self.revision, held: state.held }
    }

    /// From now on this is how the settings are written down.
    pub fn save_with(&self, save: impl Fn(&Settings) -> io::Result<()> + Send + Sync + 'static) {
        let _ = self.save.set(Box::new(save));
    }

    /// Writes the settings down, unless the file has them already. Not to be called while the state is locked.
    pub fn save_settings(&self) -> io::Result<()> {
        must_be_unlocked();
        let mut saved = self.saved.lock().unwrap_or_else(|e| e.into_inner());
        let settings = self.lock().settings.clone();
        if let Some(save) = self.save.get().filter(|_| *saved != settings) {
            save(&settings)?;
            *saved = settings;
        }
        Ok(())
    }

    /// Brings back the list of the last time. If not all of it can be read, `keep` has to keep the file, because the next
    /// `save_list` replaces it, and the player is told where it is.
    pub fn restore_list(&self, saved: &str, keep: impl FnOnce() -> Damaged) {
        let (is_read, lost) = {
            let mut state = self.lock();
            (state.restore(saved), state.lost)
        };
        match lost {
            _ if !is_read => self.tell_damaged(Trouble::ListDamaged, "The list was damaged. It begins anew", &keep()),
            0 => {}
            1 => self.tell_damaged(Trouble::ItemsLost, "One saved item could not be read. The others are here", &keep()),
            _ => self.tell_damaged(Trouble::ItemsLost, &format!("{lost} saved items could not be read. The others are here"), &keep()),
        }
    }

    /// The player is told once about every damaged file.
    pub fn tell_damaged(&self, trouble: Trouble, what: &str, damaged: &Damaged) {
        if !damaged.is_known {
            self.lock().troubles.insert(trouble, format!("{what}, {}", damaged.words()));
        }
    }

    /// From now on this is how the list is written down.
    pub fn save_list_with(&self, save: impl Fn(&str) -> io::Result<()> + Send + Sync + 'static) {
        let _ = self.save_list.set(Box::new(save));
    }

    /// Writes the list down, unless the file has it already. Not to be called while the state is locked. An error
    /// means that closing the program now would lose the list.
    pub fn save_list(&self) -> io::Result<()> {
        must_be_unlocked();
        let save = self.save_list.get().ok_or(io::ErrorKind::NotFound)?;
        let mut saved = self.saved_list.lock().unwrap_or_else(|e| e.into_inner());
        let (revision, snapshot) = {
            let state = self.lock();
            if saved.is_some_and(|(revision, _)| revision == state.revision()) {
                return Ok(());
            }
            (state.revision(), state.snapshot())
        };
        // Most changes of the state are about something else than the list.
        let text = snapshot.to_json();
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        let sum = hasher.finish();
        if saved.is_none_or(|(_, old)| old != sum) {
            save(&text)?;
        }
        *saved = Some((revision, sum));
        Ok(())
    }

    /// Brings back what is known about the last days of the exchange. If it cannot be read, it is loaded again.
    pub fn restore_history(&self, saved: &str) {
        if let Some(history) = History::from_json(saved) {
            self.lock().history = Arc::new(history);
        }
    }

    /// From now on this is how the history is written down.
    pub fn save_history_with(&self, save: impl Fn(&str) -> io::Result<()> + Send + Sync + 'static) {
        let _ = self.save_history.set(Box::new(save));
    }

    /// Writes the history down. Not to be called while the state is locked.
    pub(super) fn save_history(&self) -> io::Result<()> {
        must_be_unlocked();
        let Some(save) = self.save_history.get() else { return Ok(()) };
        let history = self.lock().history.clone();
        save(&history.to_json())
    }

    /// The same without waiting for the disk, which may be busy with the game. The player is told when it fails.
    pub fn save_settings_later(self: &Arc<Self>) {
        let shared = self.clone();
        thread::spawn(move || {
            let result = shared.save_settings();
            shared.tell_saved(Trouble::SettingsUnsaved, "settings", result);
        });
    }

    /// The player is told what could not be saved, for as long as it is not.
    fn tell_saved(&self, trouble: Trouble, name: &str, result: io::Result<()>) {
        let mut state = self.lock();
        if let Err(error) = result {
            state.troubles.insert(trouble, format!("The {name} could not be saved: {error}"));
        } else if state.troubles.contains_key(&trouble) {
            state.troubles.remove(&trouble);
        } else {
            return;
        }
        drop(state);
        self.changed();
    }

    /// Opens or closes the details, also for the next start of the program. Not to be called while the
    /// state is locked.
    pub fn show_details(self: &Arc<Self>, open: bool) {
        {
            let mut state = self.lock();
            state.details_asked += open as u64;
            if std::mem::replace(&mut state.settings.details_open, open) == open {
                return;
            }
            // They take their place from the list, and the item they are about must stay in sight.
            state.picks += open as u64;
        }
        let shared = self.clone();
        thread::spawn(move || shared.save_settings()); // not worth a message when it fails, and the keeper tries it again
    }

    /// From now on this is called whenever something has changed. It must not wait for anything: the state may
    /// be locked.
    pub fn watch(&self, tell: impl Fn() + Send + Sync + 'static) {
        self.viewers.lock().unwrap_or_else(|e| e.into_inner()).push(Box::new(tell));
    }

    /// Brings the pricing thread what it has sent another one for.
    pub(super) fn tell(&self, news: News) {
        self.lock().news.push(news);
        self.wake.notify_all();
    }

    /// Wakes the pricing thread, and everybody who shows the state looks at it again.
    pub fn changed(&self) {
        self.wake.notify_all();
        self.show();
    }

    /// The same without the pricing thread, which has made the change itself.
    pub(super) fn show(&self) {
        self.viewers.lock().unwrap_or_else(|e| e.into_inner()).iter().for_each(|tell| tell());
    }
}

/// Keeps the list in its file up to date for as long as the program is open, and tries the settings again if they could not
/// be saved when they were changed.
pub fn run_keeper(shared: Arc<Shared>) {
    let mut has_failed = false;
    loop {
        thread::sleep(KEEP_EVERY);
        keep_list(&shared, &mut has_failed);
        // Whoever has changed them has told already that it did not work.
        if let Ok(Ok(())) = catch_unwind(AssertUnwindSafe(|| shared.save_settings())) {
            shared.tell_saved(Trouble::SettingsUnsaved, "settings", Ok(()));
        }
    }
}

fn keep_list(shared: &Shared, has_failed: &mut bool) {
    // A mistake in this program must not end the only thread that does this.
    let result = catch_unwind(AssertUnwindSafe(|| shared.save_list())).unwrap_or_else(|_| Err(io::Error::other("internal error")));
    // Once is enough, or it would come back after the player has read it. Closing the program tells it again.
    if !std::mem::replace(has_failed, result.is_err()) || result.is_ok() {
        shared.tell_saved(Trouble::ListUnsaved, "list", result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn only_a_change_gives_the_state_a_new_number() {
        let shared = Shared::default();
        let before = shared.revision();
        assert!(shared.lock().entries.is_empty() && shared.lock().selected().is_none());
        assert_eq!(shared.revision(), before);
        shared.lock().notify("");
        assert_ne!(shared.revision(), before);
        assert_eq!(shared.revision(), shared.lock().revision());
    }

    #[test]
    fn everybody_who_shows_the_state_is_told_about_a_change() {
        let (shared, (told, heard)) = (Shared::default(), channel());
        for viewer in ["the panel", "the prices over the items"] {
            let told = told.clone();
            shared.watch(move || told.send(viewer).unwrap());
        }
        shared.changed();
        let _state = shared.lock();
        shared.show();
        let all: Vec<&str> = heard.try_iter().collect();
        assert_eq!(all, ["the panel", "the prices over the items"].repeat(2));
    }

    #[test]
    fn the_last_settings_are_the_saved_ones() {
        let (shared, file) = (Shared::default(), Arc::new(Mutex::new(Settings::default())));
        let (started, wait_for_start) = channel();
        let written = file.clone();
        shared.save_with(move |settings| {
            if settings.opacity != 70 {
                started.send(()).unwrap();
                // The other thread is not going to get there first.
                thread::sleep(Duration::from_millis(100));
            }
            *written.lock().unwrap() = settings.clone();
            Ok(())
        });
        thread::scope(|scope| {
            scope.spawn(|| {
                shared.lock().settings.undercut = 7;
                shared.save_settings().unwrap();
            });
            wait_for_start.recv().unwrap();
            shared.lock().settings.opacity = 70;
            shared.save_settings().unwrap();
        });
        let saved = file.lock().unwrap().clone();
        assert_eq!((saved.undercut, saved.opacity), (7, 70));
        assert_eq!(saved, shared.lock().settings);
    }

    #[test]
    fn only_new_settings_are_saved_and_the_player_is_told_when_they_are_not() {
        let shared = Shared::new(Settings { undercut: 7, ..Settings::default() });
        let (tried, tries) = channel();
        shared.save_with(move |settings| {
            tried.send(settings.undercut).unwrap();
            if settings.undercut == 9 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            Ok(())
        });
        for undercut in [7, 8, 8, 9] {
            shared.lock().settings.undercut = undercut;
            let _ = shared.save_settings();
        }
        shared.save_settings_later();
        for undercut in [8, 9, 9] {
            assert_eq!(tries.recv_timeout(Duration::from_secs(5)), Ok(undercut));
        }
        let wait = |is_told: bool| {
            let start = Instant::now();
            let is_there = || shared.lock().troubles.get(&Trouble::SettingsUnsaved).is_some_and(|text| text.contains("permission denied"));
            while is_there() != is_told {
                assert!(start.elapsed() < Duration::from_secs(5));
                thread::sleep(Duration::from_millis(1));
            }
        };
        wait(true);
        // It is over when it has worked.
        shared.lock().settings.undercut = 10;
        shared.save_settings_later();
        wait(false);
    }

    #[test]
    fn the_details_are_saved_when_they_open_or_close() {
        let (shared, (saved, file)) = (Arc::new(Shared::default()), channel());
        shared.save_with(move |settings| {
            let _ = saved.send(settings.details_open);
            Ok(())
        });
        for (open, is_new) in [(true, true), (true, false), (false, true), (false, false)] {
            shared.show_details(open);
            assert_eq!(shared.lock().settings.details_open, open);
            let wait = Duration::from_millis(if is_new { 5000 } else { 20 });
            assert_eq!(file.recv_timeout(wait).ok(), is_new.then_some(open));
        }
    }

    #[test]
    fn a_mistake_while_the_list_is_saved_is_told_until_it_is_saved() {
        let (shared, tries) = (Shared::default(), AtomicU64::new(0));
        shared.save_list_with(move |_| if tries.fetch_add(1, SeqCst) < 3 { panic!("on purpose") } else { Ok(()) });
        let mut has_failed = false;
        for _ in 0..2 {
            keep_list(&shared, &mut has_failed);
            let told = shared.lock().troubles.get(&Trouble::ListUnsaved).cloned();
            assert_eq!(told.as_deref(), Some("The list could not be saved: internal error"));
        }
        shared.lock().troubles.clear();
        keep_list(&shared, &mut has_failed);
        assert!(has_failed && shared.lock().troubles.is_empty(), "it does not come back after the player has read it");
        shared.lock().troubles.insert(Trouble::ListUnsaved, "not yet".into());
        let before = shared.revision();
        keep_list(&shared, &mut has_failed);
        assert!(!has_failed && shared.lock().troubles.is_empty() && shared.revision() != before);
        let before = shared.revision();
        keep_list(&shared, &mut has_failed);
        assert_eq!(shared.revision(), before, "there is nothing to tell");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_and_told_once() {
        let damaged = |is_known| Damaged { copy: Some("list.damaged.json".into()), is_known };
        let told = |saved: &str, damaged: Option<Damaged>| {
            let shared = Shared::default();
            shared.restore_list(saved, || damaged.expect("nothing is wrong with this one"));
            let troubles = std::mem::take(&mut shared.lock().troubles);
            troubles.into_iter().collect::<Vec<_>>()
        };
        let one = r#"{"items": [{"id": 1, "text": "from the next version"}]}"#;
        let two = r#"{"items": [7], "shop": {"sales": ["today"]}}"#;
        for (saved, trouble, what) in [
            ("{\"items\": [", Trouble::ListDamaged, "The list was damaged. It begins anew"),
            (one, Trouble::ItemsLost, "One saved item could not be read. The others are here"),
            (two, Trouble::ItemsLost, "2 saved items could not be read. The others are here"),
        ] {
            let wanted = (trouble, format!("{what}, and the old file is kept as list.damaged.json"));
            assert_eq!(told(saved, Some(damaged(false))), [wanted]);
            assert_eq!(told(saved, Some(damaged(true))), [], "it is the same file as the last time");
        }
        assert_eq!(told("{}", None), []);
    }

    // An optimised build does not look for these two mistakes.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "locked the state, and")]
    fn nobody_waits_for_another_thread_with_the_state_locked() {
        let shared = Shared::default();
        drop(shared.wait(shared.lock(), Some(Instant::now())));
        must_be_unlocked();
        let _state = shared.lock();
        drop(Shared::default().lock());
        must_be_unlocked();
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "locked the state already")]
    fn nobody_waits_for_itself() {
        let shared = Shared::default();
        let _state = shared.lock();
        let _ = shared.lock();
    }
}
