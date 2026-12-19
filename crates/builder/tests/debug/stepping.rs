//! Stepping: into, over and out of calls, and the breakpoints a step meets.

use crate::fixture::{SAY, STRIKE, TWINS, installed, lines_with, log, session, stepped};
use crate::support::{Made, Outcome};
use debugger::{Breakpoint, Session, Stop};
use std::path::PathBuf;
use std::time::Duration;

/// A session stopped at the line of `strike` that calls `hurt`.
fn at_the_call(name: &str) -> Made<(Session, PathBuf)> {
    let held = installed(name, STRIKE)?;
    let points = lines_with(&held, "crate::functions::hurt_0_");
    assert!(!points.is_empty(), "the call node has no line");
    let mut debug = session(&held, None)?;
    for point in points {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    let Stop::Breakpoint { frame, .. } = &stop else {
        return Err("expected a breakpoint".into());
    };
    assert!(
        frame
            .function
            .as_deref()
            .is_some_and(|held| held.contains("strike")),
        "{frame:?}"
    );
    Ok((debug, held.project))
}

#[test]
fn step_into_enters_the_call_and_step_out_returns_to_the_caller() -> Outcome {
    let (mut debug, project) = at_the_call("step-into")?;
    let files = [String::from("src/functions.rs")];
    let inside = stepped(debug.step_into(&files)?)?;
    assert!(
        inside
            .function
            .as_deref()
            .is_some_and(|held| held.contains("hurt")),
        "the step did not enter the callee: {inside:?}"
    );
    assert!(
        !log(&project)?.contains("LEFT"),
        "the game ran past the call"
    );
    let back = stepped(debug.step_out(&files)?)?;
    assert!(
        back.function
            .as_deref()
            .is_some_and(|held| held.contains("strike")),
        "the step did not return to the caller: {back:?}"
    );
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    assert!(log(&project)?.contains("LEFT 8.0"), "{}", log(&project)?);
    Ok(())
}

#[test]
fn a_call_into_code_outside_the_scope_is_stepped_over() -> Outcome {
    let held = installed("step-not-into", SAY)?;
    let project = &held.project;
    let mut debug = session(&held, None)?;
    for point in lines_with(&held, "support::print(") {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    // `support::print` is generated code too, but not a file nodes produced.
    let over = stepped(debug.step_into(&[String::from("src/functions.rs")])?)?;
    assert!(
        over.function
            .as_deref()
            .is_some_and(|held| held.contains("say")),
        "{over:?}"
    );
    assert!(
        over.file
            .as_deref()
            .is_some_and(|file| file.ends_with("functions.rs")),
        "{over:?}"
    );
    assert!(log(project)?.contains("hello from the graph"));
    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    Ok(())
}

#[test]
fn leaving_the_outermost_generated_function_lets_the_game_continue() -> Outcome {
    let held = installed("step-out-end", SAY)?;
    let project = &held.project;
    let mut debug = session(&held, None)?;
    for point in lines_with(&held, "support::print(") {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(Duration::from_secs(90))?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    // The caller is the engine: there is no line of ours to stop on.
    let end = debug.step_out(&[String::from("src/functions.rs")])?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    assert!(log(project)?.contains("AFTER_SAY"));
    Ok(())
}

const TWICE: &str = "extends SceneTree\nfunc _initialize():\n\tvar actor = Actor.new()\n\tprint(\"LEFT \", Functions.strike(actor, 2.0))\n\tprint(\"LEFT \", Functions.strike(actor, 2.0))\n\tquit()\n";

/// Two breakpoints on one instruction are one stop, a step over the call they
/// are on gives the byte back, and the next arrival stops there again.
#[test]
fn breakpoints_that_share_an_instruction_stop_once_and_survive_a_step_over_it() -> Outcome {
    let held = installed("shared-trap", TWICE)?;
    let points = lines_with(&held, "crate::functions::hurt_0_");
    let point = points.first().cloned().ok_or("the call node has no line")?;
    let mut debug = session(&held, None)?;
    let first = debug.add_breakpoint(point.clone())?;
    let second = debug.add_breakpoint(point.clone())?;
    assert_ne!(first, second);

    let wait = Duration::from_secs(90);
    let stop = debug.run(wait)?;
    assert!(
        matches!(stop, Stop::Breakpoint { index, .. } if index == first),
        "{stop:?}"
    );
    let files = [String::from("src/functions.rs")];
    let after = stepped(debug.step(&files)?)?;
    assert!(
        after.line.is_some_and(|line| line != point.line),
        "{after:?}"
    );

    // The second call of the script arrives at the same trap, once.
    let again = debug.run(wait)?;
    assert!(
        matches!(again, Stop::Breakpoint { index, .. } if index == first),
        "{again:?}"
    );
    assert_eq!(debug.run(wait)?, Stop::Exited(0));
    let seen = log(&held.project)?;
    assert_eq!(seen.matches("LEFT 8.0").count(), 1, "{seen}");
    assert!(seen.contains("LEFT 6.0"), "{seen}");
    Ok(())
}

/// A breakpoint inside what a step runs over stops the step there.
#[test]
fn a_breakpoint_in_the_code_a_step_runs_over_comes_first() -> Outcome {
    let held = installed("step-priority", STRIKE)?;
    let call = lines_with(&held, "crate::functions::hurt_0_");
    // The first line of the callee that reads the object.
    let inside = lines_with(&held, "value = object.bind().m_health_");
    let mut debug = session(&held, None)?;
    for point in call.into_iter().chain(inside.into_iter().take(1)) {
        debug.add_breakpoint(point)?;
    }
    let wait = Duration::from_secs(90);
    let stop = debug.run(wait)?;
    assert!(matches!(stop, Stop::Breakpoint { .. }), "{stop:?}");
    let over = debug.step(&[String::from("src/functions.rs")])?;
    let Stop::Breakpoint { frame, .. } = &over else {
        return Err("the breakpoint in the callee was stepped over".into());
    };
    let name = frame.function.as_deref();
    assert!(name.is_some_and(|held| held.contains("hurt")), "{frame:?}");
    assert_eq!(debug.run(wait)?, Stop::Exited(0));
    Ok(())
}

/// A step over a call that ends on the line a breakpoint is on stops there as
/// that breakpoint, and the breakpoint is still there the next time.
#[test]
fn a_step_that_arrives_at_a_breakpoint_stops_as_it_and_leaves_it_in_place() -> Outcome {
    let held = installed("step-arrives", TWINS)?;
    // The handler's wait is armed on the line after the one that prints.
    let next = lines_with(&held, ".w_listen_").into_iter().next();
    let next = next.ok_or("the handler has no wait")?;
    let print = Breakpoint {
        line: next.line - 1,
        ..next.clone()
    };
    assert!(lines_with(&held, "support::print(").contains(&print));
    let mut debug = session(&held, None)?;
    let before = debug.add_breakpoint(print)?;
    let after = debug.add_breakpoint(next)?;
    let wait = Duration::from_secs(90);
    let files = [String::from("src/functions.rs")];
    for instance in 0..2 {
        let stop = debug.run(wait)?;
        assert!(
            matches!(stop, Stop::Breakpoint { index, .. } if index == before),
            "{instance}: {stop:?}"
        );
        let over = debug.step(&files)?;
        assert!(
            matches!(over, Stop::Breakpoint { index, .. } if index == after),
            "{instance}: {over:?}"
        );
    }
    assert_eq!(debug.run(wait)?, Stop::Exited(0));
    Ok(())
}

/// A function can be stopped at where it begins and where it gives its result,
/// and not only at what it does in between.
#[test]
fn the_beginning_and_the_end_of_a_function_are_places_to_stop() -> Outcome {
    let held = installed("edges", STRIKE)?;
    let begins = lines_with(&held, "support::enter(");
    let ends = lines_with(&held, "return Ok(");
    let mut debug = session(&held, None)?;
    for point in begins.iter().chain(&ends) {
        debug.add_breakpoint(point.clone())?;
    }
    let mut seen = Vec::new();
    loop {
        match debug.run(Duration::from_secs(90))? {
            Stop::Breakpoint { frame, .. } => {
                let name = frame.function.ok_or("no function")?;
                let at = frame.line.ok_or("no line")?;
                let known = ["strike", "hurt"].into_iter();
                let mut known = known.filter(|held| name.contains(held));
                if let Some(name) = known.next() {
                    seen.push((name, ends.iter().any(|point| point.line == at)));
                }
            }
            Stop::Exited(code) => {
                assert_eq!(code, 0);
                break;
            }
            Stop::Stepped { .. } | Stop::Paused { .. } => return Err("another stop".into()),
        }
    }
    let first = seen.first().copied().ok_or("nothing stopped")?;
    let last = seen.last().copied().ok_or("nothing stopped")?;
    assert_eq!(
        (first, last),
        (("strike", false), ("strike", true)),
        "{seen:?}"
    );
    assert!(seen.contains(&("hurt", false)), "{seen:?}");
    Ok(())
}
