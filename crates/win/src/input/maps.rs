//! The presses that are about the maps: a look at the experience, and the clock.

use super::copy::is_over_panel;
use super::{Input, CLOCK_MS, INPUT_THREAD, MSG_LOOKED, TIMER_CLOCK};
use crate::clock::place_of;
use crate::experience::{above_words, look, read, Reading};
use crate::game::{cursor, game_area, game_is_active};
use crate::panel;
use marks::{Area, Point, Tip};
use settings::Command;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering::SeqCst;
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, PostThreadMessageW, SetTimer};

/// Reading gives up sooner than this. After that its answer has got lost, and the next press counts again.
const LOST: Duration = Duration::from_secs(10);
/// How it has ended.
const READ: usize = 0;
const UNCLEAR: usize = 1;
const IMPOSSIBLE: usize = 2;
const COVERED: usize = 3;
/// Windows needs no longer than this to draw the screen without a window that has just been hidden.
const GONE: Duration = Duration::from_millis(50);

/// The experience that is being read.
pub(super) struct Looking {
    /// Where it is going to be told.
    point: Point,
    since: Instant,
    /// The player has not asked for anything else since then.
    is_wanted: bool,
}

impl Input {
    /// Reads what the game tells about the experience: one picture of these words for this press, and no key for the game.
    pub(super) fn look_at_experience(&mut self, game: Area) {
        let cursor = cursor();
        let point = above_words(game, cursor);
        if let Some(looking) = self.looking.as_mut().filter(|looking| looking.since.elapsed() < LOST) {
            looking.is_wanted = true; // it is about to be told
            return;
        }
        // The game tells nothing while the cursor is over the panel.
        if is_over_panel(cursor) {
            return self.say(&self.words_for_covered(), point);
        }
        if self.tip.is_visible() {
            self.tip.hide(); // it may be where the words are
            sleep(GONE);
        }
        let Some(picture) = look(game, cursor, panel::covered()) else {
            return self.say("Windows does not show the screen", point);
        };
        let since = Instant::now();
        self.looking = Some(Looking { point, since, is_wanted: true });
        self.show_tip(Tip::waiting(point, since));
        let shared = self.shared.clone();
        let at = shared.lock().maps.now();
        spawn(move || {
            // Whatever happens, somebody waits for the message.
            let reading = catch_unwind(AssertUnwindSafe(|| read(&picture))).unwrap_or(Reading::Unclear);
            let result = match reading {
                Reading::Done(experience) => {
                    shared.lock().maps.look(at, experience);
                    shared.changed();
                    READ
                }
                Reading::Unclear if picture.is_covered => COVERED,
                Reading::Unclear => UNCLEAR,
                Reading::Impossible => IMPOSSIBLE,
            };
            unsafe { PostThreadMessageW(INPUT_THREAD.load(SeqCst), MSG_LOOKED, result, 0) };
        });
    }

    pub(super) fn on_looked(&mut self, result: usize) {
        let Some(Looking { point, is_wanted: true, .. }) = self.looking.take() else { return };
        match result {
            READ => self.show_tip(Tip::progress(point, Instant::now())),
            COVERED => self.say(&self.words_for_covered(), point),
            IMPOSSIBLE => self.say("Add English to the languages of Windows, so that it can read the numbers", point),
            _ => self.say("Hold the cursor on the experience bar until its numbers appear", point),
        }
    }

    fn words_for_covered(&self) -> String {
        match self.options.hotkeys[Command::Toggle as usize] {
            Some(key) => format!("Hide the panel with {key} first: it may cover the numbers"),
            None => "Hide the panel first: it may cover the numbers".into(),
        }
    }

    /// The player has asked for something else, or has hidden everything. The experience is still noted, but not told.
    pub(super) fn stop_looking(&mut self) {
        if let Some(looking) = &mut self.looking {
            looking.is_wanted = false;
        }
    }

    /// Puts the clock where the cursor is, or takes it away.
    pub(super) fn switch_clock(&mut self) {
        let Some(game) = game_area() else { return };
        let place = place_of(game, cursor());
        {
            let mut state = self.shared.lock();
            let settings = &mut state.settings;
            settings.clock = !settings.clock;
            if settings.clock {
                settings.clock_place = Some(place);
            }
        }
        self.shared.save_settings_later();
        self.shared.changed();
        self.update_clock(game_is_active());
    }

    /// Shows or hides the clock. Its timer runs only while it can be seen.
    pub(super) fn update_clock(&mut self, active: bool) {
        let is_shown = match game_area().filter(|_| active) {
            Some(game) => self.clock.update(&self.shared, game),
            None => {
                self.clock.hide();
                false
            }
        };
        if is_shown != std::mem::replace(&mut self.has_clock, is_shown) {
            if is_shown {
                unsafe { SetTimer(self.window, TIMER_CLOCK, CLOCK_MS, None) };
            } else {
                unsafe { KillTimer(self.window, TIMER_CLOCK) };
            }
        }
    }
}
