//! Traps in a real process: this test program started again under the debugger,
//! with the code of two of its functions written over.

use super::{Held, Module, Session};
use crate::sys::{Event, EventKind};
use crate::{Breakpoint, Error, Launch, ReceiverRole, Stop};
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// `push rax`, `pop rax`, `ret`: two adjacent instructions, and a thread that
/// goes on past the first byte without having run it takes the process down.
const CODE: [u8; 3] = [0x50, 0x58, 0xc3];
pub(super) const LIMIT: Duration = Duration::from_secs(60);
/// How the program is told what to run when it is the one debugged.
const ONE_THREAD: &str = "one-thread";
const TWO_THREADS: &str = "two-threads";
const STEPPED: &str = "stepped-beside-another";
const CALLS: &str = "calls-in-turn";
const ALONE: usize = 3;
const EACH: usize = 200;
/// The steps of one thread, and the hits of the other while they are made.
const STEPS: usize = 20;
const HAMMERS: usize = 6000;
static HAMMERING: AtomicBool = AtomicBool::new(false);

#[inline(never)]
fn first() {
    black_box(1u64);
}

#[inline(never)]
fn second() {
    black_box(2u64);
}

#[inline(never)]
fn hammer() {
    black_box(3u64);
}

/// The lines of `walked` are counted from here: the fifth below is one line of
/// many instructions and no call, and the sixth follows it.
const WALKED: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn walked(seed: u64) {
    let held = black_box(seed);
    let mixed = held ^ (held >> 1) ^ (held >> 2) ^ (held >> 3) ^ (held >> 4) ^ (held >> 5) ^ (held >> 6) ^ (held >> 7) ^ (held >> 8) ^ (held >> 9) ^ (held >> 10) ^ (held >> 11);
    black_box(mixed);
}

/// Two calls that take and give nothing: the second line begins where the
/// call of the first returns to.
const IN_TURN: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn in_turn() {
    hammer();
    hammer();
}

/// Where the debugged process has this program, and how far that is from where
/// this process has it.
#[derive(Clone, Copy)]
pub(super) struct Image {
    base: u64,
    bias: u64,
}

impl Image {
    /// Where the debuggee has `function` of this process.
    fn entry(self, function: fn()) -> u64 {
        (function as usize as u64).wrapping_add(self.bias)
    }
}

/// The lowest address `program` is mapped at in the process `id`.
fn base_of(id: &str, program: &Path) -> Result<u64, Box<dyn std::error::Error>> {
    let maps = std::fs::read_to_string(["/proc/", id, "/maps"].concat())?;
    let program = program.to_str().ok_or("a path that is no text")?;
    let line = maps.lines().find(|line| line.ends_with(program));
    let start = line.and_then(|line| line.split_once('-'));
    let (start, _) = start.ok_or("the program is not mapped")?;
    Ok(u64::from_str_radix(start, 16)?)
}

fn call(function: fn(), times: usize) {
    for _ in 0..times {
        black_box(function)();
    }
}

/// What the debugged process runs; in an ordinary run of the tests, nothing.
#[test]
fn debuggee() {
    let told = |role: &str| std::env::args().any(|held| held == role);
    super::stack_tests::debuggee(told);
    if told(ONE_THREAD) {
        call(first, ALONE);
    }
    if told(CALLS) {
        call(in_turn, ALONE);
    }
    if told(TWO_THREADS) {
        let other = std::thread::spawn(|| call(second, EACH));
        call(first, EACH);
        assert!(other.join().is_ok());
    }
    if told(STEPPED) {
        let other = std::thread::spawn(|| {
            for _ in 0..HAMMERS {
                black_box(hammer as fn())();
                HAMMERING.store(true, Ordering::Release);
            }
        });
        while !HAMMERING.load(Ordering::Acquire) {
            std::hint::spin_loop();
        }
        for seed in 0..STEPS {
            black_box(walked as fn(u64))(seed as u64);
        }
        assert!(other.join().is_ok());
    }
}

pub(super) fn next(session: &mut Session) -> Result<Event, Error> {
    let until = Instant::now() + LIMIT;
    while Instant::now() < until {
        if let Some(event) = session.target.wait(Duration::from_millis(100))? {
            return Ok(event);
        }
    }
    Err(Error::Timeout(LIMIT))
}

/// A process held before it has run anything, with the code in place.
pub(super) fn held(role: &str) -> Result<(Session, Event, Image), Box<dyn std::error::Error>> {
    let arguments = [
        "session::tests::debuggee",
        "--exact",
        "--test-threads=1",
        "--skip",
        role,
    ];
    let program = std::env::current_exe()?;
    let mut session = Session::launch(&Launch {
        program: program.clone(),
        arguments: arguments.iter().map(Into::into).collect(),
        log: PathBuf::from("/dev/null"),
        library: None,
        pause: Arc::new(AtomicBool::new(false)),
    })?;
    let created = next(&mut session)?;
    let base = base_of(&session.target.id()?.to_string(), &program)?;
    let bias = base.wrapping_sub(base_of("self", &program)?);
    let image = Image { base, bias };
    for function in [first, second] {
        session.target.write(image.entry(function), &CODE)?;
    }
    Ok((session, created, image))
}

/// Run to the end, noting which breakpoint each stop is at.
fn hits(session: &mut Session) -> Result<Vec<usize>, Error> {
    let mut found = Vec::new();
    loop {
        match session.run(LIMIT)? {
            Stop::Breakpoint { index, .. } => found.push(index),
            Stop::Exited(0) => return Ok(found),
            _ => return Err(Error::Ended),
        }
    }
}

pub(super) fn ask(session: &mut Session, address: u64, index: usize) -> Result<(), Error> {
    session.claim(address, index, (ReceiverRole::Unavailable, None))?;
    Ok(())
}

#[test]
fn a_breakpoint_on_the_next_instruction_is_hit() -> Result<(), Box<dyn std::error::Error>> {
    let (mut session, created, image) = held(ONE_THREAD)?;
    ask(&mut session, image.entry(first), 0)?;
    ask(&mut session, image.entry(first) + 1, 1)?;
    session.handle(&created)?;
    assert_eq!(hits(&mut session)?, [0, 1].repeat(ALONE));
    Ok(())
}

#[test]
fn no_hit_is_lost_while_two_threads_stand_on_breakpoints() -> Result<(), Box<dyn std::error::Error>>
{
    let (mut session, created, image) = held(TWO_THREADS)?;
    ask(&mut session, image.entry(first), 0)?;
    ask(&mut session, image.entry(second), 1)?;
    session.handle(&created)?;
    let found = hits(&mut session)?;
    let count = |wanted| found.iter().filter(|index| **index == wanted).count();
    assert_eq!((count(0), count(1)), (EACH, EACH));
    Ok(())
}

const UNEXPECTED: &str = "a stop other than the one awaited";

/// The program's own lines, loaded before any of it runs.
pub(super) fn with_lines(
    session: &mut Session,
    image: Image,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::current_exe()?;
    session.target.load_symbols(image.base, &path)?;
    session.module = Some(Module {
        base: image.base,
        path,
        symbols: true,
    });
    Ok(())
}

fn here(line: u32) -> Breakpoint {
    Breakpoint {
        file: String::from("session/tests.rs"),
        line,
        role: ReceiverRole::Unavailable,
        use_depth: None,
    }
}

/// A step over a call arrives, when it returns, at a breakpoint that is passed
/// over: it is asked about once.
#[test]
fn a_breakpoint_where_a_stepped_call_returns_is_asked_about_once()
-> Result<(), Box<dyn std::error::Error>> {
    let (mut session, created, image) = held(CALLS)?;
    with_lines(&mut session, image)?;
    let from = session.address_of(&here(IN_TURN + 4))?;
    let to = session.address_of(&here(IN_TURN + 5))?;
    let (Some(from), Some(to)) = (from, to) else {
        return Err("the lines hold no code".into());
    };
    // A near call is five bytes, the first of them `E8`.
    let mut call = [0u8];
    session.target.read(to - 5, &mut call)?;
    assert_eq!(call, [0xe8], "no call returns to the second line");
    ask(&mut session, from, 0)?;
    ask(&mut session, to, 1)?;
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asked);
    session.judge_with(Box::new(move |frame, _, _| {
        if frame.address != to {
            return true;
        }
        counted.fetch_add(1, Ordering::Relaxed);
        false
    }));
    session.handle(&created)?;
    let every = AtomicU64::new(0);
    let mut arrivals = 0;
    loop {
        let stop = session.run(LIMIT)?;
        match session.only_instance(stop, LIMIT, &every, &mut Vec::new())? {
            Stop::Breakpoint { index: 0, .. } => {}
            Stop::Exited(0) => break,
            _ => return Err(UNEXPECTED.into()),
        }
        match session.step(&[])? {
            Stop::Stepped { frame } => assert_eq!(frame.line, Some(IN_TURN + 5)),
            _ => return Err(UNEXPECTED.into()),
        }
        arrivals += 1;
        assert_eq!(asked.load(Ordering::Relaxed), arrivals);
    }
    assert_eq!(arrivals, ALONE);
    Ok(())
}

/// One thread is stepped over a line while another reaches, again and again, a
/// breakpoint that is passed over; at the last step it is held there instead.
#[test]
fn a_step_stays_on_its_thread_while_another_is_passed_over()
-> Result<(), Box<dyn std::error::Error>> {
    let (mut session, created, image) = held(STEPPED)?;
    with_lines(&mut session, image)?;
    let from = session.address_of(&here(WALKED + 5))?;
    let to = session.address_of(&here(WALKED + 6))?;
    let (Some(from), Some(to)) = (from, to) else {
        return Err("the lines hold no code".into());
    };
    let other = image.entry(hammer);
    ask(&mut session, from, 0)?;
    ask(&mut session, other, 1)?;
    ask(&mut session, to, 2)?;
    let asked = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
    let holding = Arc::new(AtomicBool::new(false));
    let (counted, held_there) = (Arc::clone(&asked), Arc::clone(&holding));
    session.judge_with(Box::new(move |frame, _, _| {
        let [hammered, after] = &*counted;
        if frame.address == other {
            hammered.fetch_add(1, Ordering::Relaxed);
            return held_there.load(Ordering::Relaxed);
        }
        if frame.address == to {
            after.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        true
    }));
    session.handle(&created)?;
    let [hammered, after] = &*asked;
    let (every, mut steps, mut beside) = (AtomicU64::new(0), 0, 0);
    loop {
        let stop = session.run(LIMIT)?;
        let frame = match session.only_instance(stop, LIMIT, &every, &mut Vec::new())? {
            Stop::Breakpoint { index: 0, frame } => frame,
            Stop::Exited(0) => break,
            _ => return Err(UNEXPECTED.into()),
        };
        steps += 1;
        let last = steps == STEPS;
        holding.store(last, Ordering::Relaxed);
        let before = hammered.load(Ordering::Relaxed);
        let stop = session.step(&[])?;
        holding.store(false, Ordering::Relaxed);
        beside += hammered.load(Ordering::Relaxed) - before;
        match stop {
            Stop::Stepped { frame: end } if !last => {
                assert_eq!((end.thread, end.line), (frame.thread, Some(WALKED + 6)));
            }
            Stop::Breakpoint {
                index: 1,
                frame: end,
            } if last => {
                assert_ne!(end.thread, frame.thread);
            }
            _ => return Err(UNEXPECTED.into()),
        }
    }
    assert_eq!(steps, STEPS);
    assert!(beside > 1, "the other thread never came between");
    // Every arrival is asked about once.
    let counts = [hammered, after].map(|count| count.load(Ordering::Relaxed));
    assert_eq!(counts, [HAMMERS, STEPS]);
    Ok(())
}

/// Getting off a trap fails part way: the trap goes back and the threads go on,
/// so the run can be asked for again.
#[test]
fn a_step_off_a_trap_that_fails_leaves_no_thread_held() -> Result<(), Box<dyn std::error::Error>> {
    // No thread has this id.
    const NOBODY: u32 = 0x7fff_fff0;
    // What fails is suspending another thread, or letting the event go.
    for refuses_the_event in [false, true] {
        let (mut session, created, image) = held(ONE_THREAD)?;
        let address = image.entry(first);
        ask(&mut session, address, 0)?;
        session.handle(&created)?;
        let Stop::Breakpoint { index: 0, .. } = session.run(LIMIT)? else {
            return Err(UNEXPECTED.into());
        };
        let own = session.held.clone().ok_or(Error::NotStopped)?;
        if refuses_the_event {
            let mut event = own.event.clone();
            event.thread = NOBODY;
            session.held = Some(Held {
                event,
                ..own.clone()
            });
        } else {
            session.threads.insert(NOBODY);
        }
        assert!(session.run(LIMIT).is_err());
        assert!(session.passing.is_none(), "threads are still held");
        assert!(session.armed(address), "the trap was not put back");
        session.threads.remove(&NOBODY);
        session.held = Some(own);
        assert_eq!(hits(&mut session)?, [0].repeat(ALONE - 1));
    }
    Ok(())
}

/// A type whose name, repeated, is far longer than most names.
struct LongEnoughToFillTheBufferOfASymbolNameOnceItIsRepeatedFourTimesInATuple;
type Long = LongEnoughToFillTheBufferOfASymbolNameOnceItIsRepeatedFourTimesInATuple;

#[inline(never)]
fn named<T>() {
    black_box(std::mem::size_of::<T>());
}

#[test]
fn a_long_name_is_read_whole() -> Result<(), Box<dyn std::error::Error>> {
    let (mut session, created, image) = held(ONE_THREAD)?;
    with_lines(&mut session, image)?;
    let long = image.entry(named::<(Long, Long, Long, Long)>);
    let name = session.target.function_at(long)?.ok_or("no name")?;
    session.handle(&created)?;
    assert!(name.contains("named<"), "{name:?}");
    let part = "LongEnoughToFillTheBufferOfASymbolNameOnceItIsRepeatedFourTimesInATuple";
    assert_eq!(name.matches(part).count(), 4, "{name:?}");
    Ok(())
}

/// The trap of a step is given back while another thread has run it and not yet
/// been heard of.
#[test]
fn a_trap_given_back_is_still_known_to_a_thread_that_ran_it()
-> Result<(), Box<dyn std::error::Error>> {
    let (mut session, created, image) = held(ONE_THREAD)?;
    let address = image.entry(first);
    session.borrow_trap(address)?;
    session.handle(&created)?;
    loop {
        let event = next(&mut session)?;
        if matches!(event.kind, EventKind::Trap { address: at } if at == address) {
            session.return_trap(address)?;
            session.handle(&event)?;
            break;
        }
        session.handle(&event)?;
    }
    assert_eq!(hits(&mut session)?, [0usize; 0]);
    Ok(())
}
