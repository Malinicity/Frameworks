//! A function runs to completion. A step that waits stays a step that waits
//! when it is put inside a macro or a collapsed graph.

use crate::analysis::body;
use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Code, Extraction, Refactor, SelectionError, StructureError};
use visual::graph::{Kind, NodeId, Pin};

/// An event, one step of `kind` and a step after it.
fn chain(kind: Kind) -> Made<(Fixture, NodeId)> {
    let mut fixture = Fixture::new()?;
    let start = fixture.place(Kind::Damage)?;
    let step = fixture.place(kind)?;
    let after = fixture.place(Kind::Print)?;
    fixture.connect((start, Pin::Next), (step, Pin::Enter))?;
    let out = if kind == Kind::Delay {
        Pin::Completed
    } else {
        Pin::Next
    };
    fixture.connect((step, out), (after, Pin::Enter))?;
    Ok((fixture, step))
}

fn extract(fixture: &mut Fixture, node: NodeId, into: Extraction) -> Made<NodeId> {
    let made = fixture.plan_commit(&Refactor::Extract {
        graph: fixture.main,
        nodes: Vec::from([node]),
        into,
    })?;
    made.node
        .ok_or_else(|| "nothing replaced the selection".into())
}

fn function_of(fixture: &Fixture, node: NodeId) -> Option<StructureError> {
    let refactor = Refactor::Extract {
        graph: fixture.main,
        nodes: Vec::from([node]),
        into: Extraction::Function,
    };
    fixture.authoring.plan(&refactor).err()
}

const REFUSED: Option<StructureError> = Some(StructureError::Selection(SelectionError::Effects));

#[test]
fn a_delay_cannot_become_a_function() -> Outcome {
    let (fixture, delay) = chain(Kind::Delay)?;
    assert_eq!(function_of(&fixture, delay), REFUSED);
    Ok(())
}

#[test]
fn a_collapsed_delay_cannot_become_a_function() -> Outcome {
    let (mut fixture, delay) = chain(Kind::Delay)?;
    let usage = extract(&mut fixture, delay, Extraction::Collapse)?;
    assert_eq!(function_of(&fixture, usage), REFUSED);
    Ok(())
}

#[test]
fn a_delay_collapsed_twice_cannot_become_a_function() -> Outcome {
    let (mut fixture, delay) = chain(Kind::Delay)?;
    let usage = extract(&mut fixture, delay, Extraction::Collapse)?;
    let outer = extract(&mut fixture, usage, Extraction::Collapse)?;
    assert_eq!(function_of(&fixture, outer), REFUSED);
    Ok(())
}

#[test]
fn a_macro_that_waits_cannot_become_a_function() -> Outcome {
    let (mut fixture, delay) = chain(Kind::Delay)?;
    let usage = extract(&mut fixture, delay, Extraction::Macro)?;
    assert_eq!(function_of(&fixture, usage), REFUSED);
    Ok(())
}

#[test]
fn a_collapsed_step_that_does_not_wait_can() -> Outcome {
    let (mut fixture, print) = chain(Kind::Print)?;
    let usage = extract(&mut fixture, print, Extraction::Collapse)?;
    assert_eq!(function_of(&fixture, usage), None);
    Ok(())
}

#[test]
fn a_wait_placed_in_a_function_body_is_reported() -> Outcome {
    let mut b = body()?;
    let delay = b.place(Kind::Delay)?;
    let found = b.fixture.authoring.diagnostics();
    let waits: Vec<_> = found
        .iter()
        .filter(|finding| finding.code == Code::SuspendingFunction)
        .map(|finding| finding.node)
        .collect();
    assert_eq!(waits, [Some(delay)]);
    Ok(())
}

#[test]
fn a_use_of_a_macro_that_waits_is_reported_in_a_function_body() -> Outcome {
    let mut b = body()?;
    let made = b.fixture.plan_commit(&Refactor::CreateMacro)?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("no macro")?;
    b.fixture.place_in(graph, Kind::Delay, 100)?;
    let usage = b.place(Kind::Expand(id))?;
    let found = b.fixture.authoring.diagnostics();
    let waits: Vec<_> = found
        .iter()
        .filter(|finding| finding.code == Code::SuspendingFunction)
        .map(|finding| (finding.graph, finding.node))
        .collect();
    assert_eq!(waits, [(b.graph, Some(usage))]);
    Ok(())
}
