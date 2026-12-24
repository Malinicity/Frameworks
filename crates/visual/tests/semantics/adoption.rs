//! A merged document is admitted whole before it replaces anything.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Authoring, Refactor};
use visual::document::{DocumentData, GraphId};
use visual::graph::{
    DataType, EdgeRecord, Edit, FrameRecord, FrameRect, GraphError, Kind, Literal, NodeId,
    NodeRecord, Pin, Position, Properties, SymbolId,
};
use visual::semantic::Scope;

fn node(id: usize, kind: Kind) -> NodeRecord {
    NodeRecord {
        id,
        kind,
        title: None,
        position: Position::new(0, 0),
        properties: Properties::default(),
        trigger: None,
        literal: None,
        given: visual::graph::Given::default(),
    }
}

/// The open document with a second graph holding two nodes, as a candidate
/// that `damage` then breaks in one way.
fn candidate(fixture: &Fixture, damage: impl FnOnce(&mut DocumentData)) -> Made<DocumentData> {
    let mut data = fixture.snapshot()?;
    let mut graph = data.graphs.first().ok_or("no graph")?.clone();
    graph.id = GraphId::new(1);
    graph.name = "Incoming".into();
    graph.data.nodes = Vec::from([node(0, Kind::Damage), node(1, Kind::Death)]);
    graph.data.counters.nodes = 2;
    data.graphs.push(graph);
    data.next_graph = 2;
    damage(&mut data);
    Ok(data)
}

fn incoming(data: &mut DocumentData, change: impl FnOnce(&mut visual::graph::GraphData)) {
    if let Some(graph) = data.graphs.get_mut(1) {
        change(&mut graph.data);
    }
}

fn wire(id: u64, from: (usize, Pin), to: (usize, Pin)) -> EdgeRecord {
    EdgeRecord { id, from, to }
}

/// Adopting the damaged candidate is refused with `message`, and the document
/// is exactly as it was.
fn refuses(message: &str, damage: impl FnOnce(&mut DocumentData)) -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Print)?;
    let merged = candidate(&fixture, damage)?;
    let before = fixture.snapshot()?;
    let version = fixture.authoring.version();
    let stamp = fixture.authoring.stamp();
    let outcome = match fixture.authoring.plan(&Refactor::Adopt(Box::new(merged))) {
        Ok(plan) => fixture.authoring.commit(plan).map(drop),
        Err(error) => Err(error),
    };
    assert_eq!(outcome.err().map(|error| error.message()), Some(message));
    assert_eq!(fixture.snapshot()?, before);
    assert!(fixture.authoring.is_at(&version));
    assert_eq!(fixture.authoring.stamp(), stamp);
    Ok(())
}

#[test]
fn an_undamaged_candidate_is_adopted() -> Outcome {
    let mut fixture = Fixture::new()?;
    let merged = candidate(&fixture, |_| {})?;
    fixture.plan_commit(&Refactor::Adopt(Box::new(merged.clone())))?;
    assert_eq!(fixture.snapshot()?.graphs, merged.graphs);
    Ok(())
}

#[test]
fn two_nodes_with_one_identity() -> Outcome {
    refuses(
        "Identities must be unique and in ascending order.",
        |data| {
            incoming(data, |graph| {
                graph.nodes = Vec::from([node(1, Kind::Damage), node(1, Kind::Death)]);
            });
        },
    )
}

#[test]
fn a_counter_below_a_stored_node() -> Outcome {
    refuses(
        "An allocation counter is below a stored identity.",
        |data| {
            incoming(data, |graph| graph.counters.nodes = 1);
        },
    )
}

#[test]
fn a_graph_counter_below_a_stored_graph() -> Outcome {
    refuses(
        "The graph identity counter is missing or too low.",
        |data| {
            data.next_graph = 1;
        },
    )
}

#[test]
fn two_graphs_with_one_identity() -> Outcome {
    refuses("Two graphs share one identity.", |data| {
        if let Some(mut twin) = data.graphs.get(1).cloned() {
            twin.name = "Twin".into();
            data.graphs.push(twin);
        }
    })
}

#[test]
fn a_document_without_graphs() -> Outcome {
    refuses("The document contains no graphs.", |data| {
        data.graphs.clear()
    })
}

#[test]
fn a_connection_to_a_pin_that_does_not_exist() -> Outcome {
    refuses(visual::graph::GraphError::InvalidPin.message(), |data| {
        incoming(data, |graph| {
            graph.edges = Vec::from([wire(1, (0, Pin::Next), (1, Pin::Left))]);
            graph.counters.edges = 1;
        });
    })
}

#[test]
fn a_connection_between_types_that_do_not_fit() -> Outcome {
    refuses(
        visual::graph::GraphError::IncompatibleType.message(),
        |data| {
            incoming(data, |graph| {
                let mut text = node(0, Kind::Literal(DataType::Text));
                text.literal = Literal::default_of(DataType::Text).into();
                graph.nodes = Vec::from([text, node(1, Kind::Branch)]);
                graph.edges = Vec::from([wire(1, (0, Pin::Value), (1, Pin::Condition))]);
                graph.counters.edges = 1;
            });
        },
    )
}

#[test]
fn an_execution_output_with_two_destinations() -> Outcome {
    refuses(
        "An execution output has more than one connection.",
        |data| {
            incoming(data, |graph| {
                graph.nodes.push(node(2, Kind::Death));
                graph.counters.nodes = 3;
                graph.edges = Vec::from([
                    wire(1, (0, Pin::Next), (1, Pin::Enter)),
                    wire(2, (0, Pin::Next), (2, Pin::Enter)),
                ]);
                graph.counters.edges = 2;
            });
        },
    )
}

#[test]
fn a_literal_node_holding_a_value_of_another_type() -> Outcome {
    let message = visual::graph::GraphError::InvalidLiteral.message();
    refuses(message, |data| {
        incoming(data, |graph| {
            let mut wrong = node(0, Kind::Literal(DataType::Integer));
            wrong.literal = Literal::default_of(DataType::Text).into();
            graph.nodes = Vec::from([wrong, node(1, Kind::Death)]);
        });
    })
}

#[test]
fn a_frame_around_a_node_that_is_not_stored() -> Outcome {
    refuses(
        "A comment frame refers to a node that is not stored.",
        |data| {
            incoming(data, |graph| {
                if let Ok(rect) = FrameRect::new(Position::new(0, 0), 300, 200) {
                    graph.frames = Vec::from([FrameRecord {
                        id: 0,
                        title: "Lost".into(),
                        rect,
                        members: Vec::from([7]),
                    }]);
                    graph.counters.frames = 1;
                }
            });
        },
    )
}

#[test]
fn a_declaration_the_merge_removed_leaves_its_nodes_in_place() -> Outcome {
    let mut fixture = Fixture::new()?;
    let variable = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    })?;
    fixture.place(Kind::Get(variable))?;
    let mut merged = fixture.snapshot()?;
    merged.symbols.variables.clear();
    let graphs = merged.graphs.clone();
    fixture.plan_commit(&Refactor::Adopt(Box::new(merged)))?;
    assert_eq!(fixture.snapshot()?.graphs, graphs);
    fixture.undo()?;
    assert!(fixture.authoring.symbols().variable(variable).is_some());
    fixture.redo()?;
    assert_eq!(fixture.snapshot()?.graphs, graphs);
    assert_eq!(fixture.reopened()?.graphs, graphs);
    Ok(())
}

/// Every node of the open document presents what it presents after the
/// document is written and opened again.
fn presents_what_reopening_presents(fixture: &Fixture) -> Outcome {
    let reopened = Authoring::restore(&fixture.reopened()?);
    let reopened = reopened.map_err(|error| error.message())?;
    for (graph, _) in fixture.authoring.graphs() {
        let live = fixture.authoring.session(graph).ok_or("no live graph")?;
        let stored = reopened.session(graph).ok_or("no stored graph")?;
        let live: Vec<_> = live.graph().nodes().map(|node| node.contract()).collect();
        let stored: Vec<_> = stored.graph().nodes().map(|node| node.contract()).collect();
        assert_eq!(live, stored);
    }
    Ok(())
}

/// Two integer members, one read into a write of the other.
fn read_into_write() -> Made<(Fixture, SymbolId, NodeId, NodeId)> {
    let mut fixture = Fixture::new()?;
    let member = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    };
    let lost = fixture.declare(&member)?;
    let kept = fixture.declare(&member)?;
    let get = fixture.place(Kind::Get(lost))?;
    let set = fixture.place(Kind::Set(kept))?;
    fixture.connect((get, Pin::Value), (set, Pin::Value))?;
    Ok((fixture, lost, get, set))
}

fn without(fixture: &Fixture, variable: SymbolId) -> Made<DocumentData> {
    let mut merged = fixture.snapshot()?;
    merged.symbols.variables.retain(|item| item.id != variable);
    Ok(merged)
}

#[test]
fn a_node_that_lost_its_declaration_presents_what_reopening_presents() -> Outcome {
    let (mut fixture, lost, _, _) = read_into_write()?;
    let merged = without(&fixture, lost)?;
    fixture.plan_commit(&Refactor::Adopt(Box::new(merged)))?;
    presents_what_reopening_presents(&fixture)?;
    fixture.undo()?;
    presents_what_reopening_presents(&fixture)?;
    fixture.redo()?;
    presents_what_reopening_presents(&fixture)
}

#[test]
fn a_node_that_lost_its_declaration_offers_no_connection() -> Outcome {
    let (mut fixture, lost, get, set) = read_into_write()?;
    let merged = without(&fixture, lost)?;
    fixture.plan_commit(&Refactor::Adopt(Box::new(merged)))?;
    let held = fixture.endpoint(set, Pin::Value);
    fixture
        .edit(Edit::Disconnect(held))
        .map_err(GraphError::message)?;
    let again = Edit::Connect(fixture.endpoint(get, Pin::Value), held);
    assert_eq!(fixture.edit(again), Err(GraphError::Unresolved));
    Ok(())
}

#[test]
fn a_declaration_that_returns_by_merge_resolves_its_nodes_again() -> Outcome {
    let (mut fixture, lost, _, _) = read_into_write()?;
    let whole = fixture.snapshot()?;
    let merged = without(&fixture, lost)?;
    fixture.plan_commit(&Refactor::Adopt(Box::new(merged)))?;
    fixture.plan_commit(&Refactor::Adopt(Box::new(whole)))?;
    presents_what_reopening_presents(&fixture)
}
