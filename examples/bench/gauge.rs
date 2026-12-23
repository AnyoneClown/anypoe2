//! Measures the time something takes, how often it asks for memory, and how much of it it keeps.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

struct Counting;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
/// Memory in use right now, in bytes.
static IN_USE: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        IN_USE.fetch_add(layout.size() as u64, Relaxed);
        System.alloc(layout)
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        IN_USE.fetch_add(layout.size() as u64, Relaxed);
        System.alloc_zeroed(layout)
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        IN_USE.fetch_sub(layout.size() as u64, Relaxed);
        System.dealloc(pointer, layout)
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        IN_USE.fetch_add(size as u64, Relaxed);
        IN_USE.fetch_sub(layout.size() as u64, Relaxed);
        System.realloc(pointer, layout, size)
    }
}

#[global_allocator]
static MEMORY: Counting = Counting;

/// Without any words on the command line everything is measured.
fn is_wanted(name: &str) -> bool {
    let mut words = std::env::args().skip(1).peekable();
    words.peek().is_none() || words.any(|word| name.contains(&word))
}

/// Runs it for about a second, but at least five times.
pub fn measure<R>(name: &str, mut run: impl FnMut() -> R) {
    if !is_wanted(name) {
        return;
    }
    black_box(run());
    let (start, before) = (Instant::now(), ALLOCATIONS.load(Relaxed));
    let mut times = Vec::with_capacity(1 << 20);
    while times.len() < 5 || (start.elapsed() < Duration::from_millis(900) && times.len() < times.capacity()) {
        let one = Instant::now();
        black_box(run());
        times.push(one.elapsed());
    }
    let allocations = (ALLOCATIONS.load(Relaxed) - before) / times.len() as u64;
    times.sort_unstable();
    println!("{name:<58}{:>12.2} µs{allocations:>10} allocations", times[times.len() / 2].as_secs_f64() * 1e6);
}

/// The same for what is done only once in the whole life of the program.
pub fn measure_once<R>(name: &str, run: impl FnOnce() -> R) {
    let start = Instant::now();
    black_box(run());
    println!("{name:<58}{:>12.2} µs", start.elapsed().as_secs_f64() * 1e6);
}

/// How much memory its result keeps for as long as it is there.
pub fn weigh<R>(name: &str, run: impl FnOnce() -> R) {
    if is_wanted(name) {
        let before = IN_USE.load(Relaxed);
        let result = black_box(run());
        let after = IN_USE.load(Relaxed);
        drop(result);
        println!("{name:<58}{:>12.2} MB", after.saturating_sub(before) as f64 / 1e6);
    }
}
