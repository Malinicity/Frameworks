//! Paired timing of generated and handwritten functions, with allocation
//! counts. Every result is checked before and while it is timed: a function
//! that fails is never counted as a fast one.
//!
//! One line per series and round on standard output, tab separated:
//! name, round, calls, units, generated ns, handwritten ns, generated
//! allocations, handwritten allocations, generated result, handwritten result.

use frameworks_game::{COUNT_NAME, FILL_NAME, Fault, FaultKind, POLY_NAME, TWICE_NAME};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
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

const DEPTH: u32 = 1024;
/// What the callee's frame may need of the stack.
const NEED: usize = 16 * 1024;

fn refuse(depth: u32, floor: usize, here: usize, need: usize) -> Result<(), u32> {
    if depth >= DEPTH {
        return Err(4);
    }
    if here < floor || here - floor < need {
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
        refuse(depth, floor, here, 0)?;
        cell.set((depth + 1, floor));
        Ok(Nested { depth, floor })
    })
}

/// Whether the callee may be entered: the same two questions, and the stack
/// its frame needs, that the generated caller asks.
fn look(nested: &Nested) -> Result<(), u32> {
    let marker = 0_u8;
    let here = std::ptr::addr_of!(marker) as usize;
    refuse(nested.depth + 1, nested.floor, here, NEED)
}

fn leaf_hand(x: i64) -> Result<i64, u32> {
    x.checked_add(x).ok_or(1_u32)
}

/// A function of another crate is always a call that hands back a `Result`;
/// the handwritten side is made one too, so that both pay it.
#[inline(never)]
fn twice_inner(x: i64) -> Result<i64, u32> {
    let nested = nest()?;
    look(&nested)?;
    leaf_hand(x)
}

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

/// The loop of the graph: the remaining count is worked out by a checked
/// subtraction, compared with zero, and the counter advances by a checked addition.
#[inline(never)]
fn fill_hand(n: i64) -> Result<i64, u32> {
    let mut items: Vec<i64> = Vec::new();
    let mut counter = 0_i64;
    loop {
        if n.checked_sub(counter).ok_or(1_u32)? == 0 {
            return i64::try_from(items.len()).map_err(|_| 3_u32);
        }
        items.push(counter);
        counter = counter.checked_add(1).ok_or(2_u32)?;
    }
}

fn plus(l: i64, r: i64, site: u32) -> Result<i64, Fault> {
    let overflow = Fault {
        site,
        kind: FaultKind::Overflow,
    };
    l.checked_add(r).ok_or(overflow)
}

fn minus(l: i64, r: i64, site: u32) -> Result<i64, Fault> {
    let overflow = Fault {
        site,
        kind: FaultKind::Overflow,
    };
    l.checked_sub(r).ok_or(overflow)
}

/// The same loop with the same error type as the generated code, to attribute
/// a gap. Its sites are its own.
#[inline(never)]
fn fill_alike(n: i64) -> Result<i64, Fault> {
    let mut items: Vec<i64> = Vec::new();
    let mut counter = 0_i64;
    loop {
        if minus(n, counter, 1)? == 0 {
            let length = Fault {
                site: 3,
                kind: FaultKind::Overflow,
            };
            return i64::try_from(items.len()).map_err(|_| length);
        }
        items.push(counter);
        counter = plus(counter, 1, 2)?;
    }
}

/// The same loop without those checks: a control that shows what they cost.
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
const POLY_CALLS: i64 = 4_000_000;
const COUNT_RUNS: i64 = 16;
const COUNT_TO: i64 = 1_000_000;
const SAMPLES: usize = 31;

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
        // Alternate which side runs first so neither one owns the warm cache.
        let (g, h) = if round % 2 == 0 {
            (once(generated)?, once(hand)?)
        } else {
            let h = once(hand)?;
            (once(generated)?, h)
        };
        if g.result != h.result {
            return Err("round mismatch");
        }
        rows.push((round, g, h));
    }
    let mut out = std::io::stdout().lock();
    for (round, g, h) in rows {
        writeln!(
            out,
            "{}\t{round}\t{calls}\t{units}\t{}\t{}\t{}\t{}\t{}\t{}",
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
