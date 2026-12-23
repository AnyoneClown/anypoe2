//! The state as the threads share it.

use super::watched::Locked;
use super::State;
use crate::settings::Settings;
use eframe::egui;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

pub type LockedState<'a> = Locked<'a, MutexGuard<'a, State>>;

#[derive(Default)]
pub struct Shared {
    state: Mutex<State>,
    /// How many times the state may have been changed.
    revision: AtomicU64,
    wake: Condvar,
    context: OnceLock<egui::Context>,
    /// Held while the settings are being saved.
    saving: Mutex<()>,
}

impl Shared {
    pub fn new(settings: Settings) -> Arc<Self> {
        let shared = Self::default();
        {
            let mut state = shared.lock();
            state.settings = settings;
            state.network_changed = true; // nothing is known about it yet
        }
        Arc::new(shared)
    }

    pub fn lock(&self) -> LockedState<'_> {
        // A panic in another thread does not make the list unusable.
        Locked { guard: self.state.lock().unwrap_or_else(|e| e.into_inner()), revision: &self.revision }
    }

    /// While this stays the same, so does the state. Does not wait for whoever holds the lock.
    pub fn revision(&self) -> u64 {
        self.revision.load(SeqCst)
    }

    /// Lets the others have the state until something in it changes, or until this moment.
    pub(super) fn wait<'a>(&'a self, state: LockedState<'a>, until: Option<Instant>) -> LockedState<'a> {
        let guard = match until {
            Some(until) => {
                let wait = self.wake.wait_timeout(state.guard, until.saturating_duration_since(Instant::now()));
                wait.unwrap_or_else(|e| e.into_inner()).0
            }
            None => self.wake.wait(state.guard).unwrap_or_else(|e| e.into_inner()),
        };
        Locked { guard, revision: &self.revision }
    }

    /// Two threads save the settings, and whoever comes last must write the last ones. Not to be
    /// called while the state is locked.
    pub fn save_settings(&self) -> io::Result<()> {
        self.save_with(Settings::save)
    }

    fn save_with(&self, write: impl FnOnce(&Settings) -> io::Result<()>) -> io::Result<()> {
        let _turn = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        let settings = self.lock().settings.clone();
        write(&settings)
    }

    /// Opens or closes the details, also for the next start of the program. Not to be called while the
    /// state is locked.
    pub fn show_details(self: &Arc<Self>, open: bool) {
        self.show_details_with(open, Settings::save);
    }

    fn show_details_with(self: &Arc<Self>, open: bool, write: impl FnOnce(&Settings) -> io::Result<()> + Send + 'static) {
        {
            let mut state = self.lock();
            if std::mem::replace(&mut state.settings.details_open, open) == open {
                return;
            }
            // They take their place from the list, and the item they are about must stay in sight.
            state.picks += open as u64;
        }
        // The panel does not wait for the disk. Whoever saves something important tells when that fails.
        let shared = self.clone();
        std::thread::spawn(move || shared.save_with(write));
    }

    pub fn attach(&self, context: &egui::Context) {
        let _ = self.context.set(context.clone());
    }

    /// Wakes the pricing thread and redraws the window.
    pub fn changed(&self) {
        self.wake.notify_all();
        self.redraw_after(Duration::ZERO);
    }

    pub(super) fn redraw_after(&self, delay: Duration) {
        if let Some(context) = self.context.get() {
            context.request_repaint_after(delay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::thread;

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
    fn the_last_settings_are_the_saved_ones() {
        let (shared, file) = (Shared::default(), Mutex::new(Settings::default()));
        let write = |settings: &Settings| {
            *file.lock().unwrap() = settings.clone();
            Ok(())
        };
        let ((started, wait_for_start), (saved, wait_for_save)) = (channel(), channel());
        thread::scope(|scope| {
            let (shared, write) = (&shared, &write);
            scope.spawn(move || {
                shared.lock().settings.undercut = 7;
                let slowly = |settings: &Settings| {
                    started.send(()).unwrap();
                    // The other thread is not going to get there first.
                    let _ = wait_for_save.recv_timeout(Duration::from_millis(100));
                    write(settings)
                };
                shared.save_with(slowly).unwrap();
            });
            wait_for_start.recv().unwrap();
            shared.lock().settings.opacity = 70;
            shared.save_with(write).unwrap();
            let _ = saved.send(());
        });
        let saved = file.lock().unwrap().clone();
        assert_eq!((saved.undercut, saved.opacity), (7, 70));
        assert_eq!(saved, shared.lock().settings);
    }

    #[test]
    fn the_details_are_saved_when_they_open_or_close() {
        let (shared, (saved, file)) = (Arc::new(Shared::default()), channel());
        for (open, is_new) in [(true, true), (true, false), (false, true), (false, false)] {
            let saved = saved.clone();
            shared.show_details_with(open, move |settings| {
                let _ = saved.send(settings.details_open);
                Ok(())
            });
            assert_eq!(shared.lock().settings.details_open, open);
            let wait = Duration::from_millis(if is_new { 5000 } else { 20 });
            assert_eq!(file.recv_timeout(wait).ok(), is_new.then_some(open));
        }
    }
}
