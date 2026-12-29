//! What a session does with a real process: threads, faults, pauses and the
//! end of the process or of the thread that debugs it.

use super::Session;
use super::tests::{LIMIT, ask, entry, held, launched};
use crate::Stop;
use crate::sys::{self, fixtures};
use std::hint::black_box;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// How the program is told what to run when it is the one debugged.
const CROWD: &str = "threads-that-come-and-go";
const FAULTS: &str = "faults-with-a-handler";
const ABORTS: &str = "aborts";
const WAITS: &str = "waits";
const WAVES: usize = 10;
const CALLERS: usize = 4;
const EACH: usize = 10;

#[inline(never)]
fn touched() {
    black_box(4u64);
}

/// What the debugged process runs for these tests.
pub(super) fn debuggee(told: impl Fn(&str) -> bool) {
    if told(CROWD) {
        for _ in 0..WAVES {
            let call = || (0..EACH).for_each(|_| black_box(touched as fn())());
            let wave: Vec<_> = (0..CALLERS).map(|_| std::thread::spawn(call)).collect();
            assert!(wave.into_iter().all(|thread| thread.join().is_ok()));
        }
    }
    if told(FAULTS) {
        assert!(fixtures::handle_exceptions().is_ok());
        fixtures::fault();
    }
    if told(ABORTS) {
        std::process::abort();
    }
    if told(WAITS) {
        std::thread::sleep(Duration::from_secs(5));
    }
}

#[test]
fn no_hit_is_lost_while_threads_come_and_go() -> Outcome {
    let (mut session, created) = held(CROWD)?;
    ask(&mut session, entry(touched), 0)?;
    session.handle(&created)?;
    let mut hits = 0;
    loop {
        match session.run(LIMIT)? {
            Stop::Breakpoint { index: 0, .. } => hits += 1,
            Stop::Exited(0) => break,
            _ => return Err("a stop that was not asked for".into()),
        }
    }
    assert_eq!(hits, WAVES * CALLERS * EACH);
    Ok(())
}

#[test]
fn a_fault_reaches_the_handler_of_the_process() -> Outcome {
    let mut session = launched(FAULTS)?;
    let stop = session.run(LIMIT)?;
    assert_eq!(stop, Stop::Exited(u32::try_from(fixtures::HANDLED)?));
    Ok(())
}

/// A process that ends itself for a fault says which.
#[test]
fn a_process_that_aborts_says_how_it_ended() -> Outcome {
    let mut session = launched(ABORTS)?;
    // What the system reports for a process that failed fast.
    assert_eq!(session.run(LIMIT)?, Stop::Exited(0xc000_0409));
    Ok(())
}

#[test]
fn a_running_process_is_paused_and_goes_on() -> Outcome {
    let mut session = launched(WAITS)?;
    for _ in 0..3 {
        let pause = std::sync::Arc::clone(&session.pause);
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

/// The system ends the game with the thread that debugs it.
#[test]
fn a_debugger_thread_that_dies_takes_its_process_with_it() -> Outcome {
    let (send, receive) = mpsc::channel();
    let debugger = std::thread::spawn(move || -> Result<(), String> {
        let mut session: Session = launched(WAITS).map_err(|error| error.to_string())?;
        session
            .run(Duration::from_millis(100))
            .map_err(|error| error.to_string())?;
        send.send(session.pid).map_err(|error| error.to_string())?;
        // As a thread that dies: nothing of the session is run.
        std::mem::forget(session);
        Ok(())
    });
    let id = receive.recv_timeout(LIMIT)?;
    assert!(debugger.join().is_ok_and(|done| done.is_ok()));
    let alive = || sys::processes().map(|held| held.iter().any(|one| one.id == id));
    let until = Instant::now() + Duration::from_secs(3);
    while alive()? && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    // Well before it would end by itself.
    assert!(!alive()?, "the process was left behind");
    Ok(())
}
