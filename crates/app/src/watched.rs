//! A value that knows how many times it may have been changed.

use std::cell::Cell;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

/// Everyone who gets the value to write it is counted, so nobody has to report a change, and no change
/// can be forgotten. Whoever shows the value compares [`Watched::revision`] with the one shown last.
#[derive(Default)]
pub struct Watched<T> {
    value: T,
    revision: u64,
}

impl<T> Watched<T> {
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

impl<T> Deref for Watched<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Watched<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.revision += 1;
        &mut self.value
    }
}

/// The same for a value behind a lock: its changes are counted outside, where they can be seen without
/// waiting for the lock.
pub struct Locked<'a, G> {
    pub(super) guard: G,
    pub(super) revision: &'a AtomicU64,
    pub(super) held: Held,
}

thread_local! {
    /// The address of what this thread has locked, or zero.
    #[allow(clippy::missing_const_for_thread_local)] // it is `const`, but Clippy does not see it on this target
    static HELD: Cell<usize> = const { Cell::new(0) };
}

/// Lives for as long as the lock, and keeps what this thread had locked before.
pub(super) struct Held(usize);

impl Held {
    /// A thread that locks the same value twice waits for itself for ever. While the program is being
    /// developed, this tells where.
    #[track_caller]
    pub(super) fn new<T>(value: &T) -> Self {
        let address = std::ptr::from_ref(value) as usize;
        debug_assert_ne!(HELD.get(), address, "this thread has locked the state already");
        Self(HELD.replace(address))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        HELD.set(self.0);
    }
}

/// To be called before everything that may wait for another thread, because that one may be waiting for
/// the state.
#[track_caller]
pub fn must_be_unlocked() {
    debug_assert_eq!(HELD.get(), 0, "this thread has locked the state, and the one it is about to wait for may need it");
}

impl<G> Locked<'_, G> {
    /// The value cannot change while it is locked, so this is the number of what is seen now.
    pub fn revision(&self) -> u64 {
        self.revision.load(SeqCst)
    }
}

impl<G: Deref> Deref for Locked<'_, G> {
    type Target = G::Target;

    fn deref(&self) -> &G::Target {
        &self.guard
    }
}

impl<G: DerefMut> DerefMut for Locked<'_, G> {
    fn deref_mut(&mut self) -> &mut G::Target {
        self.revision.fetch_add(1, SeqCst);
        &mut self.guard
    }
}
