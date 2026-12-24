//! Admission, temporal identity and capacity at the authority of a document.

use visual::authoring::{Authoring, PortDraft, Refactor, StructureError};
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph};
use visual::graph::{
    Counters, DataType, EdgeRecord, Edit, Endpoint, Fragment, GraphData, GraphError, Kind, Literal,
    NodeId, NodeRecord, Pin, Position, Properties, SymbolId,
};
use visual::semantic::{MAX_PORTS, Scope};

type Outcome = Result<(), StructureError>;

const ORIGIN: Position = Position::new(0, 0);
const MAIN: GraphId = GraphId::new(0);

fn document() -> Result<Authoring, StructureError> {
    let mut authoring = Authoring::new(DocumentId::new(1), [])?;
    authoring.create_graph("Event Graph")?;
    Ok(authoring)
}

fn run(authoring: &mut Authoring, refactor: &Refactor) -> Result<SymbolId, StructureError> {
    let plan = authoring.plan(refactor)?;
    let outcome = authoring.commit(plan)?;
    Ok(match outcome.symbol {
        Some(symbol) => symbol,
        None => SymbolId::new(u32::MAX),
    })
}

fn place(authoring: &mut Authoring, kind: Kind) -> Result<NodeId, StructureError> {
    let placed = authoring.place(MAIN, kind, ORIGIN)?;
    placed.ok_or(StructureError::Graph(GraphError::MissingNode))
}

fn edit(authoring: &mut Authoring, change: Edit) -> Result<(), GraphError> {
    let revision = authoring
        .session(MAIN)
        .map_or(visual::graph::Revision::default(), |session| {
            session.revision()
        });
    authoring.edit(MAIN).apply(revision, change)?;
    Ok(())
}

fn end(node: NodeId, pin: Pin) -> Endpoint {
    Endpoint { node, pin }
}

/// A function of the widest admitted signature, all parameters `i64`.
fn wide(authoring: &mut Authoring) -> Result<(SymbolId, Vec<Pin>), StructureError> {
    let id = run(authoring, &Refactor::CreateFunction)?;
    let inputs = (0..MAX_PORTS)
        .map(|index| {
            let mut name = String::from("p");
            name.push_str(&index.to_string());
            PortDraft {
                id: None,
                name,
                default: Literal::default_of(DataType::Integer),
            }
        })
        .collect();
    let outputs = Vec::new();
    run(
        authoring,
        &Refactor::SetSignature {
            id,
            inputs,
            outputs,
        },
    )?;
    let function = authoring.symbols().function(id);
    let function = function.ok_or(StructureError::MissingSymbol)?;
    let pins = function.inputs.iter().map(|port| Pin::Port(port.id));
    Ok((id, pins.collect()))
}

#[test]
fn every_input_of_the_widest_call_is_edited_without_allocating() -> Outcome {
    let mut authoring = document()?;
    let (function, pins) = wide(&mut authoring)?;
    let first = place(&mut authoring, Kind::Literal(DataType::Integer))?;
    let second = place(&mut authoring, Kind::Literal(DataType::Integer))?;
    let call = place(&mut authoring, Kind::Call(function))?;
    let mut result: Result<(), GraphError> = Ok(());
    let measured = allocation_counter::measure(|| {
        result = (|| {
            for pin in &pins {
                let link = Edit::Connect(end(first, Pin::Value), end(call, *pin));
                edit(&mut authoring, link)?;
            }
            for pin in &pins {
                let replace = Edit::Connect(end(second, Pin::Value), end(call, *pin));
                edit(&mut authoring, replace)?;
            }
            for pin in &pins {
                edit(&mut authoring, Edit::Disconnect(end(call, *pin)))?;
            }
            for _ in 0..pins.len() * 3 {
                authoring.undo()?;
            }
            for _ in 0..pins.len() * 3 {
                authoring.redo()?;
            }
            Ok(())
        })();
    });
    result?;
    assert_eq!(measured.count_total, 0);
    Ok(())
}

#[test]
fn a_plan_belongs_to_the_authoring_that_prepared_it() -> Outcome {
    let mut origin = document()?;
    let scope = Scope::Member;
    let ty = DataType::Integer;
    run(&mut origin, &Refactor::CreateVariable { scope, ty })?;
    let data = origin.snapshot()?;
    let Ok(first) = Authoring::restore(&data) else {
        return Err(StructureError::MissingSymbol);
    };
    let Ok(mut second) = Authoring::restore(&data) else {
        return Err(StructureError::MissingSymbol);
    };
    assert_eq!(first.stamp(), second.stamp());
    let plan = first.plan(&Refactor::DeleteVariable(SymbolId::new(0)))?;
    assert_eq!(
        second.commit(plan).err(),
        Some(StructureError::Graph(GraphError::StaleRevision))
    );
    assert_eq!(second.snapshot()?, data);
    Ok(())
}

#[test]
fn an_exhausted_graph_counter_refuses_a_function_body() -> Outcome {
    let mut data = document()?.snapshot()?;
    data.next_graph = u32::MAX;
    let Ok(mut authoring) = Authoring::restore(&data) else {
        return Err(StructureError::MissingSymbol);
    };
    let created = run(&mut authoring, &Refactor::CreateFunction);
    assert_eq!(
        created.err(),
        Some(StructureError::Graph(GraphError::Exhausted))
    );
    assert_eq!(authoring.snapshot()?, data);
    Ok(())
}

#[test]
fn a_document_with_two_graphs_of_one_identity_is_not_restored() -> Outcome {
    let graph = |name: &str| NamedGraph {
        id: MAIN,
        name: name.into(),
        data: GraphData::default(),
    };
    let data = DocumentData::new(DocumentId::new(3), Vec::from([graph("A"), graph("B")]));
    assert!(Authoring::restore(&data).is_err());
    let empty = DocumentData::new(DocumentId::new(3), Vec::new());
    assert!(Authoring::restore(&empty).is_err());
    Ok(())
}

#[test]
fn text_beyond_the_limit_is_refused_when_built_directly() -> Outcome {
    let mut authoring = document()?;
    let node = place(&mut authoring, Kind::Literal(DataType::Text))?;
    let long = Literal::Text("ñ".repeat(4_097).into_boxed_str());
    let before = authoring.snapshot()?;
    assert_eq!(
        edit(&mut authoring, Edit::Literal(node, long.clone())),
        Err(GraphError::InvalidLiteral)
    );
    assert_eq!(authoring.snapshot()?, before);
    let scope = Scope::Member;
    let ty = DataType::Text;
    let id = run(&mut authoring, &Refactor::CreateVariable { scope, ty })?;
    let value = long;
    assert!(authoring.plan(&Refactor::SetDefault { id, value }).is_err());
    Ok(())
}

#[test]
fn an_unresolved_reference_takes_no_new_connection() -> Outcome {
    let mut data = document()?.snapshot()?;
    data.next_symbol = 1;
    let node = |id, kind| NodeRecord {
        id,
        kind,
        title: None,
        position: ORIGIN,
        properties: Properties::default(),
        trigger: None,
        literal: None,
        given: visual::graph::Given::default(),
    };
    for graph in &mut data.graphs {
        graph.data.nodes = Vec::from([
            node(0, Kind::Get(SymbolId::new(0))),
            node(1, Kind::SetHealth),
            node(2, Kind::SetHealth),
        ]);
        graph.data.edges = Vec::from([EdgeRecord {
            id: 1,
            from: (0, Pin::Value),
            to: (1, Pin::Value),
        }]);
        graph.data.counters = Counters {
            nodes: 3,
            edges: 1,
            frames: 0,
        };
    }
    let Ok(mut authoring) = Authoring::restore(&data) else {
        return Err(StructureError::MissingSymbol);
    };
    let session = authoring.session(MAIN).ok_or(StructureError::LastGraph)?;
    let ids: Vec<NodeId> = session.graph().nodes().map(|node| node.id()).collect();
    let [lost, _, health] = ids.as_slice() else {
        return Err(StructureError::MissingSymbol);
    };
    let link = Edit::Connect(end(*lost, Pin::Value), end(*health, Pin::Value));
    assert_eq!(edit(&mut authoring, link), Err(GraphError::Unresolved));
    Ok(())
}

#[test]
fn deleting_a_function_counts_what_its_body_takes_with_it() -> Outcome {
    let mut authoring = document()?;
    let id = run(&mut authoring, &Refactor::CreateFunction)?;
    let plan = authoring.plan(&Refactor::DeleteFunction(id))?;
    assert_eq!(plan.impact().graphs, 1);
    assert_eq!(plan.impact().body_nodes, 1);
    assert_eq!(plan.impact().nodes, 0);
    Ok(())
}

#[test]
fn declaration_history_is_bounded_by_an_explicit_refusal() -> Outcome {
    let mut authoring = document()?;
    let scope = Scope::Member;
    let ty = DataType::Integer;
    let id = run(&mut authoring, &Refactor::CreateVariable { scope, ty })?;
    let mut accepted = 0_usize;
    for step in 0..4_200_usize {
        let name = String::from(if step % 2 == 0 { "left" } else { "right" });
        if run(&mut authoring, &Refactor::RenameVariable { id, name }).is_err() {
            break;
        }
        accepted += 1;
    }
    assert!(accepted < 4_200, "no budget stopped {accepted} steps");
    Ok(())
}

fn restored(data: &DocumentData) -> Result<Authoring, StructureError> {
    Authoring::restore(data).map_err(|_| StructureError::MissingSymbol)
}

fn move_to(authoring: &mut Authoring, node: NodeId, x: i32) -> Result<(), GraphError> {
    edit(authoring, Edit::Move(node, Position::new(x, 0)))
}

#[test]
fn a_plan_does_not_survive_undo_redo_or_its_own_use() -> Outcome {
    let mut authoring = document()?;
    let scope = Scope::Member;
    let ty = DataType::Integer;
    let id = run(&mut authoring, &Refactor::CreateVariable { scope, ty })?;
    let name = String::from("score");
    let refactor = Refactor::RenameVariable { id, name };
    let stale = Some(StructureError::Graph(GraphError::StaleRevision));

    let plan = authoring.plan(&refactor)?;
    let version = authoring.version();
    authoring.undo()?;
    authoring.redo()?;
    assert_eq!(authoring.version(), version, "same content as when planned");
    assert_eq!(authoring.commit(plan).err(), stale);

    let plan = authoring.plan(&refactor)?;
    authoring.commit(plan.clone())?;
    assert_eq!(authoring.commit(plan).err(), stale);
    Ok(())
}

#[test]
fn a_plan_does_not_reach_the_document_reopened_in_its_place() -> Outcome {
    let mut authoring = document()?;
    let scope = Scope::Member;
    let ty = DataType::Integer;
    let id = run(&mut authoring, &Refactor::CreateVariable { scope, ty })?;
    let data = authoring.snapshot()?;
    let first = restored(&data)?;
    let plan = first.plan(&Refactor::DeleteVariable(id))?;
    drop(first);
    let mut reopened = restored(&data)?;
    assert_eq!(
        reopened.commit(plan).err(),
        Some(StructureError::Graph(GraphError::StaleRevision))
    );
    let plan = reopened.plan(&Refactor::DeleteVariable(id))?;
    reopened.commit(plan)?;
    assert!(reopened.symbols().variable(id).is_none());
    Ok(())
}

#[test]
fn a_refused_change_across_graphs_leaves_the_redo_branch_usable() -> Outcome {
    let mut authoring = document()?;
    let scope = Scope::Member;
    let ty = DataType::Integer;
    let id = run(&mut authoring, &Refactor::CreateVariable { scope, ty })?;
    let second = authoring.create_graph("Second")?;
    let reader = place(&mut authoring, Kind::Get(id))?;
    let other = authoring.place(second, Kind::Get(id), ORIGIN)?;
    let other = other.ok_or(GraphError::MissingNode)?;
    // Fill the history of the last graph the change would touch.
    for step in 1..visual::authoring::HISTORY_RESERVE {
        let session = authoring.session(second).ok_or(GraphError::StaleRevision)?;
        let revision = session.revision();
        let x = if step % 2 == 0 { 0 } else { 1 };
        let change = Edit::Move(other, Position::new(x, 7));
        authoring.edit(second).apply(revision, change)?;
    }
    move_to(&mut authoring, reader, 90)?;
    authoring.undo()?;
    assert!(authoring.can_redo());

    let plan = authoring.plan(&Refactor::DeleteVariable(id))?;
    assert_eq!(plan.impact().nodes, 2);
    let data = authoring.snapshot()?;
    let version = authoring.version();
    let stamp = authoring.stamp();
    let revision =
        |authoring: &Authoring, graph| authoring.session(graph).map(|session| session.revision());
    let revisions = (revision(&authoring, MAIN), revision(&authoring, second));
    assert_eq!(
        authoring.commit(plan).err(),
        Some(StructureError::Graph(GraphError::HistoryFull))
    );
    assert_eq!(authoring.snapshot()?, data);
    assert_eq!(authoring.version(), version);
    assert_eq!(authoring.stamp(), stamp);
    assert_eq!(
        (revision(&authoring, MAIN), revision(&authoring, second)),
        revisions
    );
    authoring.redo()?;
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let moved = session.graph().node(reader).map(|node| node.position());
    assert_eq!(moved, Some(Position::new(90, 0)));
    Ok(())
}

#[test]
fn a_change_across_graphs_is_undone_and_redone_in_every_graph() -> Outcome {
    let mut authoring = document()?;
    let scope = Scope::Member;
    let ty = DataType::Integer;
    let id = run(&mut authoring, &Refactor::CreateVariable { scope, ty })?;
    let second = authoring.create_graph("Second")?;
    place(&mut authoring, Kind::Get(id))?;
    authoring.place(second, Kind::Get(id), ORIGIN)?;
    let name = String::from("score");
    let ty = DataType::Text;
    for refactor in [
        Refactor::RenameVariable { id, name },
        Refactor::RetypeVariable { id, ty },
        Refactor::DeleteVariable(id),
    ] {
        let before = authoring.snapshot()?;
        let version = authoring.version();
        run(&mut authoring, &refactor)?;
        let after = authoring.snapshot()?;
        assert_ne!(after, before);
        authoring.undo()?;
        assert_eq!(authoring.snapshot()?, before);
        assert_eq!(authoring.version(), version);
        authoring.redo()?;
        assert_eq!(authoring.snapshot()?, after);
        authoring.undo()?;
    }
    Ok(())
}

#[test]
fn a_node_from_another_document_is_not_admitted_by_its_contract() -> Outcome {
    let mut foreign = document()?;
    let (function, _) = wide(&mut foreign)?;
    let call = place(&mut foreign, Kind::Call(function))?;
    let session = foreign.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let node = session.graph().node(call).ok_or(GraphError::MissingNode)?;
    let template = node.template();

    let mut authoring = document()?;
    let data = authoring.snapshot()?;
    assert_eq!(
        edit(&mut authoring, Edit::Paste(template, ORIGIN)),
        Err(GraphError::Unresolved)
    );
    assert_eq!(authoring.snapshot()?, data);
    assert!(!authoring.can_redo());
    Ok(())
}

#[test]
fn a_copy_taken_before_reopening_is_pasted_after_it() -> Outcome {
    let mut authoring = document()?;
    let (function, _) = wide(&mut authoring)?;
    let call = place(&mut authoring, Kind::Call(function))?;
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let fragment = Fragment::capture(session.graph(), &[call])?;
    let mut reopened = restored(&authoring.snapshot()?)?;
    let origin = authoring.id();
    let pasted = reopened.paste(MAIN, origin, &fragment, Position::new(9, 9))?;
    assert_eq!(pasted.len(), 1);
    reopened.undo()?;
    assert!(!reopened.can_undo());
    Ok(())
}

#[test]
fn reordered_restored_and_pasted_calls_keep_their_room() -> Outcome {
    let mut authoring = document()?;
    let (function, pins) = wide(&mut authoring)?;
    let source = place(&mut authoring, Kind::Literal(DataType::Integer))?;
    let call = place(&mut authoring, Kind::Call(function))?;
    for pin in &pins {
        edit(
            &mut authoring,
            Edit::Connect(end(source, Pin::Value), end(call, *pin)),
        )?;
    }
    let declared = authoring.symbols().function(function);
    let declared = declared.ok_or(StructureError::MissingSymbol)?;
    let mut inputs: Vec<PortDraft> = declared
        .inputs
        .iter()
        .map(|port| PortDraft {
            id: Some(port.id),
            name: String::from(&*port.name),
            default: port.default.clone(),
        })
        .collect();
    inputs.reverse();
    let refactor = Refactor::SetSignature {
        id: function,
        inputs,
        outputs: Vec::new(),
    };
    let plan = authoring.plan(&refactor)?;
    assert!(
        !plan.impact().is_destructive(),
        "reordering keeps every link"
    );
    authoring.commit(plan)?;

    let mut reopened = restored(&authoring.snapshot()?)?;
    let session = reopened.session(MAIN).ok_or(GraphError::StaleRevision)?;
    assert_eq!(session.graph().link_count(), MAX_PORTS);
    let fragment = Fragment::capture(session.graph(), &[source, call])?;
    let origin = reopened.id();
    let pasted = reopened.paste(MAIN, origin, &fragment, Position::new(400, 0))?;
    let copy = *pasted.last().ok_or(GraphError::MissingNode)?;
    for target in [call, copy] {
        let mut result: Result<(), GraphError> = Ok(());
        let measured = allocation_counter::measure(|| {
            result = (|| {
                for pin in &pins {
                    edit(&mut reopened, Edit::Disconnect(end(target, *pin)))?;
                }
                for pin in &pins {
                    let link = Edit::Connect(end(source, Pin::Value), end(target, *pin));
                    edit(&mut reopened, link)?;
                }
                Ok(())
            })();
        });
        result?;
        assert_eq!(measured.count_total, 0);
    }
    Ok(())
}

#[test]
fn incompatible_retyping_of_a_port_removes_only_its_connection() -> Outcome {
    let mut authoring = document()?;
    let (function, pins) = wide(&mut authoring)?;
    let source = place(&mut authoring, Kind::Literal(DataType::Integer))?;
    let call = place(&mut authoring, Kind::Call(function))?;
    for pin in &pins {
        edit(
            &mut authoring,
            Edit::Connect(end(source, Pin::Value), end(call, *pin)),
        )?;
    }
    let declared = authoring.symbols().function(function);
    let declared = declared.ok_or(StructureError::MissingSymbol)?;
    let mut inputs: Vec<PortDraft> = declared
        .inputs
        .iter()
        .map(|port| PortDraft {
            id: Some(port.id),
            name: String::from(&*port.name),
            default: port.default.clone(),
        })
        .collect();
    if let Some(last) = inputs.last_mut() {
        last.default = Literal::default_of(DataType::Text);
    }
    let refactor = Refactor::SetSignature {
        id: function,
        inputs,
        outputs: Vec::new(),
    };
    let plan = authoring.plan(&refactor)?;
    assert_eq!(plan.impact().links, 1);
    authoring.commit(plan)?;
    let links = |authoring: &Authoring| {
        authoring
            .session(MAIN)
            .map(|session| session.graph().link_count())
    };
    assert_eq!(links(&authoring), Some(MAX_PORTS - 1));
    authoring.undo()?;
    assert_eq!(links(&authoring), Some(MAX_PORTS));
    Ok(())
}

#[test]
fn a_new_branch_releases_the_graph_the_abandoned_one_held() -> Outcome {
    let mut authoring = document()?;
    let node = place(&mut authoring, Kind::Health)?;
    let mut result: Outcome = Ok(());
    let held = allocation_counter::measure(|| {
        result = (|| {
            authoring.create_graph("Scratch")?;
            authoring.undo()?;
            Ok(())
        })();
    });
    result?;
    assert!(
        held.bytes_current > 100_000,
        "the undone graph waits in redo"
    );
    let mut branched: Result<(), GraphError> = Ok(());
    let released = allocation_counter::measure(|| {
        branched = move_to(&mut authoring, node, 5);
    });
    branched?;
    assert!(!authoring.can_redo());
    assert!(released.bytes_current < -100_000, "the branch freed it");
    Ok(())
}

#[test]
fn undoing_makes_room_in_a_full_declaration_history() -> Outcome {
    let mut authoring = document()?;
    let scope = Scope::Member;
    let ty = DataType::Integer;
    let id = run(&mut authoring, &Refactor::CreateVariable { scope, ty })?;
    let rename = |name: &str| Refactor::RenameVariable {
        id,
        name: String::from(name),
    };
    let (left, right) = (rename("left"), rename("right"));
    // Creating the graph and the variable took the first two steps.
    for step in 2..visual::authoring::STRUCTURE_STEPS {
        run(&mut authoring, if step % 2 == 0 { &left } else { &right })?;
    }
    let version = authoring.version();
    let refused = run(&mut authoring, &rename("over"));
    assert_eq!(
        refused.err(),
        Some(StructureError::Graph(GraphError::HistoryFull))
    );
    assert_eq!(authoring.version(), version);
    // Ordinary edits have their own, larger budget.
    place(&mut authoring, Kind::Health)?;
    authoring.undo()?;
    authoring.undo()?;
    run(&mut authoring, &rename("over"))?;
    Ok(())
}
