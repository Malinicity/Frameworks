//! Stacks of a real process, stopped where the code is not the module's.

use super::Session;
use super::tests::{LIMIT, ask, held, next, with_lines};
use crate::sys::{EventKind, fixtures, same_path};
use crate::{Frame, Stop};
use std::path::Path;

/// How the program is told what to run when it is the one debugged.
const YIELDS: &str = "yields-to-the-system";
const CALLED_BACK: &str = "called-back-by-the-system";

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

/// Run to the load of the library at `path`, and answer its load bias.
fn loaded(session: &mut Session, path: &Path) -> Result<u64, Box<dyn std::error::Error>> {
    loop {
        let event = next(session)?;
        session.handle(&event)?;
        if let EventKind::Loaded { base, path: found } = &event.kind
            && same_path(found, path)
        {
            return Ok(*base);
        }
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

/// A process of `role`, with its lines, that stops in the system's `yield`.
fn yielding(role: &str) -> Result<Session, Box<dyn std::error::Error>> {
    let (mut session, created, image) = held(role)?;
    with_lines(&mut session, image)?;
    session.handle(&created)?;
    let (library, offset) = fixtures::yielding()?;
    let base = loaded(&mut session, &library)?;
    ask(&mut session, base + offset, 0)?;
    Ok(session)
}

/// The calls on both sides of the system's code are all of the module.
#[test]
fn a_stack_that_leaves_the_module_and_comes_back_keeps_both_spans() -> Outcome {
    let mut session = yielding(CALLED_BACK)?;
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

/// What a pause in the system's code shows of the call that led there.
#[test]
fn a_caller_of_the_system_is_at_the_line_of_its_call() -> Outcome {
    let mut session = yielding(YIELDS)?;
    let stack = stopped_under(&mut session, "into_the_system")?;
    let first = stack.first().ok_or("no frame")?;
    assert_eq!(first.line, Some(fixtures::SYSTEM_CALL), "{stack:?}");
    // What is told is where the call returns to; its names are read before.
    let read = session.walked.first().map(|regs| regs.rip);
    assert_eq!(read, Some(first.address - 1));
    Ok(())
}
