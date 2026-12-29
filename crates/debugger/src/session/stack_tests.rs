//! Stacks of a real process, stopped where the code is not the module's.

use super::Session;
use super::tests::{LIMIT, ask, entry, held, next, with_lines};
use crate::sys::{self, Event, fixtures};
use crate::{Frame, Stop};

/// How the program is told what to run when it is the one debugged.
const YIELDS: &str = "yields-to-the-system";
const CALLED_BACK: &str = "called-back-by-the-system";
/// A DLL was loaded, as the system numbers its events.
const LOAD_DLL: u32 = 6;

/// What the debugged process runs for these tests.
pub(super) fn debuggee(told: impl Fn(&str) -> bool) {
    if told(YIELDS) {
        fixtures::into_the_system();
    }
    if told(CALLED_BACK) {
        fixtures::called_back_by_the_system();
    }
}

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// Where `name` of the system's first library is. Its exports are loaded for
/// the look only: what stays loaded is what the session loads.
fn in_the_system(
    session: &mut Session,
    created: &Event,
    name: &str,
) -> Result<u64, Box<dyn std::error::Error>> {
    session.handle(created)?;
    loop {
        let event = next()?;
        let [file, base, ..] = event.words;
        let found = event.code == LOAD_DLL
            && sys::path_of(file as usize).is_some_and(|path| path.ends_with("ntdll.dll"));
        if !found {
            session.handle(&event)?;
            continue;
        }
        sys::symbols_load(session.process, file as usize, base)?;
        let address = sys::symbol_address(session.process, name);
        sys::symbols_unload(session.process, base)?;
        session.handle(&event)?;
        return Ok(address.ok_or("no export")?);
    }
}

/// Run to the breakpoint where the stack passes through `function`.
fn stopped_under(
    session: &mut Session,
    function: &str,
) -> Result<Vec<Frame>, Box<dyn std::error::Error>> {
    let named = |frame: &Frame| {
        let name = frame.function.as_deref();
        name.is_some_and(|name| name.ends_with(function))
    };
    loop {
        let Stop::Breakpoint { .. } = session.run(LIMIT)? else {
            return Err(["never stopped under ", function].concat().into());
        };
        let stack = session.stack()?;
        if stack.iter().any(named) {
            return Ok(stack);
        }
    }
}

/// The calls on both sides of the system's code are all of the module.
#[test]
fn a_stack_that_leaves_the_module_and_comes_back_keeps_both_spans() -> Outcome {
    let (mut session, created) = held(CALLED_BACK)?;
    with_lines(&mut session, &created)?;
    let address = in_the_system(&mut session, &created, "NtYieldExecution")?;
    ask(&mut session, address, 0)?;
    let stack = stopped_under(&mut session, "fixtures::compared")?;
    let names: Vec<&str> = stack
        .iter()
        .filter_map(|frame| frame.function.as_deref())
        .collect();
    let place = |wanted: &str| names.iter().position(|name| name.ends_with(wanted));
    let inner = place("fixtures::compared").ok_or("no inner frame")?;
    let outer = place("fixtures::called_back_by_the_system");
    assert!(outer.is_some_and(|outer| outer > inner), "{names:?}");
    assert!(place("session::tests::debuggee").is_some(), "{names:?}");
    Ok(())
}

/// A frame an exception interrupted is at the instruction that raised, not at
/// a call before it.
#[test]
fn a_stack_is_followed_out_of_the_handler_of_an_exception() -> Outcome {
    let (mut session, created) = held(super::stepping_tests::PEEKS)?;
    with_lines(&mut session, &created)?;
    ask(&mut session, entry(fixtures::answering), 0)?;
    session.handle(&created)?;
    let stack = stopped_under(&mut session, "fixtures::answering")?;
    let peek = fixtures::peek as extern "C" fn(usize) -> u32 as usize as u64;
    let at = stack.iter().position(|frame| frame.address == peek);
    let at = at.ok_or("no frame of the read")?;
    let read = session.walked.get(at).map(|regs| regs.rip);
    assert_eq!(read, Some(peek), "{stack:?}");
    let outer = stack.get(at + 1..).ok_or("nothing outside it")?;
    let started = |frame: &Frame| {
        let name = frame.function.as_deref();
        name.is_some_and(|name| name.ends_with("session::tests::debuggee"))
    };
    assert!(outer.iter().any(started), "{stack:?}");
    Ok(())
}

/// What a pause in the system's code shows of the call that led there.
#[test]
fn a_caller_of_the_system_is_at_the_line_of_its_call() -> Outcome {
    let (mut session, created) = held(YIELDS)?;
    with_lines(&mut session, &created)?;
    let address = in_the_system(&mut session, &created, "NtYieldExecution")?;
    ask(&mut session, address, 0)?;
    let stack = stopped_under(&mut session, "into_the_system")?;
    let first = stack.first().ok_or("no frame")?;
    assert_eq!(first.line, Some(fixtures::SYSTEM_CALL), "{stack:?}");
    // What is told is where the call returns to; its names are read before.
    let read = session.walked.first().map(|regs| regs.rip);
    assert_eq!(read, Some(first.address - 1));
    Ok(())
}
