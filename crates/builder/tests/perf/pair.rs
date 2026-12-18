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

use std::cell::Cell;

thread_local! {
    static NESTING: Cell<(u32, usize)> = const { Cell::new((0, 0)) };
}

unsafe extern "system" {
    fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
}

/// Written from the decision alone (at most 1024 nested activations and a
/// margin of 1 MiB, or a quarter of a small stack, kept free): a program by
/// hand that honours it carries these checks too.
fn stack_floor() -> usize {
    let (mut low, mut high) = (0_usize, 0_usize);
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    low + (1024 * 1024).min((high - low) / 4)
}

/// Remembers the depth and the floor it was entered with, as a careful
/// handwritten program would, so that neither its checks nor its end ask the
/// thread again.
struct Nested {
    depth: u32,
    floor: usize,
}

impl Drop for Nested {
    fn drop(&mut self) {
        NESTING.with(|cell| cell.set((self.depth, self.floor)));
    }
}

fn refuse(depth: u32, floor: usize, here: usize) -> Result<(), u32> {
    if depth >= 1024 {
        return Err(4);
    }
    if here < floor {
        return Err(5);
    }
    Ok(())
}

fn nest() -> Result<Nested, u32> {
    let marker = 0_u8;
    let here = std::ptr::addr_of!(marker) as usize;
    NESTING.with(|cell| {
        let (depth, held) = cell.get();
        let floor = if held == 0 { stack_floor() } else { held };
        refuse(depth, floor, here)?;
        cell.set((depth + 1, floor));
        Ok(Nested { depth, floor })
    })
}

fn look(nested: &Nested) -> Result<(), u32> {
    let marker = 0_u8;
    let here = std::ptr::addr_of!(marker) as usize;
    refuse(nested.depth + 1, nested.floor, here)
}

fn leaf_hand(x: i64) -> Result<i64, u32> {
    x.checked_add(x).ok_or(1_u32)
}

/// A function of another crate is always a call that hands back a `Result`;
/// the handwritten side is made one too, so that both pay it.
#[inline(never)]
fn twice_inner(x: i64) -> Result<i64, u32> {
    let _nested = nest()?;
    look(&_nested)?;
    leaf_hand(x)
}

#[inline(never)]
fn twice_contract(x: i64) -> i64 {
    twice_inner(x).unwrap_or(0)
}

fn twice_with_contract() -> i64 {
    let mut acc = 0_i64;
    for i in 0..POLY_CALLS {
        acc ^= twice_contract(black_box(i & 0xFFFF));
    }
    acc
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

/// The loop of the graph: the remaining count is worked out by a checked
/// subtraction, compared with zero, and the counter advances by a checked addition.
#[inline(never)]
fn fill_hand(n: i64) -> Result<i64, u32> {
    let mut items: Vec<i64> = Vec::new();
    let mut counter = 0_i64;
    loop {
        if n.checked_sub(counter).ok_or(1_u32)? == 0 {
            return Ok(items.len() as i64);
        }
        items.push(counter);
        counter = counter.checked_add(1).ok_or(2_u32)?;
    }
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
enum Kind { Overflow, A, B, C, D, E, F, G, H, I, J, K }
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct Fail { site: u32, kind: Kind }

fn plus(l: i64, r: i64, site: u32) -> Result<i64, Fail> {
    l.checked_add(r).ok_or(Fail { site, kind: Kind::Overflow })
}
fn minus(l: i64, r: i64, site: u32) -> Result<i64, Fail> {
    l.checked_sub(r).ok_or(Fail { site, kind: Kind::Overflow })
}

/// The same loop with the same error type as the generated code, to attribute the gap.
#[inline(never)]
fn fill_alike(n: i64) -> Result<i64, Fail> {
    let mut items: Vec<i64> = Vec::new();
    let mut counter = 0_i64;
    loop {
        if minus(n, counter, 16)? == 0 {
            return Ok(items.len() as i64);
        }
        items.push(counter);
        counter = plus(counter, 1, 26)?;
    }
}

fn fill_alike_large() -> i64 {
    let mut acc = 0_i64;
    for _ in 0..LARGE_RUNS {
        acc ^= black_box(fill_alike(black_box(LARGE)).map_or(-1, |v| v));
    }
    acc
}

/// The same loop without those checks, kept to show what they cost.
#[inline(never)]
fn fill_bare(n: i64) -> i64 {
    let mut items: Vec<i64> = Vec::new();
    for i in 0..n {
        items.push(i);
    }
    items.len() as i64
}

const SMALL: i64 = 1_000;
const LARGE: i64 = 10_000;
/// Repetitions per sample, so that a sample lasts long enough to be timed.
const SMALL_RUNS: i64 = 200;
const LARGE_RUNS: i64 = 20;

fn fill_generated(n: i64, runs: i64) -> i64 {
    let mut acc = 0_i64;
    for _ in 0..runs {
        acc ^= black_box(FILL_NAME(black_box(n)).unwrap_or(-1));
    }
    acc
}

fn fill_handwritten(n: i64, runs: i64) -> i64 {
    let mut acc = 0_i64;
    for _ in 0..runs {
        acc ^= black_box(fill_hand(black_box(n)).unwrap_or(-1));
    }
    acc
}

fn fill_unchecked(n: i64, runs: i64) -> i64 {
    let mut acc = 0_i64;
    for _ in 0..runs {
        acc ^= black_box(fill_bare(black_box(n)));
    }
    acc
}

fn fill_generated_small() -> i64 {
    fill_generated(SMALL, SMALL_RUNS)
}
fn fill_handwritten_small() -> i64 {
    fill_handwritten(SMALL, SMALL_RUNS)
}
fn fill_unchecked_small() -> i64 {
    fill_unchecked(SMALL, SMALL_RUNS)
}
fn fill_generated_large() -> i64 {
    fill_generated(LARGE, LARGE_RUNS)
}
fn fill_handwritten_large() -> i64 {
    fill_handwritten(LARGE, LARGE_RUNS)
}
fn fill_unchecked_large() -> i64 {
    fill_unchecked(LARGE, LARGE_RUNS)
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
    // The call that carries the depth and stack contract, against a hand-written
    // one that carries it too, and against one that does not.
    pair("calls", twice_generated, twice_with_contract, POLY_CALLS);
    pair("calls without the contract", twice_generated, twice_handwritten, POLY_CALLS);
    // The same loop with the same checks, and without them.
    pair("fill 1k", fill_generated_small, fill_handwritten_small, SMALL * SMALL_RUNS);
    pair("fill 10k", fill_generated_large, fill_handwritten_large, LARGE * LARGE_RUNS);
    pair("fill 10k same error type", fill_generated_large, fill_alike_large, LARGE * LARGE_RUNS);
    pair("fill 1k without the checks", fill_generated_small, fill_unchecked_small, SMALL * SMALL_RUNS);
    pair("fill 10k without the checks", fill_generated_large, fill_unchecked_large, LARGE * LARGE_RUNS);
}
