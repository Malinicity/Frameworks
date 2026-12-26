//! What the tracer does with a real process: threads, signals, new processes,
//! libraries and its own end.

use super::{Ev, Session};
use crate::sys::{EventKind, fixtures, same_path};
use crate::{Launch, ReceiverRole, Stop};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const LIMIT: Duration = fixtures::PATIENCE;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn launched(role: &str) -> Result<Session, Box<dyn std::error::Error>> {
    Ok(Session::launch(&fixtures::debugged(role)?)?)
}

/// A process held at its start with a breakpoint on `fixtures::touched`.
fn touching(role: &str) -> Result<Session, Box<dyn std::error::Error>> {
    let mut session = launched(role)?;
    let created = fixtures::next(&mut session.target)?;
    let program = std::env::current_exe()?;
    let there = fixtures::mapped_at(&session.target.id()?.to_string(), &program)?;
    let here = fixtures::mapped_at("self", &program)?;
    let function: fn() = fixtures::touched;
    let address = (function as usize as u64)
        .wrapping_add(there)
        .wrapping_sub(here);
    session.claim(address, 0, (ReceiverRole::Unavailable, None))?;
    session.handle(&created)?;
    Ok(session)
}

/// Run to the end, counting the stops at the breakpoint.
fn count(session: &mut Session, code: u32) -> Result<usize, Box<dyn std::error::Error>> {
    let mut found = 0;
    loop {
        match session.run(LIMIT)? {
            Stop::Breakpoint { index: 0, .. } => found += 1,
            Stop::Exited(ended) if ended == code => return Ok(found),
            other => {
                return Err(std::io::Error::other(match other {
                    Stop::Exited(_) => "it ended with another code",
                    _ => "a stop that was not asked for",
                })
                .into());
            }
        }
    }
}

#[test]
fn no_hit_is_lost_while_threads_come_and_go() -> Outcome {
    let mut session = touching(fixtures::CROWD)?;
    let hits = count(&mut session, 0)?;
    assert_eq!(hits, fixtures::CALLERS * fixtures::EACH);
    Ok(())
}

/// The new process has the trap of the breakpoint in its memory until it is
/// let go of.
#[test]
fn a_new_process_runs_a_function_that_holds_a_trap() -> Outcome {
    let mut session = touching(fixtures::FORKS)?;
    assert_eq!(count(&mut session, 0)?, 1);
    Ok(())
}

#[test]
fn a_fault_reaches_the_handler_of_the_process() -> Outcome {
    let mut session = launched(fixtures::FAULTS)?;
    let stop = session.run(LIMIT)?;
    assert_eq!(stop, Stop::Exited(fixtures::HANDLED));
    Ok(())
}

#[test]
fn a_process_ended_by_a_signal_says_which() -> Outcome {
    let mut session = launched(fixtures::ABORTS)?;
    let stop = session.run(LIMIT)?;
    assert_eq!(stop, Stop::Exited(128 + 6));
    Ok(())
}

#[test]
fn a_running_process_is_paused_and_goes_on() -> Outcome {
    let launch = fixtures::debugged(fixtures::WAITS)?;
    let mut session = Session::launch(&launch)?;
    for _ in 0..3 {
        let pause = launch.pause.clone();
        let asked = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            pause.store(true, Ordering::Release);
        });
        let stop = session.run(LIMIT)?;
        assert!(asked.join().is_ok());
        assert!(matches!(stop, Stop::Paused { .. }), "{stop:?}");
    }
    assert_eq!(session.run(LIMIT)?, Stop::Exited(0));
    Ok(())
}

/// What is known of a program is dropped when the process runs another.
#[test]
fn a_process_that_runs_another_program_goes_on() -> Outcome {
    let mut launch: Launch = fixtures::debugged(fixtures::WAITS)?;
    launch.program = "/usr/bin/env".into();
    launch.arguments = vec!["/usr/bin/env".into(), "/usr/bin/true".into()];
    let mut session = Session::launch(&launch)?;
    assert_eq!(session.run(LIMIT)?, Stop::Exited(0));
    Ok(())
}

#[test]
fn a_breakpoint_in_a_library_goes_with_the_library() -> Outcome {
    let (library, function) = fixtures::library()?;
    let mut launch = fixtures::debugged(fixtures::LOADS)?;
    launch.library = Some(library.clone());
    let mut session = Session::launch(&launch)?;
    loop {
        let event = fixtures::next(&mut session.target)?;
        if let EventKind::Loaded { base, path } = &event.kind
            && same_path(path, &library)
        {
            let address = base + function;
            session.claim(address, 0, (ReceiverRole::Unavailable, None))?;
            session.handle(&event)?;
            break;
        }
        session.handle(&event)?;
    }
    let deadline = Instant::now() + LIMIT;
    assert!(matches!(session.go(false, deadline)?, Ev::Hit(_)));
    // It is loaded once more, with no trap, and runs to the end.
    assert!(matches!(session.go(false, deadline)?, Ev::Exited(0)));
    assert!(session.traps.is_empty(), "a trap outlived its library");
    assert!(session.module.is_none());
    Ok(())
}

/// The system ends the game with the thread that debugs it.
#[test]
fn a_debugger_thread_that_dies_takes_its_process_with_it() -> Outcome {
    let launch = fixtures::debugged(fixtures::WAITS)?;
    let (send, receive) = mpsc::channel();
    let debugger = std::thread::spawn(move || -> Result<(), crate::Error> {
        let mut session = Session::launch(&launch)?;
        session.run(Duration::from_millis(100))?;
        if send.send(session.target.id()?).is_err() {
            return Err(crate::Error::Ended);
        }
        // As a thread that dies: nothing of the session is run.
        std::mem::forget(session);
        Ok(())
    });
    let id = receive.recv_timeout(LIMIT)?;
    assert!(debugger.join().is_ok_and(|done| done.is_ok()));
    assert!(fixtures::killed(id), "the process was not killed");
    Ok(())
}
