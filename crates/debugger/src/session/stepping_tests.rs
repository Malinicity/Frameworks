//! Steps through the lines of this test program, started again under the
//! debugger.

use super::{Module, Session};
use crate::sys::fixtures;
use crate::{Breakpoint, Error, Frame, Launch, Local, ReceiverRole, Stop};
use std::hint::black_box;
use std::io::Write;
use std::time::Instant;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// How the program is told what to run when it is the one debugged.
const CALLS: &str = "steps-through-calls";
const DESCENDS: &str = "steps-through-a-recursion";
const INLINES: &str = "steps-over-inlined-code";
const SIGNALLED: &str = "steps-while-signalled";
const CROWDED: &str = "steps-beside-idle-threads";
/// Before the number of idle threads the process is to have.
const IDLE: &str = "idle=";
const DEPTH: u64 = 6;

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

/// Each line but the last is, in part, code of the standard library that is
/// compiled into this function.
const INLINING: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn inlining(seed: u64) -> u64 {
    let boxed = Box::new(black_box(seed));
    let grown = black_box(*boxed).wrapping_add(1).wrapping_mul(3);
    let again = Box::new(black_box(grown));
    black_box(*again)
}

const LONG: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn long(seed: u64) {
    let held = black_box(seed);
    let one = held ^ (held >> 1) ^ (held >> 2) ^ (held >> 3) ^ (held >> 4) ^ (held >> 5) ^ (held >> 6) ^ (held >> 7);
    let two = one ^ (one >> 1) ^ (one >> 2) ^ (one >> 3) ^ (one >> 4) ^ (one >> 5) ^ (one >> 6) ^ (one >> 7);
    let three = two ^ (two >> 1) ^ (two >> 2) ^ (two >> 3) ^ (two >> 4) ^ (two >> 5) ^ (two >> 6) ^ (two >> 7);
    black_box(three);
}
/// The steps that stay inside `long`.
const LONG_STEPS: u32 = 4;
const ROUNDS: u64 = 10;

/// What the debugged process runs; in an ordinary run of the tests, nothing.
#[test]
fn debuggee() {
    let told = |role| std::env::args().any(|held| held == role);
    if told(CALLS) {
        black_box(calling(black_box(1)));
    }
    if told(DESCENDS) {
        black_box(down(black_box(DEPTH)));
    }
    if told(INLINES) {
        black_box(inlining(black_box(1)));
    }
    if told(SIGNALLED) {
        fixtures::count_signals();
        (0..ROUNDS).for_each(long);
    }
    if told(CROWDED) {
        let idle: Option<usize> =
            std::env::args().find_map(|held| held.strip_prefix(IDLE)?.parse().ok());
        beside_idle(idle.into_iter().sum::<usize>());
    }
}

/// Run `long` while `idle` threads wait.
fn beside_idle(idle: usize) {
    let gate = std::sync::Barrier::new(idle + 1);
    std::thread::scope(|scope| {
        for _ in 0..idle {
            scope.spawn(|| gate.wait());
        }
        (0..ROUNDS * ROUNDS).for_each(long);
        gate.wait();
    });
}

fn here(line: u32) -> Breakpoint {
    Breakpoint {
        file: String::from("session/stepping_tests.rs"),
        line,
        role: ReceiverRole::Unavailable,
        use_depth: None,
    }
}

/// A process of `role` stopped at the breakpoint on `line`, which the steps
/// that follow pass over.
fn stopped(role: &str, line: u32) -> Result<Session, Box<dyn std::error::Error>> {
    stopped_with(role, line, &[])
}

/// `stopped`, with more arguments for the process.
fn stopped_with(
    role: &str,
    line: u32,
    more: &[&str],
) -> Result<Session, Box<dyn std::error::Error>> {
    let program = std::env::current_exe()?;
    let arguments = [
        "session::stepping_tests::debuggee",
        "--exact",
        "--test-threads=1",
        "--skip",
        role,
    ];
    let mut launch: Launch = fixtures::debugged(role)?;
    launch.arguments = arguments.iter().chain(more).map(Into::into).collect();
    let mut session = Session::launch(&launch)?;
    let created = fixtures::next(&mut session.target)?;
    let base = fixtures::mapped_at(&session.target.id()?.to_string(), &program)?;
    session.target.load_symbols(base, &program)?;
    session.module = Some(Module {
        base,
        path: program,
        symbols: true,
    });
    session.handle(&created)?;
    let address = session.address_of(&here(line))?;
    let address = address.ok_or("the line holds no code")?;
    session.claim(address, 0, (ReceiverRole::Unavailable, None))?;
    session.judge_with(Box::new(|_, _, _| false));
    let stop = session.run(fixtures::PATIENCE)?;
    match stop {
        Stop::Breakpoint { index: 0, frame } if frame.line == Some(line) => Ok(session),
        other => Err(unexpected(&other)),
    }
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

/// The frame of a step, which ends on `line` of this file.
#[track_caller]
fn stepped(stop: Result<Stop, Error>, line: u32) -> Result<Frame, Box<dyn std::error::Error>> {
    let frame = match stop? {
        Stop::Stepped { frame } => frame,
        other => return Err(unexpected(&other)),
    };
    let file = frame.file.iter().cloned().collect::<String>();
    assert!(file.ends_with("session/stepping_tests.rs"), "{file}");
    assert_eq!(frame.line, Some(line));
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
    // A call into what is not in the scope, which the system's linkage makes,
    // is stepped over.
    stepped(session.step_into(&[]), CALLING + 7)?;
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
    assert_eq!(session.local("here"), Local::Known(DEPTH));
    // Into the recursion, three times over.
    let mut session = stopped(DESCENDS, DOWN + 4)?;
    for _ in 0..3 {
        stepped(session.step(&[]), DOWN + 5)?;
        stepped(session.step(&[]), DOWN + 6)?;
        stepped(session.step_into(&[]), DOWN + 4)?;
    }
    stepped(session.step(&[]), DOWN + 5)?;
    let frames = session.stack()?;
    let own = Some("debugger::session::stepping_tests::down");
    let calls = frames
        .iter()
        .take_while(|frame| frame.function.as_deref() == own);
    assert_eq!(calls.count(), 4);
    for depth in 0..4u64 {
        let at = usize::try_from(depth)?;
        let line = frames.get(at).and_then(|frame| frame.line);
        let expected = if depth == 0 { DOWN + 5 } else { DOWN + 6 };
        assert_eq!(line, Some(expected), "frame {depth}");
        let held = session.local_of(at, "here", 8);
        assert_eq!(held, Local::Known(DEPTH - 3 + depth), "frame {depth}");
    }
    stepped(session.step_out(&[]), DOWN + 6)?;
    assert_eq!(session.local("here"), Local::Known(DEPTH - 2));
    Ok(())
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

/// Run the activation stopped on `line` one instruction at a time until it is
/// on another, and tell the line each instruction the compiler gives none reads
/// as.
fn without_a_line(session: &mut Session, line: u32) -> Result<Vec<u32>, Error> {
    let deadline = Instant::now() + fixtures::PATIENCE;
    let top = session.registers()?.rsp;
    let mut met = Vec::new();
    for _ in 0..10_000 {
        session.go(true, deadline)?;
        let registers = session.registers()?;
        // What a call runs is not of this activation.
        if registers.rsp < top {
            continue;
        }
        let Some((_, read)) = session.target.line_at(registers.rip)? else {
            break;
        };
        if session.target.is_unnumbered(registers.rip)? {
            met.push(read);
        } else if read != line {
            break;
        }
    }
    Ok(met)
}

/// Code the compiler gives no line reads by its address as of the row before
/// it, which in `calling` is of a line above: a step over goes through it.
#[test]
fn a_step_goes_through_code_the_compiler_gives_no_line() -> Outcome {
    let mut session = stopped(CALLS, CALLING + 7)?;
    let met = without_a_line(&mut session, CALLING + 7)?;
    // Without such code on the way, the step below would prove nothing.
    assert!(met.iter().any(|read| *read != CALLING + 7), "{met:?}");
    let mut session = stopped(CALLS, CALLING + 7)?;
    stepped(session.step(&[]), CALLING + 8)?;
    Ok(())
}

fn signal(session: &Session) -> Outcome {
    let thread = session.focus()?;
    Ok(fixtures::signal_thread(session.target.id()?, thread)?)
}

fn arrived(session: &Session) -> Result<u64, Box<dyn std::error::Error>> {
    let counter = "debugger::sys::fixtures::ARRIVED";
    let address = session.target.symbol_address(counter)?;
    let mut word = [0u8; 8];
    session
        .target
        .read(address.ok_or("no counter")?, &mut word)?;
    Ok(u64::from_le_bytes(word))
}

/// A signal takes a step into its handler, which is not where the step goes.
#[test]
fn a_step_is_not_lost_to_the_handler_of_a_signal() -> Outcome {
    let mut session = stopped(SIGNALLED, LONG + 4)?;
    for line in 1..=LONG_STEPS {
        signal(&session)?;
        stepped(session.step(&[]), LONG + 4 + line)?;
        assert_eq!(arrived(&session)?, u64::from(line));
    }
    Ok(())
}

/// The handler returns to the trap that was being got off: no new arrival.
#[test]
fn a_signal_does_not_make_a_breakpoint_hit_twice() -> Outcome {
    let mut session = stopped(SIGNALLED, LONG + 4)?;
    for _ in 1..ROUNDS {
        signal(&session)?;
        let stop = session.run(fixtures::PATIENCE)?;
        let Stop::Breakpoint { index: 0, .. } = stop else {
            return Err(unexpected(&stop));
        };
    }
    assert_eq!(arrived(&session)?, ROUNDS - 1);
    signal(&session)?;
    assert_eq!(session.run(fixtures::PATIENCE)?, Stop::Exited(0));
    Ok(())
}

/// Whoever ends a game that is held leaves only its exit to tell.
#[test]
fn a_held_process_killed_from_outside_exits() -> Outcome {
    for step in [false, true] {
        let mut session = stopped(CALLS, CALLING + 4)?;
        fixtures::end(session.target.id()?)?;
        let stop = if step {
            session.step(&[])?
        } else {
            session.run(fixtures::PATIENCE)?
        };
        assert_eq!(stop, Stop::Exited(128 + 9), "step: {step}");
    }
    Ok(())
}

/// What one instruction of a step costs by the threads the process has, each
/// of them stopped and let go around it. A measurement, written to the error
/// output: `cargo test -p debugger stepping_cost -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn stepping_cost() -> Outcome {
    const STEPS: u32 = 1000;
    for idle in [0, 8, 32, 64, 128] {
        let held = [IDLE, &idle.to_string()].concat();
        let mut session = stopped_with(CROWDED, LONG + 4, &["--skip", &held])?;
        let deadline = Instant::now() + fixtures::PATIENCE;
        let start = Instant::now();
        for _ in 0..STEPS {
            session.go(true, deadline)?;
        }
        let each = start.elapsed() / STEPS;
        let told = [
            "idle threads ",
            &idle.to_string(),
            ": ",
            &each.as_micros().to_string(),
            " us for one instruction\n",
        ];
        std::io::stderr().write_all(told.concat().as_bytes())?;
    }
    Ok(())
}
