//! What a Debug build records of the waits and of what each node costs. The
//! tables are one for the whole process: every test reads only its own sites.

use super::native::heap;
use super::support::{Outcome, Tie};
use super::trace::{self, PASSED, PROFILE, WAITED};
use super::waits::{End, WAITS, Waits, horizon};
use std::hint::black_box;
use std::sync::Mutex;
use std::sync::atomic::Ordering::{Relaxed, Release};
use std::time::Duration;

/// Held by the tests that read times: one of them says the game was held.
static CLOCK: Mutex<()> = Mutex::new(());

/// Kind, instance, token and cause of what was told of the wait at `site`.
fn told(site: u32) -> Vec<[u64; 4]> {
    let count = WAITED.count.load(Relaxed);
    let kept = WAITED.entries.len() as u64;
    let mut found = Vec::new();
    for number in count.saturating_sub(kept)..count {
        let at = usize::try_from(number % kept).ok();
        let Some(entry) = at.and_then(|at| WAITED.entries.get(at)) else {
            continue;
        };
        let word = |at: usize| entry.get(at).map_or(0, |held| held.load(Relaxed));
        if word(0) == number + 1 && word(1) & u64::from(u32::MAX) == u64::from(site) {
            found.push([word(1) >> 32, word(2), word(3), word(4)]);
        }
    }
    found
}

fn taken<T, P: Default>(held: &mut Waits<T, P>) -> Option<(T, End<P>)> {
    held.take(horizon())
}

#[test]
fn a_wait_says_when_it_was_armed_resumed_and_ended_and_who_armed_it() -> Outcome<()> {
    let mut held: Waits<char> = Waits::new();
    let handler = trace::enter(0, 60, 1, 7);
    held.arm(0.0, 'a', 1001)?;
    drop(handler);
    assert!(held.advance(0.1));
    assert!(taken(&mut held).is_some());
    // The continuation, which arms the next wait.
    let resumed = trace::enter(1, 60, 2, 7);
    held.arm(1.0, 'b', 1002)?;
    drop(resumed);
    trace::finished(false);
    held.cancel();

    let [first, then, end] = told(1001).try_into().map_err(|_| fault())?;
    let [armed, cancelled] = told(1002).try_into().map_err(|_| fault())?;
    let token = first[2];
    assert_eq!(first, [trace::ARMED, 7, token, 0]);
    assert_eq!(then, [trace::RESUMED, 7, token, 0]);
    assert_eq!(end, [trace::FINISHED, 7, token, 0]);
    // What the continuation armed names the wait it came from: no stack is
    // needed to tell that one led to the other.
    assert_eq!(armed, [trace::ARMED, 7, armed[2], token]);
    assert_eq!(cancelled, [trace::CANCELLED, 7, armed[2], token]);
    Ok(())
}

#[test]
fn how_a_wait_of_a_signal_ends_is_told_and_so_is_a_refusal() -> Outcome<()> {
    let mut held: Waits<char, i64> = Waits::new();
    held.arm_signal(Tie::new(), 1.0, 'a', 1003)?;
    held.advance(2.0);
    assert!(taken(&mut held).is_some());
    let lost = Tie::new();
    held.arm_signal(lost.clone(), 0.0, 'b', 1004)?;
    lost.lose();
    held.advance(0.1);
    assert!(taken(&mut held).is_some());
    trace::finished(true);
    for _ in 0..WAITS {
        held.arm(9.0, 'c', 1005)?;
    }
    assert!(held.arm(9.0, 'd', 1006).is_err());
    drop(held);

    let kinds = |site| -> Vec<u64> { told(site).iter().map(|held| held[0]).collect() };
    assert_eq!(kinds(1003), [trace::ARMED, trace::TIMED_OUT]);
    assert_eq!(kinds(1004), [trace::ARMED, trace::LOST, trace::FAILED]);
    assert_eq!(kinds(1006), [trace::REFUSED]);
    // Those still pending when their owner is gone.
    let released = kinds(1005)
        .into_iter()
        .filter(|kind| *kind == trace::RELEASED);
    assert_eq!(released.count(), WAITS);
    Ok(())
}

fn calls(cost: &trace::Cost) -> (u64, u64, u64) {
    let counted = cost.buckets.iter();
    let counted = counted.map(|held| u64::from(held.load(Relaxed))).sum();
    (cost.calls.load(Relaxed), cost.total.load(Relaxed), counted)
}

#[test]
fn each_node_and_function_is_counted_and_timed_without_loss() -> Result<(), &'static str> {
    let _alone = CLOCK.lock().map_err(|_| "a timed test failed")?;
    let before = PASSED.count.load(Relaxed);
    let activation = trace::enter(3, 30, 31, 9);
    for _ in 0..3 {
        trace::passed(31, 9);
        trace::passed(32, 9);
    }
    std::thread::sleep(Duration::from_millis(3));
    drop(activation);
    assert!(PASSED.count.load(Relaxed) >= before + 6);

    let node = |site: usize| PROFILE.nodes.get(site).map(calls);
    let (first, second) = (node(31), node(32));
    let (first, second) = first.zip(second).ok_or("the table is too small")?;
    assert_eq!((first.0, first.2), (3, 3));
    assert_eq!((second.0, second.2), (3, 3));
    // The last node lasts until the function ends.
    assert!(second.1 >= 3_000_000, "{second:?}");
    let function = PROFILE.functions.get(3);
    let key = function.map(|held| held.key.load(Relaxed));
    assert_eq!(key, Some((30 << 32) | 31));
    let whole = function.map(calls).map_or(0, |held| held.1);
    assert!(whole >= first.1 + second.1, "{whole}");
    let probe = PROFILE.probe.load(Relaxed);
    assert!(probe > 0 && probe < 100_000, "{probe}");
    Ok(())
}

#[test]
fn a_run_the_debugger_held_is_counted_and_its_time_is_not() -> Result<(), &'static str> {
    let _alone = CLOCK.lock().map_err(|_| "a timed test failed")?;
    let before = PROFILE.held.load(Relaxed);
    let activation = trace::enter(7, 53, 54, 9);
    trace::passed(54, 9);
    std::thread::sleep(Duration::from_millis(3));
    // What the debugger writes as it lets the game go on.
    PROFILE.stops.fetch_add(1, Release);
    trace::passed(55, 9);
    drop(activation);

    let node = |site: usize| PROFILE.nodes.get(site).map(calls);
    assert_eq!(node(54), Some((1, 0, 0)), "held, so only counted");
    let after = node(55).map(|held| (held.0, held.2));
    assert_eq!(after, Some((1, 1)), "not held, so timed too");
    assert_eq!(PROFILE.functions.get(7).map(calls), Some((1, 0, 0)));
    assert!(PROFILE.held.load(Relaxed) >= before + 2);
    // Where the debugger writes: the eighth word of the table.
    assert_eq!(std::mem::offset_of!(trace::Table, stops), 56);
    Ok(())
}

/// Allocations and bytes.
fn asked(cost: &trace::Cost) -> (u64, u64) {
    (cost.made.load(Relaxed), cost.bytes.load(Relaxed))
}

#[test]
fn each_node_and_function_is_told_what_rust_code_asked_of_the_heap() {
    let activation = trace::enter(5, 50, 51, 9);
    trace::passed(51, 9);
    let held = black_box(Vec::<u8>::with_capacity(4096));
    trace::passed(52, 9);
    // What the debugger does for itself is nobody's cost.
    let unseen = heap::unseen();
    let hidden = black_box(Vec::<u8>::with_capacity(1 << 20));
    drop(unseen);
    drop(activation);
    drop((held, hidden));

    let node = |site: usize| PROFILE.nodes.get(site).map(asked);
    assert_eq!(node(51), Some((1, 4096)));
    assert_eq!(node(52), Some((0, 0)));
    assert_eq!(PROFILE.functions.get(5).map(asked), Some((1, 4096)));
}

/// What a thread allocates as it goes away is counted by no one and breaks
/// nothing.
#[test]
fn a_thread_that_allocates_while_it_ends_is_counted_without_a_panic() {
    struct Late;
    impl Drop for Late {
        fn drop(&mut self) {
            drop(black_box(Vec::<u8>::with_capacity(64)));
        }
    }
    thread_local!(static LATE: Late = const { Late });
    let ended = std::thread::spawn(|| {
        LATE.with(|_| ());
        let before = heap::asked();
        drop(black_box(Vec::<u8>::with_capacity(64)));
        let after = heap::asked();
        (after.0 - before.0, after.1 - before.1)
    });
    assert!(matches!(ended.join(), Ok((1, 64))));
}

#[test]
fn activations_deeper_than_the_frames_kept_are_counted_as_lost() {
    let before = PROFILE.lost.load(Relaxed);
    let held: Vec<_> = (0..trace::DEEP + 2)
        .map(|_| trace::enter(4, 40, 41, 0))
        .collect();
    assert_eq!(PROFILE.lost.load(Relaxed) - before, 2);
    for activation in held.into_iter().rev() {
        drop(activation);
    }
    let function = PROFILE.functions.get(4).map(calls);
    assert_eq!(function.map(|held| held.0), Some(trace::DEEP as u64));
    // Only a place for the debugger to stop at.
    trace::closing();
}

fn fault() -> super::support::Fault {
    super::support::Fault {
        site: 0,
        kind: super::support::FaultKind::Capacity,
    }
}
