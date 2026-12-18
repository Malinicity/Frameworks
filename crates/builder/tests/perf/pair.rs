//! Paired timing of generated and handwritten functions, with allocation counts.

use frameworks_game::{COUNT_NAME, FILL_NAME, POLY_NAME, TWICE_NAME};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static COUNTER: Counting = Counting;

#[inline(always)]
fn poly_hand(a: i64, b: i64) -> Result<i64, u32> {
    let sum = a.checked_add(b).ok_or(1_u32)?;
    let gap = a.checked_sub(b).ok_or(2_u32)?;
    sum.checked_mul(gap).ok_or(3_u32)
}

#[inline(never)]
fn count_hand() -> Result<i64, u32> {
    let (mut total, mut counter) = (0_i64, 0_i64);
    loop {
        if counter == 1_000_000 {
            return Ok(total);
        }
        total = total.checked_add(counter).ok_or(1_u32)?;
        counter = counter.checked_add(1).ok_or(2_u32)?;
    }
}

#[inline(never)]
fn twice_called(x: i64) -> i64 {
    TWICE_NAME(x).unwrap_or(0)
}

#[inline(never)]
fn twice_hand(x: i64) -> i64 {
    x.checked_add(x).unwrap_or(0)
}

fn twice_generated() -> i64 {
    let mut acc = 0_i64;
    for i in 0..POLY_CALLS {
        acc ^= twice_called(black_box(i & 0xFFFF));
    }
    acc
}

fn twice_handwritten() -> i64 {
    let mut acc = 0_i64;
    for i in 0..POLY_CALLS {
        acc ^= twice_hand(black_box(i & 0xFFFF));
    }
    acc
}

#[inline(never)]
fn fill_hand(n: i64) -> i64 {
    let mut items: Vec<i64> = Vec::new();
    for i in 0..n {
        items.push(i);
    }
    items.len() as i64
}

fn fill_generated_small() -> i64 {
    black_box(FILL_NAME(black_box(1_000)).unwrap_or(-1))
}

fn fill_handwritten_small() -> i64 {
    black_box(fill_hand(black_box(1_000)))
}

fn fill_generated_large() -> i64 {
    black_box(FILL_NAME(black_box(10_000)).unwrap_or(-1))
}

fn fill_handwritten_large() -> i64 {
    black_box(fill_hand(black_box(10_000)))
}

const POLY_CALLS: i64 = 4_000_000;
const SAMPLES: usize = 31;
const COUNT_RUNS: i64 = 16;

/// One call of the generated function behind a call of its own, so that it costs
/// what the handwritten one costs: a call, not a function rustc folded into the loop.
#[inline(never)]
fn poly_called(a: i64, b: i64) -> i64 {
    POLY_NAME(a, b).unwrap_or(0)
}

#[inline(never)]
fn poly_hand_called(a: i64, b: i64) -> i64 {
    poly_hand(a, b).unwrap_or(0)
}

fn poly_generated() -> i64 {
    let mut acc = 0_i64;
    for i in 0..POLY_CALLS {
        let (a, b) = (black_box(i & 0xFFFF), black_box((i >> 3) & 0xFFFF));
        acc ^= poly_called(a, b);
    }
    acc
}

fn poly_handwritten() -> i64 {
    let mut acc = 0_i64;
    for i in 0..POLY_CALLS {
        let (a, b) = (black_box(i & 0xFFFF), black_box((i >> 3) & 0xFFFF));
        acc ^= poly_hand_called(a, b);
    }
    acc
}

fn count_generated() -> i64 {
    let mut acc = 0_i64;
    for _ in 0..COUNT_RUNS {
        acc ^= black_box(COUNT_NAME().unwrap_or(-1));
    }
    acc
}

fn count_handwritten() -> i64 {
    let mut acc = 0_i64;
    for _ in 0..COUNT_RUNS {
        acc ^= black_box(count_hand().unwrap_or(-1));
    }
    acc
}

/// Nanoseconds per unit of work for one run, and the allocations it made.
fn once(work: fn() -> i64, units: i64) -> (f64, u64) {
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let started = Instant::now();
    let result = black_box(work());
    let elapsed = started.elapsed().as_nanos() as f64;
    let made = ALLOCATIONS.load(Ordering::Relaxed) - before;
    black_box(result);
    (elapsed / units as f64, made)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let at = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[at]
}

fn pair(name: &str, generated: fn() -> i64, handwritten: fn() -> i64, units: i64) {
    assert_eq!(generated(), handwritten(), "{name}: the two sides disagree");
    let (mut g, mut h) = (Vec::new(), Vec::new());
    let (mut ga, mut ha) = (0, 0);
    for round in 0..SAMPLES {
        // Alternate which side runs first so neither one owns the warm cache.
        let order = if round % 2 == 0 { [true, false] } else { [false, true] };
        for generated_first in order {
            if generated_first {
                let (t, a) = once(generated, units);
                g.push(t);
                ga = a;
            } else {
                let (t, a) = once(handwritten, units);
                h.push(t);
                ha = a;
            }
        }
    }
    g.sort_by(f64::total_cmp);
    h.sort_by(f64::total_cmp);
    println!("{name}: raw generated ns/unit {g:?}");
    println!("{name}: raw handwritten ns/unit {h:?}");
    for (label, p) in [("p50", 0.5), ("p95", 0.95), ("p99", 0.99)] {
        let (a, b) = (percentile(&g, p), percentile(&h, p));
        println!(
            "{name} {label}: generated {a:.3} ns, handwritten {b:.3} ns, ratio {:.3}",
            a / b
        );
    }
    println!(
        "{name} allocations per call: generated {} handwritten {}",
        ga / units as u64,
        ha / units as u64
    );
}

fn main() {
    pair("poly", poly_generated, poly_handwritten, POLY_CALLS);
    pair(
        "count",
        count_generated,
        count_handwritten,
        1_000_000 * COUNT_RUNS,
    );
    pair("calls", twice_generated, twice_handwritten, POLY_CALLS);
    pair("fill 1k", fill_generated_small, fill_handwritten_small, 1_000);
    pair("fill 10k", fill_generated_large, fill_handwritten_large, 10_000);
}
