//! Real breakpoints, pause and continue in the engine running a generated
//! library, resolved through the library's DWARF. Stepping is in `stepping`.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
#[path = "engine/coverage.rs"]
mod coverage;
mod engine;
#[path = "debug/fixture.rs"]
mod fixture;
#[path = "engine/fixtures.rs"]
mod fixtures;
#[path = "debug/inspect.rs"]
mod inspect;
#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/napping.rs"]
mod napping;
#[path = "debug/operations.rs"]
mod operations;
#[path = "debug/peers.rs"]
mod peers;
#[path = "debug/stepping.rs"]
mod stepping;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;
#[path = "debug/trace.rs"]
mod trace;
#[path = "debug/values.rs"]
mod values;

use debugger::{Error, Local, ReceiverRole, Session, Stop};
use fixture::{SAY, TWINS, installed, launch_of, lines_with, log, session};
use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::Outcome;

#[test]
fn a_breakpoint_stops_before_the_node_acts_and_step_and_continue_follow() -> Outcome {
    let held = installed("breakpoint", SAY)?;
    let project = &held.project;
    let points = lines_with(&held, "support::print(");
    assert!(
        !points.is_empty(),
        "no print node was found in the generated source"
    );
    let mut debug = session(&held, None)?;
    for point in points {
        debug.add_breakpoint(point)?;
    }

    let stop = debug.run(Duration::from_secs(90))?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    let Stop::Breakpoint { frame, .. } = &stop else {
        return Err("expected a breakpoint".into());
    };
    let seen = log(project)?;
    assert!(
        seen.contains("BEFORE_SAY"),
        "the script had not started: {seen}"
    );
    assert!(
        !seen.contains("hello from the graph"),
        "the node had already acted: {seen}"
    );
    assert!(
        frame
            .file
            .as_deref()
            .is_some_and(|file| file.ends_with("functions.rs")),
        "{frame:?}"
    );
    assert!(
        frame
            .function
            .as_deref()
            .is_some_and(|name| name.contains("say")),
        "{frame:?}"
    );
    let line = frame.line.ok_or("no line")?;

    let stepped = debug.step(&[])?;
    let Stop::Stepped { frame: next } = stepped else {
        return Err("expected a step".into());
    };
    assert!(
        next.line.is_some_and(|held| held != line),
        "the step stayed on the line"
    );

    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    let all = log(project)?;
    assert!(
        all.contains("hello from the graph") && all.contains("AFTER_SAY"),
        "{all}"
    );
    Ok(())
}

/// What the frame holds of a number, without running anything to get it.
fn number(debug: &Session, name: &str) -> Option<f64> {
    match debug.local(name) {
        Local::Known(word) => Some(f64::from_bits(word)),
        Local::Unavailable => None,
    }
}

/// A write of state is stopped before it is made. What it is about to write is
/// read from the frame, and continuing makes it once.
#[test]
fn pause_before_write() -> Outcome {
    let held = installed("before-write", "strike_twice")?;
    let writes = lines_with(&held, "object.bind_mut().m_health_");
    let point = writes.first().cloned().ok_or("the write has no line")?;
    let mut debug = session(&held, None)?;
    debug.add_breakpoint(point.clone())?;
    let wait = Duration::from_secs(90);
    // What the health is and what it is to be, at each of the two writes: the
    // second reads what the first one wrote, and it was written once.
    for (health, left) in [(10.0, 8.0), (8.0, 6.0)] {
        let stop = debug.run(wait)?;
        let Stop::Breakpoint { frame, .. } = &stop else {
            return Err("expected a breakpoint".into());
        };
        assert_eq!(frame.line, Some(point.line));
        for _ in 0..2 {
            assert_eq!(number(&debug, "t2"), Some(health));
            assert_eq!(number(&debug, "t3"), Some(left));
        }
        assert!(!log(&held.project)?.contains(&["LEFT ", &left.to_string()].concat()));
    }
    assert_eq!(debug.run(wait)?, Stop::Exited(0));
    let seen = log(&held.project)?;
    assert_eq!(seen.matches("LEFT 8.0").count(), 1, "{seen}");
    assert_eq!(seen.matches("LEFT 6.0").count(), 1, "{seen}");
    Ok(())
}

const IDENTITY: &str = "identity";

#[test]
fn the_instance_that_a_handler_runs_for_is_known_at_the_stop() -> Outcome {
    let held = installed("instance", IDENTITY)?;
    let project = &held.project;
    let points = lines_with(&held, "support::print(");
    let mut debug = session(&held, None)?;
    for point in points {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    let Stop::Breakpoint { frame, .. } = stop else {
        return Err("expected a breakpoint".into());
    };
    assert!(
        frame
            .function
            .as_deref()
            .is_some_and(|name| name.contains("listen")),
        "{frame:?}"
    );
    // The handle of the object is the eight-byte word the frame keeps.
    let Some(id) = debug.instance(ReceiverRole::Receiver) else {
        return Err("the receiver of the handler is not available".into());
    };
    assert_eq!(debug.local("p0"), Local::Known(id));
    assert_eq!(debug.instance(ReceiverRole::Free), None);
    let seen = log(project)?;
    let printed = seen
        .lines()
        .find_map(|line| line.strip_prefix("ACTOR "))
        .ok_or("the script did not print the instance")?;
    assert_eq!(id.to_string(), printed.trim(), "{seen}");
    drop(debug);
    Ok(())
}

const SLOW: &str = "slow";

#[test]
fn a_running_process_pauses_on_request_and_continues() -> Outcome {
    let held = installed("pause", SLOW)?;
    let project = &held.project;
    let mut debug = session(&held, None)?;
    let stop = debug.run(Duration::from_secs(3))?;
    assert!(matches!(stop, Stop::Paused { .. }), "{stop:?}");
    assert!(!log(project)?.contains("SLOW_DONE"));
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    assert!(log(project)?.contains("SLOW_DONE"));
    Ok(())
}

#[test]
fn a_pause_asked_from_another_thread_stops_a_run_that_has_no_end() -> Outcome {
    let held = installed("pause_flag", SLOW)?;
    let project = &held.project;
    let pause = std::sync::Arc::<AtomicBool>::default();
    let mut debug = session(&held, Some(std::sync::Arc::clone(&pause)))?;
    let asker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        pause.store(true, std::sync::atomic::Ordering::Release);
    });
    let started = std::time::Instant::now();
    let stop = debug.run(Duration::from_secs(3600))?;
    asker.join().map_err(|_| "the asking thread failed")?;
    assert!(matches!(stop, Stop::Paused { .. }), "{stop:?}");
    assert!(started.elapsed() < Duration::from_secs(30));
    assert!(!log(project)?.contains("SLOW_DONE"));
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    Ok(())
}

#[test]
fn a_breakpoint_stops_only_for_the_selected_instance_and_the_others_run_on() -> Outcome {
    let held = installed("twins", TWINS)?;
    let project = &held.project;
    let mut debug = session(&held, None)?;
    for point in lines_with(&held, "support::print(") {
        debug.add_breakpoint(point)?;
    }
    let only = std::sync::atomic::AtomicU64::new(0);
    let mut passed = Vec::new();
    let wait = Duration::from_secs(90);

    // Every instance: the first one to be hurt stops the game.
    let first = debug.run(wait)?;
    // Reading the same stop twice gives the same answer.
    assert_eq!(debug.local("p0"), debug.local("p0"));
    let first = debug.only_instance(first, wait, &only, &mut passed)?;
    assert!(matches!(first, Stop::Breakpoint { .. }), "{first:?}");
    assert!(passed.is_empty());
    let Local::Known(chosen) = debug.local("p0") else {
        return Err("the instance is not available".into());
    };

    // Only that one: the second is passed over and the game finishes.
    only.store(chosen, std::sync::atomic::Ordering::Release);
    loop {
        let next = debug.run(wait)?;
        match debug.only_instance(next, wait, &only, &mut passed)? {
            Stop::Exited(code) => {
                assert_eq!(code, 0);
                break;
            }
            // The chosen one may print again once its wait is over.
            stop => assert_eq!(debug.local("p0"), Local::Known(chosen), "{stop:?}"),
        }
    }
    assert_eq!(passed.len(), 1, "{passed:?}");
    assert!(passed.iter().all(|other| *other != chosen));
    let seen = log(project)?;
    let ids = seen
        .lines()
        .find_map(|line| line.strip_prefix("TWINS "))
        .ok_or("the script did not print the instances")?;
    let mut both = ids.split_whitespace();
    let one = both.next().ok_or("the first instance was not printed")?;
    let two = both.next().ok_or("the second instance was not printed")?;
    assert_eq!(chosen.to_string(), one, "{seen}");
    assert_eq!(
        passed.first().map(ToString::to_string).as_deref(),
        Some(two),
        "{seen}"
    );
    Ok(())
}

/// A library that only shares the name's beginning is not the one asked for:
/// the game runs, and its end says the library was never loaded.
#[test]
fn only_the_installed_library_is_debugged() -> Outcome {
    let held = installed("decoy", SAY)?;
    let decoy = held.project.join("libframeworks_game_decoy.so");
    fs::copy(&held.library, &decoy)?;
    let mut launch = launch_of(&held, None)?;
    launch.library = Some(decoy.clone());
    let mut debug = Session::launch(&launch)?;
    for point in lines_with(&held, "support::print(") {
        debug.add_breakpoint(point)?;
    }
    let end = debug.run(Duration::from_secs(90));
    assert!(
        matches!(&end, Err(Error::NotLoaded(path)) if *path == decoy),
        "{end:?}"
    );
    assert!(log(&held.project)?.contains("hello from the graph"));

    launch.library = None;
    let mut debug = Session::launch(&launch)?;
    let point = lines_with(&held, "support::print(").into_iter().next();
    let asked = debug.add_breakpoint(point.ok_or("no print line")?);
    assert!(matches!(asked, Err(Error::NoSymbols(_))), "{asked:?}");
    assert_eq!(debug.run(Duration::from_secs(90))?, Stop::Exited(0));
    Ok(())
}

const TWICE: &str = "twice";

#[test]
fn a_stop_tells_the_calls_that_led_to_it_and_what_each_holds() -> Outcome {
    let held = installed("stack", TWICE)?;
    let mut debug = session(&held, None)?;
    for point in lines_with(&held, "return Ok(") {
        debug.add_breakpoint(point)?;
    }
    let mut stop = debug.run(Duration::from_secs(90))?;
    // Other functions of the corpus may return first.
    for _ in 0..8 {
        let Stop::Breakpoint { frame, .. } = &stop else {
            return Err("expected a breakpoint".into());
        };
        if frame
            .function
            .as_deref()
            .is_some_and(|name| name.contains("add_"))
        {
            break;
        }
        stop = debug.run(Duration::from_secs(90))?;
    }
    let stack = debug.stack()?;
    let names: Vec<&str> = stack
        .iter()
        .filter(|frame| {
            frame
                .file
                .as_deref()
                .is_some_and(|file| file.ends_with("functions.rs"))
        })
        .filter_map(|frame| frame.function.as_deref())
        .collect();
    assert!(
        matches!(names.as_slice(), [first, second, ..] if first.contains("add_") && second.contains("twice_")),
        "{names:?}"
    );
    // Both values of the callee, and the one its caller holds.
    assert_eq!(debug.local_of(0, "p0", 8), Local::Known(21));
    assert_eq!(debug.local_of(0, "p1", 8), Local::Known(21));
    assert_eq!(debug.local_of(1, "p0", 8), Local::Known(21));
    assert_eq!(debug.local_of(0, "nothing", 8), Local::Unavailable);
    // The caller returns next, and then nothing is left.
    assert!(matches!(
        debug.run(Duration::from_secs(90))?,
        Stop::Breakpoint { .. }
    ));
    assert_eq!(debug.run(Duration::from_secs(90))?, Stop::Exited(0));
    Ok(())
}

#[test]
fn the_nodes_execution_reaches_are_heard_without_stopping_the_game_for_them() -> Outcome {
    let held = installed("passed", TWICE)?;
    let mut debug = session(&held, None)?;
    let heard = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&heard);
    debug.follow(
        compiler::PASSED_SYMBOL,
        Box::new(move |passage| {
            if let Ok(mut into) = into.lock() {
                into.append(&mut passage.passes);
            }
        }),
    );
    // One stop, so that the game is still there when what led to it is read.
    for point in lines_with(&held, "return Ok(") {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    let heard = heard.lock().map_err(|_| "the sink failed")?;
    // None of these functions runs for an instance.
    assert!(!heard.is_empty(), "nothing was heard");
    assert!(heard.iter().all(|pass| pass.instance == 0), "{heard:?}");
    Ok(())
}

/// Says something ten times a second for twenty seconds.
const REPEATING: &str = "repeating";

#[test]
fn a_breakpoint_set_or_taken_while_the_game_runs_counts_at_once() -> Outcome {
    let held = installed("live_marks", REPEATING)?;
    let points: Vec<_> = lines_with(&held, "support::print(")
        .into_iter()
        .map(|point| vec![vec![point]])
        .collect();
    let mut debug = session(&held, None)?;
    let (marks, changes) = std::sync::mpsc::channel();
    debug.take_points_from(changes);
    let later = marks.clone();
    let asker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        later.send(points)
    });
    let stop = debug.run(Duration::from_secs(90))?;
    asker.join().map_err(|_| "the asking thread failed")??;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    assert!(!log(&held.project)?.contains("REPEATED"));
    // Every one is taken away again, and the game runs to its end.
    marks.send(Vec::new())?;
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    assert!(log(&held.project)?.contains("REPEATED"));
    Ok(())
}
