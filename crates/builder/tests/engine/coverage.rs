use crate::fixture::{SAY, STRIKE, installed, lines_with, session, stepped};
use crate::{corpus, engine, support::Outcome};
use compiler::Origin;
use debugger::{ReceiverRole, Step, Stop};
use std::sync::atomic::AtomicU64;
use std::time::Duration;
use visual::graph::Kind;

/// The code of a generated line, without the records of arrival it shares the
/// line with.
fn code_of(line: &str) -> &str {
    let mut code = line.trim_start();
    while let Some(rest) = code.strip_prefix("#[cfg(debug_assertions)] crate::trace::passed(") {
        match rest.split_once("; ") {
            Some((_, next)) => code = next,
            None => break,
        }
    }
    code
}

#[test]
fn control_flow_has_source_positions_of_its_own() -> Outcome {
    let doc = corpus::document()?;
    let generated = engine::generated()?;
    let positions = generated.positions();
    for (name, keyword) in [("choose", "if "), ("pick", "match ")] {
        let (graph, _) = doc
            .graphs()
            .find(|(_, held)| *held == name)
            .ok_or("missing control graph")?;
        let body = doc.session(graph).ok_or("missing body")?;
        let node = body
            .graph()
            .nodes()
            .find(|node| matches!(node.kind(), Kind::Branch | Kind::Switch(_)))
            .ok_or("no control node")?;
        let origin = Origin::node(doc.id(), graph, node.id(), &[]);
        assert!(
            positions.iter().any(|pos| {
                let site = generated.map.origin(pos.site.number());
                let source = generated.files.iter().find(|file| file.path == pos.file);
                let line = source
                    .and_then(|file| file.text.lines().nth(pos.line.saturating_sub(1) as usize));
                pos.stop
                    && site == Some(&origin)
                    && line.is_some_and(|text| code_of(text).starts_with(keyword))
            }),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn a_missing_occurrence_does_not_hide_a_real_one() -> Outcome {
    let held = installed("partial-occurrence", SAY)?;
    let point = lines_with(&held, "support::print(")
        .into_iter()
        .next()
        .ok_or("no print")?;
    let mut missing = point.clone();
    missing.file = String::from("src/nonexistent_for_this_test.rs");
    let mut debug = session(&held, None)?;
    debug.add_group(vec![vec![point], vec![missing.clone()]])?;
    assert!(matches!(
        debug.run(Duration::from_secs(90))?,
        Stop::Breakpoint { .. }
    ));
    assert_eq!(debug.take_unresolved(), vec![missing]);
    assert!(debug.take_unresolved().is_empty());
    Ok(())
}

#[test]
fn skipping_a_callee_breakpoint_preserves_the_callers_step_over() -> Outcome {
    let held = installed("step-filtered", STRIKE)?;
    let mut debug = session(&held, None)?;
    let call = lines_with(&held, "crate::functions::hurt_0_")
        .into_iter()
        .next()
        .ok_or("no call")?;
    let inner = lines_with(&held, "value = object.bind().m_health_")
        .into_iter()
        .find(|site| site.role == ReceiverRole::Receiver)
        .ok_or("no receiver")?;
    let at = debug.add_breakpoint(call.clone())?;
    debug.add_breakpoint(inner)?;
    let first = debug.run(Duration::from_secs(90))?;
    assert!(matches!(first, Stop::Breakpoint { index, .. } if index == at));
    let mut passed = Vec::new();
    let other = AtomicU64::new(u64::MAX);
    let stopped = stepped(debug.step_selected(
        Step::Over,
        &[String::from("src/functions.rs")],
        &other,
        &mut passed,
    )?)?;
    assert!(!passed.is_empty());
    assert!(
        stopped
            .function
            .as_ref()
            .is_some_and(|name| name.contains("strike")),
        "{stopped:?}"
    );
    assert!(stopped.line.is_some_and(|line| line != call.line));
    Ok(())
}
