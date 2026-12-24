//! Stepping by the nodes of the program: across the lines of one node, through
//! macros, recursion and a resumed wait.

use crate::fixture::{Installed, installed, lines_with, log, nodes_at, operations, session};
use crate::fixture::{continuations, installed_of, stepped, within};
use crate::support::{Made, Outcome};
use debugger::{Breakpoint, Frame, Operation, Session, Stop};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(90);

fn files() -> [String; 1] {
    [String::from("src/functions.rs")]
}

/// A session that steps by node, stopped at the first of `points` it reaches.
fn stopped_at(held: &Installed, points: Vec<Breakpoint>) -> Made<(Session, Frame)> {
    let mut debug = session(held, None)?;
    debug.step_by(operations(held));
    assert!(!points.is_empty(), "no line to stop at");
    for point in points {
        debug.add_breakpoint(point)?;
    }
    let stop = debug.run(WAIT)?;
    let Stop::Breakpoint { frame, .. } = stop else {
        return Err("expected a breakpoint".into());
    };
    Ok((debug, frame))
}

/// What the line of `frame` is code of.
fn at(held: &Installed, frame: &Frame) -> Made<Operation> {
    let line = frame.line.ok_or("no line")?;
    let all = operations(held);
    let lines = all.get("src/functions.rs").ok_or("no functions")?;
    Ok(lines.get(&line).ok_or("a line of no node")?.clone())
}

/// Announcing a signal is one node and more than one line: one step goes to the
/// next node.
#[test]
fn one_step_over_leaves_a_node_that_is_written_as_several_lines() -> Outcome {
    let held = installed("step-node", "strike")?;
    let emit = lines_with(&held, "emit_signal(&support::name(\"hit\")");
    let (mut debug, frame) = stopped_at(&held, emit)?;
    let next = stepped(debug.step(&files())?)?;
    let (from, to) = (nodes_at(&held, &frame)?, nodes_at(&held, &next)?);
    assert!(from.is_disjoint(&to), "{from:?} {next:?}");
    Ok(())
}

/// Where a function begins is a node of its own: one step goes to the node
/// that follows it and stops before that one acts.
#[test]
fn a_step_from_where_a_function_begins_stops_before_the_next_node_acts() -> Outcome {
    let held = installed("step-first", "say")?;
    let begins = lines_with(&held, "support::enter(");
    let begins = within(&held, begins, "pub fn say_0")?;
    let (mut debug, frame) = stopped_at(&held, begins)?;
    let next = stepped(debug.step(&files())?)?;
    assert!(nodes_at(&held, &next)?.is_disjoint(&nodes_at(&held, &frame)?));
    assert!(!log(&held.project)?.contains("hello from the graph"));
    // Nothing follows that node, so the next step leaves the game to run.
    assert_eq!(debug.step(&files())?, Stop::Exited(0));
    assert!(log(&held.project)?.contains("hello from the graph"));
    Ok(())
}

/// Step over until the stop is at a use of a macro. The code first prepares the
/// places a later node reads, and that is a stop of its own.
fn to_a_use(debug: &mut Session) -> Made<Frame> {
    for _ in 0..2 {
        let next = stepped(debug.step(&files())?)?;
        if debug.use_depth() == Some(0) {
            return Ok(next);
        }
    }
    Err("no use was stopped at".into())
}

/// A macro used twice: each use is stopped at, stepped over whole, gone into
/// and left.
#[test]
fn a_macro_is_stepped_over_into_and_out_of() -> Outcome {
    let held = installed("step-macro", "shared")?;
    let begins = lines_with(&held, "support::enter(");
    let begins = within(&held, begins, "pub fn macro_choice_0")?;
    let (mut debug, _) = stopped_at(&held, begins)?;

    let first = to_a_use(&mut debug)?;
    let one = at(&held, &first)?.through;
    assert_eq!(one.len(), 1);
    let second = stepped(debug.step(&files())?)?;
    assert_eq!(debug.use_depth(), Some(0), "{second:?}");
    let two = at(&held, &second)?.through;
    assert_eq!(two.len(), 1);
    assert_ne!(one, two, "the first use was not stepped over whole");
    let after = stepped(debug.step(&files())?)?;
    assert_eq!(at(&held, &after)?.through, Vec::<u32>::new(), "{after:?}");

    // The same function runs again, and this time the first use is gone into.
    assert!(matches!(debug.run(WAIT)?, Stop::Breakpoint { .. }));
    let at_use = to_a_use(&mut debug)?;
    let inside = stepped(debug.step_into(&files())?)?;
    assert_eq!(inside.address, at_use.address, "going in ran something");
    assert_eq!(debug.use_depth(), None);
    let next = stepped(debug.step(&files())?)?;
    assert_eq!(at(&held, &next)?.through, one, "{next:?}");
    assert!(nodes_at(&held, &next)?.is_disjoint(&nodes_at(&held, &at_use)?));
    let out = stepped(debug.step_out(&files())?)?;
    assert_eq!(debug.use_depth(), Some(0), "{out:?}");
    assert_eq!(at(&held, &out)?.through, two, "{out:?}");
    Ok(())
}

/// A breakpoint on a use of a macro is at the use, not at the node it begins
/// with.
#[test]
fn a_breakpoint_on_a_use_of_a_macro_steps_over_the_whole_use() -> Outcome {
    let held = installed("step-use", "shared")?;
    let all = lines_with(&held, "");
    let all = within(&held, all, "pub fn macro_choice_0")?;
    let known = operations(&held);
    let lines = known.get("src/functions.rs").ok_or("no functions")?;
    let used = |point: &Breakpoint| {
        let held = lines.get(&point.line);
        held.is_some_and(|held| !held.through.is_empty())
    };
    let mut mark = all.into_iter().find(used).ok_or("no line of a use")?;
    mark.use_depth = Some(0);
    let (mut debug, frame) = stopped_at(&held, vec![mark])?;
    assert_eq!(debug.use_depth(), Some(0));
    let one = at(&held, &frame)?.through;
    let next = stepped(debug.step(&files())?)?;
    let two = at(&held, &next)?.through;
    assert_eq!(two.len(), 1, "{next:?}");
    assert_ne!(one, two);
    Ok(())
}

/// How many calls of `carry` the game is inside of.
fn carrying(debug: &mut Session) -> Made<usize> {
    let stack = debug.stack()?;
    let names = stack.iter().filter_map(|frame| frame.function.as_deref());
    Ok(names.filter(|name| name.contains("carry_0")).count())
}

/// Step over the nodes of `carry` until it is at its call of itself.
fn to_the_recursion(debug: &mut Session, held: &Installed) -> Made<()> {
    let calls = lines_with(held, "= crate::functions::carry_0");
    let calls = within(held, calls, "pub fn carry_0")?;
    let call = calls.first().ok_or("no recursive call")?.line;
    let mut seen = Vec::new();
    for _ in 0..8 {
        let next = stepped(debug.step(&files())?)?;
        let line = next.line.ok_or("no line")?;
        assert!(!seen.contains(&line), "a line was stepped to twice");
        seen.push(line);
        if line == call {
            return Ok(());
        }
    }
    Err("the recursive call was not reached".into())
}

#[test]
fn a_call_of_itself_is_gone_into_left_and_stepped_over() -> Outcome {
    let held = installed("step-recursion", "frames")?;
    let start = lines_with(&held, "_ = crate::functions::carry_0");
    let (mut debug, _) = stopped_at(&held, start)?;
    stepped(debug.step_into(&files())?)?;
    assert_eq!(carrying(&mut debug)?, 1);
    to_the_recursion(&mut debug, &held)?;
    stepped(debug.step_into(&files())?)?;
    assert_eq!(carrying(&mut debug)?, 2);
    stepped(debug.step_out(&files())?)?;
    assert_eq!(carrying(&mut debug)?, 1);

    // The deep run of the case, and then another short one.
    assert!(matches!(debug.run(WAIT)?, Stop::Breakpoint { .. }));
    assert!(matches!(debug.run(WAIT)?, Stop::Breakpoint { .. }));
    stepped(debug.step_into(&files())?)?;
    to_the_recursion(&mut debug, &held)?;
    let over = stepped(debug.step(&files())?)?;
    assert_eq!(carrying(&mut debug)?, 1, "{over:?}");
    Ok(())
}

/// What runs after a wait is stepped as any code is, and a step over the wait
/// ends where the continuation goes on, with no breakpoint there.
#[test]
fn a_step_over_a_wait_ends_at_its_continuation() -> Outcome {
    let held = installed("step-resumed", "stages")?;
    let marks = lines_with(&held, "String::from(\"stage B\")");
    let (mut debug, frame) = stopped_at(&held, marks)?;
    debug.link_waits(compiler::WAITS_SYMBOL, continuations(&held));
    let resumed = frame.function.clone().ok_or("no function")?;
    assert!(resumed.contains("stage_0") && resumed.contains("_h0_r"));
    let print = stepped(debug.step(&files())?)?;
    assert!(!log(&held.project)?.contains("stage B"));
    let wait = stepped(debug.step(&files())?)?;
    assert!(log(&held.project)?.contains("stage B"));
    assert!(nodes_at(&held, &print)?.is_disjoint(&nodes_at(&held, &wait)?));
    let next = stepped(debug.step(&files())?)?;
    assert_ne!(next.function.as_ref(), Some(&resumed), "{next:?}");
    assert!(
        next.function
            .as_deref()
            .is_some_and(|held| held.contains("_h0_r"))
    );
    assert!(!log(&held.project)?.contains("stage C"), "it ran past");
    // And the continuation is stepped as any code is.
    let said = stepped(debug.step(&files())?)?;
    assert!(nodes_at(&held, &said)?.is_disjoint(&nodes_at(&held, &next)?));
    assert_eq!(debug.run(WAIT)?, Stop::Exited(0));
    assert!(log(&held.project)?.contains("stage C"));
    Ok(())
}

/// A use of a macro that waits is stepped over whole: the step goes on where
/// each of its continuations does, however deep the wait is.
#[test]
fn a_use_that_waits_is_stepped_over_whole_at_any_nesting() -> Outcome {
    let held = installed_of(crate::napping::program()?, "step-napping", "stages")?;
    let known = operations(&held);
    let lines = known.get("src/functions.rs").ok_or("no functions")?;
    let inner = lines_with(&held, "").into_iter().find(|point| {
        let held = lines.get(&point.line);
        held.is_some_and(|held| held.through.len() == 2)
    });
    let inner = inner.ok_or("no line of the inner use")?;

    // The outer use: two waits, one of them all of a use inside it.
    let mut mark = inner.clone();
    mark.use_depth = Some(0);
    let (mut debug, frame) = stopped_at(&held, vec![mark])?;
    debug.link_waits(compiler::WAITS_SYMBOL, continuations(&held));
    let one = at(&held, &frame)?.through;
    let next = stepped(debug.step(&files())?)?;
    let two = at(&held, &next)?.through;
    assert_eq!(debug.use_depth(), Some(0), "{next:?}");
    assert_ne!(one.first(), two.first(), "the first use was not left");
    let said = log(&held.project)?;
    assert!(said.contains("woke") && said.contains("rested"), "{said}");
    let after = stepped(debug.step(&files())?)?;
    assert_eq!(at(&held, &after)?.through, Vec::<u32>::new(), "{after:?}");
    assert!(!log(&held.project)?.contains("up\n"), "it ran past");
    assert_eq!(debug.run(WAIT)?, Stop::Exited(0));
    drop(debug);

    // The use inside it, which is a wait and nothing more.
    let mut mark = inner;
    mark.use_depth = Some(1);
    let (mut debug, _) = stopped_at(&held, vec![mark])?;
    debug.link_waits(compiler::WAITS_SYMBOL, continuations(&held));
    let next = stepped(debug.step(&files())?)?;
    assert_eq!(at(&held, &next)?.through.len(), 1, "{next:?}");
    assert!(!log(&held.project)?.contains("woke"), "it ran past");
    Ok(())
}

/// A pause lands wherever the game is. Outside the code of nodes there is
/// nothing to step, and the game stays as it is.
#[test]
fn a_step_from_a_pause_outside_the_code_of_nodes_moves_nothing() -> Outcome {
    let held = installed("step-paused", "slow")?;
    let mut debug = session(&held, None)?;
    let stop = debug.run(Duration::from_secs(3))?;
    let Stop::Paused { frame } = stop else {
        return Err("expected a pause".into());
    };
    let after = debug.step(&files())?;
    let Stop::Paused { frame: held_at } = after else {
        return Err("a step was claimed".into());
    };
    assert_eq!(held_at.address, frame.address);
    assert_eq!(debug.run(WAIT)?, Stop::Exited(0));
    Ok(())
}
