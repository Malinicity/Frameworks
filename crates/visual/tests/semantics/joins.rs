//! An execution input takes any number of predecessors; an execution output
//! leads to one place.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Code, Extraction, Refactor};
use visual::document::{decode, encode};
use visual::graph::{
    DisconnectScope, Edit, Endpoint, Fragment, GraphError, Kind, NodeId, Pin, Position, Session,
};

/// A branch whose two paths each set health, and a node both should reach.
struct Diamond {
    fixture: Fixture,
    left: NodeId,
    right: NodeId,
    join: NodeId,
}

fn diamond() -> Made<Diamond> {
    let mut fixture = Fixture::new()?;
    let start = fixture.place(Kind::Damage)?;
    let branch = fixture.place(Kind::Branch)?;
    let left = fixture.place(Kind::SetHealth)?;
    let right = fixture.place(Kind::SetHealth)?;
    let join = fixture.place(Kind::Death)?;
    fixture.connect((start, Pin::Next), (branch, Pin::Enter))?;
    fixture.connect((branch, Pin::True), (left, Pin::Enter))?;
    fixture.connect((branch, Pin::False), (right, Pin::Enter))?;
    Ok(Diamond {
        fixture,
        left,
        right,
        join,
    })
}

fn joined() -> Made<Diamond> {
    let mut d = diamond()?;
    d.fixture
        .connect((d.left, Pin::Next), (d.join, Pin::Enter))?;
    d.fixture
        .connect((d.right, Pin::Next), (d.join, Pin::Enter))?;
    Ok(d)
}

fn sources(fixture: &Fixture, node: NodeId) -> Vec<NodeId> {
    let Some(session) = fixture.authoring.session(fixture.main) else {
        return Vec::new();
    };
    let edges = session.graph().edges();
    let mut found: Vec<_> = edges
        .filter(|link| link.to.node == node && link.to.pin == Pin::Enter)
        .map(|link| link.from.node)
        .collect();
    found.sort();
    found
}

#[test]
fn a_second_predecessor_keeps_the_first() -> Outcome {
    let d = joined()?;
    assert_eq!(sources(&d.fixture, d.join), [d.left, d.right]);
    assert_eq!(d.fixture.links(), 5);
    Ok(())
}

#[test]
fn a_join_survives_writing_and_reading() -> Outcome {
    let d = joined()?;
    let data = d.fixture.reopened()?;
    assert_eq!(data, d.fixture.snapshot()?);
    let graph = data.graphs.first().ok_or("no graph")?;
    assert_eq!(graph.data.edges.len(), 5);
    Ok(())
}

#[test]
fn a_stored_join_is_admitted() -> Outcome {
    let d = diamond()?;
    let mut data = d.fixture.snapshot()?;
    let graph = data.graphs.first_mut().ok_or("no graph")?;
    let next = graph.data.counters.edges;
    for (offset, from) in [d.left, d.right].into_iter().enumerate() {
        let id = next + 1 + u64::try_from(offset)?;
        graph.data.edges.push(visual::graph::EdgeRecord {
            id,
            from: (from.number(), Pin::Next),
            to: (d.join.number(), Pin::Enter),
        });
    }
    graph.data.counters.edges = next + 2;
    let restored = Session::restore(&graph.data, 256, 256);
    assert!(restored.is_ok(), "{restored:?}");
    let text = encode(&data).map_err(|error| error.problem.message())?;
    let read = decode(&text).map_err(|error| error.problem.message())?;
    assert_eq!(read, data);
    Ok(())
}

#[test]
fn retargeting_an_output_leaves_the_other_predecessor() -> Outcome {
    let mut d = joined()?;
    let other = d.fixture.place(Kind::Death)?;
    d.fixture
        .connect((d.left, Pin::Next), (other, Pin::Enter))?;
    assert_eq!(sources(&d.fixture, d.join), [d.right]);
    assert_eq!(sources(&d.fixture, other), [d.left]);
    d.fixture.undo()?;
    assert_eq!(sources(&d.fixture, d.join), [d.left, d.right]);
    assert_eq!(sources(&d.fixture, other), []);
    d.fixture.redo()?;
    assert_eq!(sources(&d.fixture, d.join), [d.right]);
    Ok(())
}

#[test]
fn one_predecessor_is_removed_by_naming_its_connection() -> Outcome {
    let mut d = joined()?;
    let input = d.fixture.endpoint(d.join, Pin::Enter);
    assert_eq!(
        d.fixture.edit(Edit::Disconnect(input)),
        Err(GraphError::SeveralConnections)
    );
    let left = d.fixture.endpoint(d.left, Pin::Next);
    d.fixture
        .edit(Edit::Unlink(left, input))
        .map_err(GraphError::message)?;
    assert_eq!(sources(&d.fixture, d.join), [d.right]);
    assert_eq!(
        d.fixture.edit(Edit::Unlink(left, input)),
        Err(GraphError::NoChange)
    );
    d.fixture.undo()?;
    assert_eq!(sources(&d.fixture, d.join), [d.left, d.right]);
    d.fixture.redo()?;
    assert_eq!(sources(&d.fixture, d.join), [d.right]);
    Ok(())
}

#[test]
fn breaking_every_predecessor_is_its_own_operation() -> Outcome {
    let mut d = joined()?;
    let input = d.fixture.endpoint(d.join, Pin::Enter);
    d.fixture
        .edit(Edit::DisconnectAll(DisconnectScope::Input(input)))
        .map_err(GraphError::message)?;
    assert_eq!(sources(&d.fixture, d.join), []);
    assert_eq!(d.fixture.links(), 3);
    d.fixture.undo()?;
    assert_eq!(sources(&d.fixture, d.join), [d.left, d.right]);
    Ok(())
}

#[test]
fn a_duplicate_predecessor_spends_no_identity() -> Outcome {
    let mut d = joined()?;
    let before = d.fixture.snapshot()?;
    let link = Edit::Connect(
        d.fixture.endpoint(d.left, Pin::Next),
        d.fixture.endpoint(d.join, Pin::Enter),
    );
    assert_eq!(d.fixture.edit(link), Err(GraphError::NoChange));
    assert_eq!(d.fixture.snapshot()?, before);
    Ok(())
}

#[test]
fn deleting_the_joined_node_and_undoing_restores_every_predecessor() -> Outcome {
    let mut d = joined()?;
    let before = d.fixture.snapshot()?;
    d.fixture
        .edit(Edit::Delete(d.join))
        .map_err(GraphError::message)?;
    assert_eq!(d.fixture.links(), 3);
    d.fixture.undo()?;
    assert_eq!(d.fixture.snapshot()?, before);
    d.fixture
        .edit(Edit::Delete(d.left))
        .map_err(GraphError::message)?;
    assert_eq!(sources(&d.fixture, d.join), [d.right]);
    d.fixture.undo()?;
    assert_eq!(d.fixture.snapshot()?, before);
    Ok(())
}

#[test]
fn a_pasted_join_keeps_both_predecessors() -> Outcome {
    let d = joined()?;
    let session = d.fixture.authoring.session(d.fixture.main);
    let graph = session.ok_or("no graph")?.graph();
    let fragment =
        Fragment::capture(graph, &[d.left, d.right, d.join]).map_err(GraphError::message)?;
    let mut target = Session::new(16, 16).map_err(GraphError::message)?;
    let pasted = target
        .paste_fragment(target.revision(), &fragment, Position::new(0, 0))
        .map_err(GraphError::message)?;
    let join = pasted.get(2).copied().ok_or("no join")?;
    let input = Endpoint {
        node: join,
        pin: Pin::Enter,
    };
    assert_eq!(target.graph().sources(input).count(), 2);
    target
        .undo(target.revision())
        .map_err(GraphError::message)?;
    assert_eq!(target.graph().link_count(), 0);
    target
        .redo(target.revision())
        .map_err(GraphError::message)?;
    assert_eq!(target.graph().sources(input).count(), 2);
    Ok(())
}

fn collapsed(d: &mut Diamond, nodes: &[NodeId]) -> Made<NodeId> {
    let outcome = d.fixture.plan_commit(&Refactor::Extract {
        graph: d.fixture.main,
        nodes: nodes.to_vec(),
        into: Extraction::Collapse,
    })?;
    outcome.node.ok_or_else(|| "no collapsed node".into())
}

#[test]
fn predecessors_from_outside_survive_collapse_and_expand() -> Outcome {
    let mut d = joined()?;
    let join = d.join;
    let usage = collapsed(&mut d, &[join])?;
    assert_eq!(d.fixture.links(), 5);
    let session = d.fixture.authoring.session(d.fixture.main);
    let graph = session.ok_or("no graph")?.graph();
    let entered = graph.edges().filter(|link| link.to.node == usage).count();
    assert_eq!(entered, 2);
    d.fixture.plan_commit(&Refactor::ExpandNode {
        graph: d.fixture.main,
        node: usage,
    })?;
    let session = d.fixture.authoring.session(d.fixture.main);
    let graph = session.ok_or("no graph")?.graph();
    let death = graph.nodes().find(|node| node.kind() == Kind::Death);
    let death = death.map(|node| node.id()).ok_or("no death node")?;
    assert_eq!(sources(&d.fixture, death), [d.left, d.right]);
    Ok(())
}

#[test]
fn two_exits_to_one_place_are_one_way_out() -> Outcome {
    let mut d = joined()?;
    let (left, right, join) = (d.left, d.right, d.join);
    let usage = collapsed(&mut d, &[left, right])?;
    let session = d.fixture.authoring.session(d.fixture.main);
    let graph = session.ok_or("no graph")?.graph();
    let node = graph.node(usage).ok_or("no usage")?;
    assert_eq!(node.outputs().len(), 1);
    assert_eq!(sources(&d.fixture, join), [usage]);
    Ok(())
}

#[test]
fn a_join_inside_a_body_survives_collapse_and_expand() -> Outcome {
    let mut d = joined()?;
    let nodes = [d.left, d.right, d.join];
    let usage = collapsed(&mut d, &nodes)?;
    d.fixture.plan_commit(&Refactor::ExpandNode {
        graph: d.fixture.main,
        node: usage,
    })?;
    let session = d.fixture.authoring.session(d.fixture.main);
    let graph = session.ok_or("no graph")?.graph();
    let death = graph.nodes().find(|node| node.kind() == Kind::Death);
    let death = death.map(|node| node.id()).ok_or("no death node")?;
    assert_eq!(sources(&d.fixture, death).len(), 2);
    assert_eq!(d.fixture.links(), 5);
    Ok(())
}

#[test]
fn a_placeholder_that_execution_reaches_is_reported() -> Outcome {
    let mut fixture = Fixture::new()?;
    let start = fixture.place(Kind::Damage)?;
    let placeholder = fixture.place(Kind::Function)?;
    let reported = |fixture: &Fixture| {
        let found = fixture.authoring.diagnostics();
        found
            .iter()
            .any(|finding| finding.code == Code::LegacyPlaceholder)
    };
    assert!(!reported(&fixture));
    fixture.connect((start, Pin::Next), (placeholder, Pin::Enter))?;
    assert!(reported(&fixture));
    Ok(())
}
