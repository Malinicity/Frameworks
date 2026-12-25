//! Paths of execution that part tell their faults apart: one compilation
//! names each of them, and none that only follows from another.

use super::support::{Fixture, Function, Made, Outcome, port};
use compiler::{Input, Origin, compile};
use visual::document::GraphId;
use visual::graph::{Flow, Kind, Literal, NodeId, Pin};

/// The node of every refusal of `fixture`, in the order they are told.
fn told_at(fixture: &Fixture) -> Made<Vec<NodeId>> {
    let input = Input::capture(&fixture.authoring, |_| None);
    let told = match input {
        Ok(input) => compile(&input).err().ok_or("it compiled")?,
        Err(told) => told,
    };
    let nodes = told.all().iter().map(|refusal| match &refusal.origin {
        Some(Origin::Node { node, .. }) => Ok(*node),
        _ => Err(["not at a node: ", &refusal.to_string()].concat().into()),
    });
    nodes.collect()
}

fn wire(fixture: &mut Fixture, graph: GraphId, from: (NodeId, Pin), to: NodeId) -> Outcome {
    fixture.connect_in(graph, from, (to, Pin::Enter))
}

/// A function whose entry goes to a node of `kind`.
fn entered(kind: Kind) -> Made<(Fixture, Function, NodeId)> {
    let mut fixture = Fixture::new(3)?;
    let go = vec![port("go", Literal::Boolean(false))];
    let f = fixture.function("act", go, vec![])?;
    let node = fixture.place_in(f.graph, kind)?;
    wire(&mut fixture, f.graph, (f.entry, Pin::Next), node)?;
    Ok((fixture, f, node))
}

/// Two nodes that are each refused, one after each of `outs` of `node`.
fn faulty(
    fixture: &mut Fixture,
    graph: GraphId,
    node: NodeId,
    outs: [Pin; 2],
) -> Made<[NodeId; 2]> {
    let first = fixture.place_in(graph, Kind::Death)?;
    let second = fixture.place_in(graph, Kind::Death)?;
    wire(fixture, graph, (node, outs[0]), first)?;
    wire(fixture, graph, (node, outs[1]), second)?;
    Ok([first, second])
}

#[test]
fn each_side_of_a_branch_tells_its_own_fault() -> Outcome {
    let (mut fixture, f, branch) = entered(Kind::Branch)?;
    let go = fixture.port_of(f.id, true, 0)?;
    fixture.connect_in(f.graph, (f.entry, go), (branch, Pin::Condition))?;
    let nodes = faulty(&mut fixture, f.graph, branch, [Pin::True, Pin::False])?;
    assert_eq!(told_at(&fixture)?, nodes);
    Ok(())
}

#[test]
fn each_turn_of_a_sequence_tells_its_own_fault() -> Outcome {
    let (mut fixture, f, sequence) = entered(Kind::Flow(Flow::Sequence(2)))?;
    let outs = [Pin::Slot(0), Pin::Slot(1)];
    let nodes = faulty(&mut fixture, f.graph, sequence, outs)?;
    assert_eq!(told_at(&fixture)?, nodes);
    Ok(())
}

/// The first turn faults on one side and comes back by the other, so the
/// second turn is reached both ways: its fault is still told once, like that
/// of a node both sides of a branch go to.
#[test]
fn a_fault_reached_by_two_paths_is_told_once() -> Outcome {
    let (mut fixture, f, sequence) = entered(Kind::Flow(Flow::Sequence(2)))?;
    let branch = fixture.place_in(f.graph, Kind::Branch)?;
    let go = fixture.port_of(f.id, true, 0)?;
    fixture.connect_in(f.graph, (f.entry, go), (branch, Pin::Condition))?;
    wire(&mut fixture, f.graph, (sequence, Pin::Slot(0)), branch)?;
    let first = fixture.place_in(f.graph, Kind::Death)?;
    let second = fixture.place_in(f.graph, Kind::Death)?;
    wire(&mut fixture, f.graph, (branch, Pin::True), first)?;
    wire(&mut fixture, f.graph, (sequence, Pin::Slot(1)), second)?;
    assert_eq!(told_at(&fixture)?, [first, second]);

    let (mut fixture, f, branch) = entered(Kind::Branch)?;
    let go = fixture.port_of(f.id, true, 0)?;
    fixture.connect_in(f.graph, (f.entry, go), (branch, Pin::Condition))?;
    let shared = fixture.place_in(f.graph, Kind::Death)?;
    wire(&mut fixture, f.graph, (branch, Pin::True), shared)?;
    wire(&mut fixture, f.graph, (branch, Pin::False), shared)?;
    assert_eq!(told_at(&fixture)?, [shared]);
    Ok(())
}
