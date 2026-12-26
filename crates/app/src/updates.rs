//! Looks for newer versions of the program, and brings one when the player wants it.

use super::Shared;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::{sleep, spawn};
use std::time::Duration;
use update::Release;

/// The first prices are more important than this.
const FIRST_AFTER: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Update {
    /// This is the newest version, or nobody knows better.
    #[default]
    None,
    Ready(Release),
    Loading(Release),
    /// The setup is on the disk. It waits for the program to be closed.
    Loaded(Release, PathBuf),
    Failed(Release, String),
}

/// Asks a few times a day for as long as the program is open. When it does not work, there is nothing to tell: the
/// player has not asked for anything.
pub fn run_updates(shared: Arc<Shared>) {
    let _ = catch_unwind(update::clean);
    sleep(FIRST_AFTER);
    loop {
        look_for_update(&shared, update::latest);
        sleep(EVERY);
    }
}

/// A mistake in it is like an answer that does not come: it is tried again the next time.
fn look_for_update(shared: &Shared, latest: impl Fn() -> Result<Option<Release>, String>) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(Some(release)) = latest() {
            shared.offer_update(release);
        }
    }));
}

impl Shared {
    fn offer_update(&self, release: Release) {
        {
            let mut state = self.lock();
            if matches!(state.update, Update::Loading(_) | Update::Loaded(..)) || state.update == Update::Ready(release.clone()) {
                return;
            }
            state.update = Update::Ready(release);
        }
        self.changed();
    }

    /// Loads the version that was offered. Not to be called while the state is locked.
    pub fn load_update(self: &Arc<Self>) {
        let release = match &self.lock().update {
            Update::Ready(release) | Update::Failed(release, _) => release.clone(),
            _ => return,
        };
        let Some(setup) = release.setup.clone() else { return };
        self.lock().update = Update::Loading(release.clone());
        let shared = self.clone();
        spawn(move || {
            // Whatever happens, the player is not told for ever that it is being loaded.
            let loaded = catch_unwind(|| update::download(&setup)).unwrap_or_else(|_| Err("internal error".into()));
            shared.lock().update = match loaded {
                Ok(path) => Update::Loaded(release, path),
                Err(why) => Update::Failed(release, why),
            };
            shared.changed();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use settings::Settings;

    fn release(version: &str) -> Release {
        Release { version: version.into(), page: "https://page".into(), setup: None }
    }

    #[test]
    fn a_newer_version_is_offered_once_and_not_during_an_update() {
        let shared = Shared::new(Settings::default());
        shared.offer_update(release("1.0.0"));
        assert_eq!(shared.lock().update, Update::Ready(release("1.0.0")));
        let revision = shared.revision();
        shared.offer_update(release("1.0.0"));
        assert_eq!(shared.revision(), revision, "nothing new was written");
        shared.offer_update(release("1.0.1"));
        assert_eq!(shared.lock().update, Update::Ready(release("1.0.1")));
        shared.lock().update = Update::Loading(release("1.0.1"));
        shared.offer_update(release("1.0.2"));
        assert_eq!(shared.lock().update, Update::Loading(release("1.0.1")));
    }

    #[test]
    fn a_mistake_while_looking_does_not_end_it() {
        let shared = Shared::new(Settings::default());
        look_for_update(&shared, || panic!("made up"));
        assert_eq!(shared.lock().update, Update::None);
        look_for_update(&shared, || Ok(Some(release("1.0.0"))));
        assert_eq!(shared.lock().update, Update::Ready(release("1.0.0")));
    }

    #[test]
    fn without_a_setup_there_is_nothing_to_load() {
        let shared = Shared::new(Settings::default());
        shared.load_update();
        assert_eq!(shared.lock().update, Update::None);
        shared.offer_update(release("1.0.0"));
        shared.load_update();
        assert_eq!(shared.lock().update, Update::Ready(release("1.0.0")));
    }
}
