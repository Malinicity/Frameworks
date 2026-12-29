//! Steps through the lines of this test program, started again under the
//! debugger.

use super::tests::{LIMIT, ask, entry, held, with_lines};
use super::{Ev, Session};
use crate::sys::{self, fixtures};
use crate::{Breakpoint, Error, Frame, ReceiverRole, Stop};
use std::hint::black_box;
use std::sync::atomic::Ordering;
use std::time::Instant;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// How the program is told what to run when it is the one debugged.
const CALLS: &str = "steps-through-calls";
const DESCENDS: &str = "steps-through-a-recursion";
const INLINES: &str = "steps-over-inlined-code";
const RAISES: &str = "steps-while-an-exception-is-handled";
pub(super) const PEEKS: &str = "faults-where-a-breakpoint-stands";
const PASSES_BY: &str = "goes-past-a-fault-where-a-breakpoint-stands";
const UNWINDS: &str = "leaves-a-fault-where-a-breakpoint-stands";
const RETURNS_BESIDE: &str = "returns-to-a-fault-beside-a-step";
const DEPTH: u64 = 6;
const ROUNDS: u64 = 10;

/// The lines of each function are counted from the constant before it: the
/// first of its body is the fourth below.
const CALLING: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn calling(seed: u64) -> u64 {
    let first = black_box(seed) + 1;
    let second = called(first);
    let outside = black_box(std::process::id());
    black_box(second + u64::from(outside))
}

const CALLED: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn called(p0: u64) -> u64 {
    let held = black_box(p0);
    black_box(held) + 1
}

const DOWN: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn down(depth: u64) -> u64 {
    let here = black_box(depth);
    if here == 0 { return 0; }
    let below = down(here - 1);
    black_box(below + here)
}

/// Each line but the last is, in part, code of the standard library.
const INLINING: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn inlining(seed: u64) -> u64 {
    let boxed = Box::new(black_box(seed));
    let grown = black_box(*boxed).wrapping_add(1).wrapping_mul(3);
    let again = Box::new(black_box(grown));
    black_box(*again)
}

/// What the debugged process runs for these tests.
pub(super) fn debuggee(told: impl Fn(&str) -> bool) {
    if told(CALLS) {
        black_box(calling(black_box(1)));
    }
    if told(DESCENDS) {
        black_box(down(black_box(DEPTH)));
    }
    if told(INLINES) {
        black_box(inlining(black_box(1)));
    }
    if told(RAISES) {
        guarded(fixtures::reading);
    }
    if told(PEEKS) || told(PASSES_BY) || told(UNWINDS) {
        let past = told(PASSES_BY) || told(UNWINDS);
        fixtures::PASSES_BY.store(past, Ordering::Relaxed);
        fixtures::UNFLAGGED.store(told(UNWINDS), Ordering::Relaxed);
        guarded(peeking);
    }
    if told(RETURNS_BESIDE) {
        fixtures::KEEPING.store(true, Ordering::Release);
        let other = std::thread::spawn(|| guarded(peeking));
        while fixtures::ARRIVED.load(Ordering::Relaxed) == 0 {
            std::thread::yield_now();
        }
        black_box(met as fn())();
        assert!(other.join().is_ok());
    }
}

fn peeking(page: usize) {
    let peek = fixtures::peek as extern "C" fn(usize) -> u32;
    black_box(black_box(peek)(page));
}

/// Where one thread waits while the handler has the other.
#[inline(never)]
fn met() {
    black_box(7u64);
}

/// Have `read` read a guarded page, over and over, with the exception answered.
fn guarded(read: fn(usize)) {
    assert!(fixtures::handle_exceptions().is_ok());
    let page = fixtures::page();
    assert!(page.is_ok(), "{page:?}");
    if let Ok(page) = page {
        for _ in 0..ROUNDS {
            assert!(fixtures::guard(page).is_ok());
            read(page);
        }
    }
}

fn here(file: &str, line: u32) -> Breakpoint {
    Breakpoint {
        file: String::from(file),
        line,
        role: ReceiverRole::Unavailable,
        use_depth: None,
    }
}

/// A process of `role` stopped at the breakpoint on `line` of `file`, which the
/// steps that follow pass over.
fn stopped_in(role: &str, file: &str, line: u32) -> Result<Session, Box<dyn std::error::Error>> {
    let (mut session, created) = held(role)?;
    with_lines(&mut session, &created)?;
    let address = session.address_of(&here(file, line));
    ask(&mut session, address.ok_or("the line holds no code")?, 0)?;
    session.judge_with(Box::new(|_, _, _| false));
    session.handle(&created)?;
    match session.run(LIMIT)? {
        Stop::Breakpoint { index: 0, frame } if frame.line == Some(line) => Ok(session),
        other => Err(unexpected(&other)),
    }
}

fn stopped(role: &str, line: u32) -> Result<Session, Box<dyn std::error::Error>> {
    stopped_in(role, "stepping_tests.rs", line)
}

fn unexpected(stop: &Stop) -> Box<dyn std::error::Error> {
    let told = match stop {
        Stop::Exited(_) => String::from("the process ran to its end"),
        Stop::Breakpoint { frame, .. } | Stop::Stepped { frame } | Stop::Paused { frame } => {
            let line = frame.line.map_or_else(String::new, |line| line.to_string());
            let file = frame.file.iter().cloned().collect::<String>();
            [file, line].join(":")
        }
    };
    ["a stop other than the one awaited: ", &told]
        .concat()
        .into()
}

/// The frame of a step, which ends on `line`.
#[track_caller]
fn stepped(stop: Result<Stop, Error>, line: u32) -> Result<Frame, Box<dyn std::error::Error>> {
    let frame = match stop? {
        Stop::Stepped { frame } => frame,
        other => return Err(unexpected(&other)),
    };
    assert_eq!(frame.line, Some(line), "{:?}", frame.file);
    Ok(frame)
}

#[test]
fn a_step_goes_into_a_call_out_of_it_and_over_one() -> Outcome {
    let mut session = stopped(CALLS, CALLING + 4)?;
    stepped(session.step(&[]), CALLING + 5)?;
    let frame = stepped(session.step_into(&[]), CALLED + 4)?;
    let name = frame.function.as_deref();
    assert_eq!(name, Some("debugger::session::stepping_tests::called"));
    stepped(session.step_into(&[]), CALLED + 5)?;
    // Back in the middle of the line that called.
    stepped(session.step_out(&[]), CALLING + 5)?;
    stepped(session.step(&[]), CALLING + 6)?;
    // A call into what is not in the scope is stepped over.
    stepped(session.step_into(&[]), CALLING + 7)?;
    // Code the compiler adds to the line, such as its overflow check, is gone
    // through.
    stepped(session.step(&[]), CALLING + 8)?;
    let mut session = stopped(CALLS, CALLING + 5)?;
    stepped(session.step(&[]), CALLING + 6)?;
    Ok(())
}

#[test]
fn a_recursion_is_stepped_and_each_of_its_frames_told() -> Outcome {
    // Three calls down, with the breakpoint passed over afterwards.
    let mut session = stopped(DESCENDS, DOWN + 4)?;
    for line in [DOWN + 5, DOWN + 6] {
        stepped(session.step(&[]), line)?;
    }
    // Over the call that recurses, back in the same activation.
    stepped(session.step(&[]), DOWN + 7)?;
    assert_eq!(calls_of_down(&session.stack()?), 1);
    // Into the recursion, three times over.
    let mut session = stopped(DESCENDS, DOWN + 4)?;
    for _ in 0..3 {
        stepped(session.step(&[]), DOWN + 5)?;
        stepped(session.step(&[]), DOWN + 6)?;
        stepped(session.step_into(&[]), DOWN + 4)?;
    }
    stepped(session.step(&[]), DOWN + 5)?;
    let frames = session.stack()?;
    assert_eq!(calls_of_down(&frames), 4);
    for depth in 0..4 {
        let line = frames.get(depth).and_then(|frame| frame.line);
        let expected = if depth == 0 { DOWN + 5 } else { DOWN + 6 };
        assert_eq!(line, Some(expected), "frame {depth}");
    }
    // It goes on to where the thread started.
    let start = "session::tests::debuggee";
    assert!(frames.iter().any(|frame| {
        let name = frame.function.as_deref();
        name.is_some_and(|name| name.ends_with(start))
    }));
    stepped(session.step_out(&[]), DOWN + 6)?;
    assert_eq!(calls_of_down(&session.stack()?), 3);
    Ok(())
}

/// The innermost frames that are of `down`.
fn calls_of_down(frames: &[Frame]) -> usize {
    let own = Some("debugger::session::stepping_tests::down");
    let calls = frames
        .iter()
        .take_while(|frame| frame.function.as_deref() == own);
    calls.count()
}

#[test]
fn a_step_goes_on_through_code_compiled_in_from_elsewhere() -> Outcome {
    let mut session = stopped(INLINES, INLINING + 4)?;
    for line in [INLINING + 5, INLINING + 6, INLINING + 7] {
        stepped(session.step(&[]), line)?;
    }
    let mut session = stopped(INLINES, INLINING + 4)?;
    for line in [INLINING + 5, INLINING + 6, INLINING + 7] {
        stepped(session.step_into(&[]), line)?;
    }
    Ok(())
}

fn arrived(session: &Session) -> Result<u64, Box<dyn std::error::Error>> {
    // The same in both processes, as the address of a function is.
    let address = &raw const fixtures::ARRIVED as u64;
    let mut word = [0u8; 8];
    sys::read(session.process, address, &mut word)?;
    Ok(u64::from_le_bytes(word))
}

/// The line that is stepped over raises; the handler of the process runs and
/// the thread comes back to it.
#[test]
fn a_step_is_not_lost_to_an_exception_the_process_handles() -> Outcome {
    let first = fixtures::READING + 4;
    let mut session = stopped_in(RAISES, "fixtures.rs", first)?;
    // A comment stands between the first line and the one that reads.
    for line in [first + 2, first + 3] {
        stepped(session.step(&[]), line)?;
    }
    assert_eq!(arrived(&session)?, 1);
    Ok(())
}

/// Where the read of `peek` is, the same in both processes.
fn peeked() -> u64 {
    fixtures::peek as extern "C" fn(usize) -> u32 as usize as u64
}

/// A process of `role` with a breakpoint on the read that raises.
fn breaking_on_peek(role: &str) -> Result<Session, Box<dyn std::error::Error>> {
    let (mut session, created) = held(role)?;
    with_lines(&mut session, &created)?;
    ask(&mut session, peeked(), 0)?;
    session.handle(&created)?;
    Ok(session)
}

/// The stops at that breakpoint from here to the end of the process.
fn hits_of_peek(session: &mut Session) -> Result<u64, Box<dyn std::error::Error>> {
    let mut hits = 0;
    loop {
        match session.run(LIMIT)? {
            Stop::Breakpoint { index: 0, .. } => hits += 1,
            Stop::Exited(0) => return Ok(hits),
            other => return Err(unexpected(&other)),
        }
        // At the last one the handler has answered all those before.
        if hits == ROUNDS {
            assert_eq!(arrived(session)?, ROUNDS - 1);
        }
    }
}

/// The instruction under the trap raises: coming back from the handler to run
/// it is no new arrival.
#[test]
fn a_handled_exception_does_not_make_a_breakpoint_hit_twice() -> Outcome {
    let mut session = breaking_on_peek(PEEKS)?;
    assert_eq!(hits_of_peek(&mut session)?, ROUNDS);
    Ok(())
}

/// The handler goes on elsewhere than the instruction that raised: the next
/// call from the same place is a new arrival.
#[test]
fn a_call_after_a_handler_that_went_elsewhere_is_reported() -> Outcome {
    for role in [PASSES_BY, UNWINDS] {
        let mut session = breaking_on_peek(role)?;
        assert_eq!(hits_of_peek(&mut session)?, ROUNDS, "{role}");
    }
    Ok(())
}

/// A thread comes back from a handler to the trap it was getting off while
/// another is stepped: what that step reports meanwhile is still awaited. Lost,
/// the other would be stepped again and run two instructions for one.
#[test]
fn a_step_is_awaited_while_another_thread_returns_to_its_trap() -> Outcome {
    let (mut session, created) = held(RETURNS_BESIDE)?;
    ask(&mut session, peeked(), 0)?;
    ask(&mut session, entry(met), 1)?;
    session.handle(&created)?;
    // One thread is in the handler when the other arrives.
    for awaited in [0, 1] {
        match session.run(LIMIT)? {
            Stop::Breakpoint { index, .. } if index == awaited => {}
            other => return Err(unexpected(&other)),
        }
    }
    let own = session.held.ok_or("nothing is held")?.focus;
    let deadline = Instant::now() + LIMIT;
    // Off the trap, so the next step has none to lift and suspends nobody.
    assert!(matches!(session.go(true, deadline)?, Ev::Step));
    let keeping = &raw const fixtures::KEEPING as u64;
    sys::write(session.process, keeping, &[0])?;
    // Suspended, it cannot end its step before the other is back at the trap.
    assert!(sys::suspend(own)?);
    let event = session.go(true, deadline);
    sys::unsuspend(own)?;
    assert!(matches!(event?, Ev::Step));
    let focus = session.held.map(|held| held.focus);
    assert_ne!(focus, Some(own), "the other thread did not return");
    let waiting = session.aside.map(|(thread, _)| thread);
    assert_eq!(waiting, Some(own), "the step is not awaited");
    session.aside = None;
    assert_eq!(hits_of_peek(&mut session)?, ROUNDS - 1);
    Ok(())
}

/// What raised on the way off a trap cannot be noted: the trap goes back and
/// the threads go on all the same.
#[test]
fn a_trap_goes_back_when_what_raised_over_it_cannot_be_noted() -> Outcome {
    // No thread has this id: its registers cannot be read.
    const NOBODY: u32 = 0x7fff_fff0;
    let mut session = breaking_on_peek(PEEKS)?;
    let Stop::Breakpoint { index: 0, .. } = session.run(LIMIT)? else {
        return Err("the breakpoint was not reached".into());
    };
    session.pass(NOBODY, peeked())?;
    let mut words = [0; 20];
    // An access violation at the trap, of the thread that is passing it.
    let [code, _, at, ..] = &mut words;
    (*code, *at) = (0xc000_0005, peeked());
    let raised = sys::Event {
        code: 1,
        process: session.pid,
        thread: NOBODY,
        words,
    };
    assert!(session.handle(&raised).is_err());
    assert!(session.passing.is_none(), "threads are still held");
    assert!(session.armed(peeked()), "the trap was not put back");
    assert_eq!(hits_of_peek(&mut session)?, ROUNDS - 1);
    Ok(())
}
