//! Paired timing of generated and handwritten functions, with allocation
//! counts. Every result is checked before and while it is timed: a function
//! that fails is never counted as a fast one.
//!
//! One line per series and round on standard output, tab separated:
//! name, round, order, calls, units, generated ns, handwritten ns, generated
//! allocations, handwritten allocations, generated result, handwritten result.

mod hand;

use frameworks_game::{COUNT_NAME, FILL_NAME, FaultKind, POLY_NAME, TWICE_NAME};
use hand::{count_hand, fill_alike, fill_bare, fill_hand, poly_hand, twice_inner};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::io::Write;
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

/// `cpu_set_t` of glibc: 1024 processors, one bit each.
#[repr(C)]
struct CpuSet {
    bits: [u64; 16],
}

unsafe extern "C" {
    fn sched_setaffinity(thread: i32, size: usize, mask: *const CpuSet) -> i32;
    fn sched_getcpu() -> i32;
}

/// Keeps both sides of every pair on one logical processor. A processor with
/// cores of two kinds times the same code twice as long on one as on the
/// other, so a migration between two samples would read as a difference
/// between the sides. `FRAMEWORKS_PERF_PROCESSOR` names another one. That the
/// thread runs there afterwards is checked and told, not assumed.
fn pin() -> Result<(), &'static str> {
    let processor: u32 = match std::env::var("FRAMEWORKS_PERF_PROCESSOR") {
        Ok(text) => text.parse().map_err(|_| "not a processor number")?,
        Err(_) => 2,
    };
    let mut mask = CpuSet { bits: [0; 16] };
    let word = usize::try_from(processor / u64::BITS).map_err(|_| "no such processor")?;
    *mask.bits.get_mut(word).ok_or("no such processor")? = 1_u64 << (processor % u64::BITS);
    // SAFETY: the mask is a live local of the size given; thread 0 is the
    // calling one.
    if unsafe { sched_setaffinity(0, size_of::<CpuSet>(), &mask) } != 0 {
        return Err("no such processor");
    }
    // SAFETY: the call takes nothing and only reads where the thread runs.
    if u32::try_from(unsafe { sched_getcpu() }) != Ok(processor) {
        return Err("the thread did not move to the processor");
    }
    let mut out = std::io::stderr().lock();
    writeln!(out, "PROCESSOR\t{processor}").map_err(|_| "no standard error")?;
    Ok(())
}

const SMALL: i64 = 1_000;
const LARGE: i64 = 10_000;
/// Repetitions per sample, so that a sample lasts long enough to be timed.
const SMALL_RUNS: i64 = 4_000;
const LARGE_RUNS: i64 = 200;
const POLY_CALLS: i64 = 4_000_000;
const COUNT_RUNS: i64 = 16;
const COUNT_TO: i64 = 1_000_000;
const SAMPLES: usize = 100;

type Work = fn() -> Result<u64, &'static str>;

/// Every result of a batch counted in, with the index of its call.
fn fold(sum: u64, result: i64, index: i64) -> u64 {
    sum.wrapping_add(black_box(result) as u64)
        .wrapping_add(index as u64)
}

/// One call behind a call of its own, so that each side costs a call and not
/// a function rustc folded into the loop.
#[inline(never)]
fn poly_called(a: i64, b: i64) -> Result<i64, &'static str> {
    POLY_NAME(a, b).map_err(|_| "the generated polynomial failed")
}

#[inline(never)]
fn poly_hand_called(a: i64, b: i64) -> Result<i64, &'static str> {
    poly_hand(a, b).map_err(|_| "the handwritten polynomial failed")
}

#[inline(never)]
fn twice_called(x: i64) -> Result<i64, &'static str> {
    TWICE_NAME(x).map_err(|_| "the generated call failed")
}

#[inline(never)]
fn twice_contract(x: i64) -> Result<i64, &'static str> {
    twice_inner(x).map_err(|_| "the handwritten call failed")
}

/// A control without the depth and stack contract.
#[inline(never)]
fn twice_hand(x: i64) -> Result<i64, &'static str> {
    x.checked_add(x).ok_or("the handwritten sum failed")
}

fn poly_batch(of: fn(i64, i64) -> Result<i64, &'static str>) -> Result<u64, &'static str> {
    let mut sum = 0_u64;
    for i in 0..POLY_CALLS {
        let (a, b) = (black_box(i & 0xFFFF), black_box((i >> 3) & 0xFFFF));
        sum = fold(sum, of(a, b)?, i);
    }
    Ok(sum)
}

fn poly_generated() -> Result<u64, &'static str> {
    poly_batch(poly_called)
}

fn poly_handwritten() -> Result<u64, &'static str> {
    poly_batch(poly_hand_called)
}

fn twice_batch(of: fn(i64) -> Result<i64, &'static str>) -> Result<u64, &'static str> {
    let mut sum = 0_u64;
    for i in 0..POLY_CALLS {
        sum = fold(sum, of(black_box(i & 0xFFFF))?, i);
    }
    Ok(sum)
}

fn twice_generated() -> Result<u64, &'static str> {
    twice_batch(twice_called)
}

fn twice_with_contract() -> Result<u64, &'static str> {
    twice_batch(twice_contract)
}

fn twice_handwritten() -> Result<u64, &'static str> {
    twice_batch(twice_hand)
}

fn count_generated() -> Result<u64, &'static str> {
    let mut sum = 0_u64;
    for i in 0..COUNT_RUNS {
        let held = COUNT_NAME().map_err(|_| "the generated loop failed")?;
        sum = fold(sum, held, i);
    }
    Ok(sum)
}

fn count_handwritten() -> Result<u64, &'static str> {
    let mut sum = 0_u64;
    for i in 0..COUNT_RUNS {
        let held = count_hand().map_err(|_| "the handwritten loop failed")?;
        sum = fold(sum, held, i);
    }
    Ok(sum)
}

fn fill_batch(
    n: i64,
    runs: i64,
    of: impl Fn(i64) -> Result<i64, &'static str>,
) -> Result<u64, &'static str> {
    let mut sum = 0_u64;
    for i in 0..runs {
        sum = fold(sum, of(black_box(n))?, i);
    }
    Ok(sum)
}

fn filled(n: i64) -> Result<i64, &'static str> {
    FILL_NAME(n).map_err(|_| "the generated fill failed")
}

fn filled_by_hand(n: i64) -> Result<i64, &'static str> {
    fill_hand(n).map_err(|_| "the handwritten fill failed")
}

fn filled_alike(n: i64) -> Result<i64, &'static str> {
    fill_alike(n).map_err(|_| "the fill with the same error type failed")
}

fn filled_bare(n: i64) -> Result<i64, &'static str> {
    Ok(fill_bare(n))
}

fn fill_generated_small() -> Result<u64, &'static str> {
    fill_batch(SMALL, SMALL_RUNS, filled)
}
fn fill_handwritten_small() -> Result<u64, &'static str> {
    fill_batch(SMALL, SMALL_RUNS, filled_by_hand)
}
fn fill_unchecked_small() -> Result<u64, &'static str> {
    fill_batch(SMALL, SMALL_RUNS, filled_bare)
}
fn fill_generated_large() -> Result<u64, &'static str> {
    fill_batch(LARGE, LARGE_RUNS, filled)
}
fn fill_handwritten_large() -> Result<u64, &'static str> {
    fill_batch(LARGE, LARGE_RUNS, filled_by_hand)
}
fn fill_alike_large() -> Result<u64, &'static str> {
    fill_batch(LARGE, LARGE_RUNS, filled_alike)
}
fn fill_unchecked_large() -> Result<u64, &'static str> {
    fill_batch(LARGE, LARGE_RUNS, filled_bare)
}

/// Every function answers what it should before any of it is timed, and an
/// overflow is a failure that says where it happened.
fn preflight() -> Result<(), &'static str> {
    for (a, b) in [(0, 0), (7, 3), (-9, 4), (65_535, 8_191)] {
        let expected = poly_hand(a, b).map_err(|_| "invalid polynomial fixture")?;
        if POLY_NAME(a, b).ok() != Some(expected) {
            return Err("wrong polynomial");
        }
    }
    for x in [-17_i64, 0, 21, 65_535] {
        let expected = x.checked_add(x).ok_or("invalid twice fixture")?;
        if TWICE_NAME(x).ok() != Some(expected) || twice_inner(x) != Ok(expected) {
            return Err("wrong twice result");
        }
    }
    for n in [0, 1, SMALL, LARGE] {
        if FILL_NAME(n).ok() != Some(n)
            || fill_hand(n) != Ok(n)
            || fill_alike(n).ok() != Some(n)
            || fill_bare(n) != n
        {
            return Err("wrong fill length");
        }
    }
    if COUNT_NAME().ok() != Some(499_999_500_000) || count_hand() != Ok(499_999_500_000) {
        return Err("wrong count");
    }
    let by_hand = [twice_inner(i64::MAX), poly_hand(i64::MAX, 1)];
    if by_hand.iter().any(Result::is_ok) {
        return Err("the handwritten side took an overflow");
    }
    // Where each generated failure says it happened, for the test to check.
    let mut out = std::io::stderr().lock();
    for (name, outcome) in [
        ("twice", TWICE_NAME(i64::MAX)),
        ("poly", POLY_NAME(i64::MAX, 1)),
    ] {
        let Err(fault) = outcome else {
            return Err("expected overflow");
        };
        if fault.kind != FaultKind::Overflow {
            return Err("expected overflow");
        }
        writeln!(out, "FAULT\t{name}\t{}", fault.site).map_err(|_| "no standard error")?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Sample {
    nanos: u128,
    allocations: u64,
    result: u64,
}

/// One run of a batch: its time, the allocations it made and what it added up
/// to. Nothing but the work is under the clock.
fn once(work: Work) -> Result<Sample, &'static str> {
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let start = Instant::now();
    let result = black_box(work());
    let nanos = start.elapsed().as_nanos();
    let after = ALLOCATIONS.load(Ordering::Relaxed);
    let allocations = after
        .checked_sub(before)
        .ok_or("allocation counter wrapped")?;
    Ok(Sample {
        nanos,
        allocations,
        result: result?,
    })
}

struct Series {
    name: &'static str,
    generated: Work,
    hand: Work,
    calls: i64,
    units_per_call: i64,
}

fn pair(series: &Series) -> Result<(), &'static str> {
    let calls = u64::try_from(series.calls).map_err(|_| "no calls")?;
    let each = u64::try_from(series.units_per_call).map_err(|_| "no units")?;
    let units = calls.checked_mul(each).ok_or("too many units")?;
    let (generated, hand) = (series.generated, series.hand);
    if generated()? != hand()? {
        return Err("warmup mismatch");
    }
    let mut rows = Vec::with_capacity(SAMPLES);
    for round in 0..SAMPLES {
        // Blocks of two rounds, ABBA then BAAB, so that neither side owns the
        // warm cache nor the drift of the clock.
        let order = if (round / 2 + round % 2).is_multiple_of(2) {
            "GH"
        } else {
            "HG"
        };
        let (g, h) = if order == "GH" {
            (once(generated)?, once(hand)?)
        } else {
            let h = once(hand)?;
            (once(generated)?, h)
        };
        if g.result != h.result {
            return Err("round mismatch");
        }
        rows.push((round, order, g, h));
    }
    let mut out = std::io::stdout().lock();
    for (round, order, g, h) in rows {
        writeln!(
            out,
            "{}\t{round}\t{order}\t{calls}\t{units}\t{}\t{}\t{}\t{}\t{}\t{}",
            series.name, g.nanos, h.nanos, g.allocations, h.allocations, g.result, h.result
        )
        .map_err(|_| "sample write failed")?;
    }
    out.flush().map_err(|_| "sample flush failed")
}

fn series(name: &'static str, generated: Work, hand: Work, calls: i64, each: i64) -> Series {
    Series {
        name,
        generated,
        hand,
        calls,
        units_per_call: each,
    }
}

/// All nine series, or the one named as the argument.
fn main() -> Result<(), &'static str> {
    pin()?;
    preflight()?;
    let (gs, hs, us) = (
        fill_generated_small as Work,
        fill_handwritten_small as Work,
        fill_unchecked_small as Work,
    );
    let (gl, hl, al, ul) = (
        fill_generated_large as Work,
        fill_handwritten_large as Work,
        fill_alike_large as Work,
        fill_unchecked_large as Work,
    );
    let all = [
        series("poly", poly_generated, poly_handwritten, POLY_CALLS, 1),
        series("count", count_generated, count_handwritten, COUNT_RUNS, COUNT_TO),
        // The call that carries the depth and stack contract, against a
        // handwritten one that carries it too, and against one that does not.
        series("calls", twice_generated, twice_with_contract, POLY_CALLS, 1),
        series("calls without the contract", twice_generated, twice_handwritten, POLY_CALLS, 1),
        // The same loop with the same checks, and without them.
        series("fill 1k", gs, hs, SMALL_RUNS, SMALL),
        series("fill 10k", gl, hl, LARGE_RUNS, LARGE),
        series("fill 10k same error type", gl, al, LARGE_RUNS, LARGE),
        series("fill 1k without the checks", gs, us, SMALL_RUNS, SMALL),
        series("fill 10k without the checks", gl, ul, LARGE_RUNS, LARGE),
    ];
    let only = std::env::args().nth(1);
    let mut ran = false;
    for held in &all {
        if only.as_deref().is_none_or(|name| name == held.name) {
            pair(held)?;
            ran = true;
        }
    }
    if ran { Ok(()) } else { Err("no series has that name") }
}
