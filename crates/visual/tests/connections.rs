//! Which connections a document admits, keeps and removes around declarations
//! that changed or are missing.

use visual::authoring::{Authoring, PortDraft, Refactor, StructureError};
use visual::document::{DocumentData, DocumentId, GraphId};
use visual::graph::{
    Counters, DataType, EdgeRecord, Edit, Endpoint, Fragment, GraphError, Kind, Literal, NodeId,
    NodeRecord, Pin, Position, Properties, Session, SymbolId,
};

type Outcome = Result<(), StructureError>;

const ORIGIN: Position = Position::new(0, 0);
const MAIN: GraphId = GraphId::new(0);
const MISSING: SymbolId = SymbolId::new(999);

fn document() -> Result<Authoring, StructureError> {
    let mut authoring = Authoring::new(DocumentId::new(1), [])?;
    authoring.create_graph("Event Graph")?;
    Ok(authoring)
}

fn run(authoring: &mut Authoring, refactor: &Refactor) -> Result<(), StructureError> {
    let plan = authoring.plan(refactor)?;
    authoring.commit(plan)?;
    Ok(())
}

fn port(id: Option<SymbolId>, name: &str, ty: DataType) -> PortDraft {
    PortDraft {
        id,
        name: String::from(name),
        default: Literal::default_of(ty),
    }
}

/// A function with `i64` ports of the given names, and their identities.
struct Declared {
    id: SymbolId,
    inputs: Vec<SymbolId>,
    outputs: Vec<SymbolId>,
}

fn declare(
    authoring: &mut Authoring,
    inputs: &[&str],
    outputs: &[&str],
) -> Result<Declared, StructureError> {
    let plan = authoring.plan(&Refactor::CreateFunction)?;
    let created = authoring.commit(plan)?.symbol;
    let id = created.ok_or(StructureError::MissingSymbol)?;
    let drafted = |names: &[&str]| {
        let ports = names.iter().map(|name| port(None, name, DataType::Integer));
        ports.collect()
    };
    let refactor = Refactor::SetSignature {
        id,
        inputs: drafted(inputs),
        outputs: drafted(outputs),
    };
    run(authoring, &refactor)?;
    let function = authoring.symbols().function(id);
    let function = function.ok_or(StructureError::MissingSymbol)?;
    Ok(Declared {
        id,
        inputs: function.inputs.iter().map(|port| port.id).collect(),
        outputs: function.outputs.iter().map(|port| port.id).collect(),
    })
}

fn signature(id: SymbolId, inputs: Vec<PortDraft>, outputs: Vec<PortDraft>) -> Refactor {
    Refactor::SetSignature {
        id,
        inputs,
        outputs,
    }
}

fn place(authoring: &mut Authoring, kind: Kind) -> Result<NodeId, StructureError> {
    let placed = authoring.place(MAIN, kind, ORIGIN)?;
    placed.ok_or(StructureError::Graph(GraphError::MissingNode))
}

fn connect(authoring: &mut Authoring, from: Endpoint, to: Endpoint) -> Result<(), GraphError> {
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let revision = session.revision();
    authoring
        .edit(MAIN)
        .apply(revision, Edit::Connect(from, to))?;
    Ok(())
}

fn end(node: NodeId, pin: Pin) -> Endpoint {
    Endpoint { node, pin }
}

fn copied(authoring: &Authoring, ids: &[NodeId]) -> Result<Fragment, GraphError> {
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    Fragment::capture(session.graph(), ids)
}

/// Paste `fragment` with a redo waiting, and require that the refusal leaves
/// content, identity counters and history exactly as they were.
fn refused(authoring: &mut Authoring, fragment: &Fragment, expected: GraphError) -> Outcome {
    place(authoring, Kind::Health)?;
    authoring.undo()?;
    let data = authoring.snapshot()?;
    let (version, stamp) = (authoring.version(), authoring.stamp());
    let origin = authoring.id();
    let pasted = authoring.paste(MAIN, origin, fragment, ORIGIN);
    assert_eq!(pasted, Err(expected));
    assert_eq!(authoring.snapshot()?, data);
    assert_eq!((authoring.version(), authoring.stamp()), (version, stamp));
    assert!(authoring.can_redo());
    Ok(())
}

#[test]
fn a_copied_connection_into_a_retyped_parameter_is_not_pasted() -> Outcome {
    let mut authoring = document()?;
    let function = declare(&mut authoring, &["value"], &[])?;
    let parameter = *function.inputs.first().ok_or(GraphError::InvalidPin)?;
    let literal = place(&mut authoring, Kind::Literal(DataType::Integer))?;
    let call = place(&mut authoring, Kind::Call(function.id))?;
    connect(
        &mut authoring,
        end(literal, Pin::Value),
        end(call, Pin::Port(parameter)),
    )?;
    let fragment = copied(&authoring, &[literal, call])?;
    let retyped = Vec::from([port(Some(parameter), "value", DataType::Text)]);
    run(&mut authoring, &signature(function.id, retyped, Vec::new()))?;
    refused(&mut authoring, &fragment, GraphError::IncompatibleType)
}

#[test]
fn a_copied_connection_into_a_removed_parameter_is_not_pasted() -> Outcome {
    let mut authoring = document()?;
    let function = declare(&mut authoring, &["value"], &[])?;
    let parameter = *function.inputs.first().ok_or(GraphError::InvalidPin)?;
    let literal = place(&mut authoring, Kind::Literal(DataType::Integer))?;
    let call = place(&mut authoring, Kind::Call(function.id))?;
    connect(
        &mut authoring,
        end(literal, Pin::Value),
        end(call, Pin::Port(parameter)),
    )?;
    let fragment = copied(&authoring, &[literal, call])?;
    run(
        &mut authoring,
        &signature(function.id, Vec::new(), Vec::new()),
    )?;
    refused(&mut authoring, &fragment, GraphError::InvalidPin)
}

#[test]
fn a_copied_connection_from_a_removed_result_is_not_pasted() -> Outcome {
    let mut authoring = document()?;
    let function = declare(&mut authoring, &[], &["total"])?;
    let result = *function.outputs.first().ok_or(GraphError::InvalidPin)?;
    let call = place(&mut authoring, Kind::Call(function.id))?;
    let sum = place(&mut authoring, Kind::AddInteger)?;
    connect(
        &mut authoring,
        end(call, Pin::Port(result)),
        end(sum, Pin::Left),
    )?;
    let fragment = copied(&authoring, &[call, sum])?;
    run(
        &mut authoring,
        &signature(function.id, Vec::new(), Vec::new()),
    )?;
    refused(&mut authoring, &fragment, GraphError::InvalidPin)
}

fn record(id: usize, kind: Kind) -> NodeRecord {
    NodeRecord {
        id,
        kind,
        title: None,
        position: ORIGIN,
        properties: Properties::default(),
        trigger: None,
        literal: None,
        given: visual::graph::Given::default(),
    }
}

/// A stored connection, from an output to an input, by node position.
type Stored = ((usize, Pin), (usize, Pin));

/// The document as stored, with the event graph holding exactly this content.
fn stored(
    authoring: &Authoring,
    kinds: &[Kind],
    links: &[Stored],
) -> Result<Authoring, StructureError> {
    let mut data: DocumentData = authoring.snapshot()?;
    data.next_symbol = MISSING.number() + 1;
    for graph in data.graphs.iter_mut().filter(|graph| graph.id == MAIN) {
        let nodes = kinds.iter().enumerate();
        graph.data.nodes = nodes.map(|(id, kind)| record(id, *kind)).collect();
        graph.data.edges = (1..)
            .zip(links)
            .map(|(id, (from, to))| EdgeRecord {
                id,
                from: *from,
                to: *to,
            })
            .collect();
        graph.data.counters = Counters {
            nodes: kinds.len(),
            edges: graph.data.edges.last().map_or(0, |edge| edge.id),
            frames: 0,
        };
    }
    Authoring::restore(&data).map_err(|_| StructureError::MissingSymbol)
}

/// How many connections the graph counts, and how many it shows.
fn links(authoring: &Authoring) -> Result<(usize, usize), GraphError> {
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let graph = session.graph();
    Ok((graph.link_count(), graph.edges().count()))
}

/// Commit a change that takes away the one stored connection, then travel over it.
fn removes_the_connection(authoring: &mut Authoring, refactor: &Refactor) -> Outcome {
    let before = authoring.snapshot()?;
    let plan = authoring.plan(refactor)?;
    assert_eq!(plan.impact().links, 1);
    authoring.commit(plan)?;
    assert_eq!(links(authoring)?, (0, 0));
    let after = authoring.snapshot()?;
    let reopened = Authoring::restore(&after).map_err(|_| StructureError::MissingSymbol)?;
    assert_eq!(links(&reopened)?, (0, 0));
    authoring.undo()?;
    assert_eq!(links(authoring)?, (1, 1));
    assert_eq!(authoring.snapshot()?, before);
    authoring.redo()?;
    assert_eq!(links(authoring)?, (0, 0));
    assert_eq!(authoring.snapshot()?, after);
    Ok(())
}

#[test]
fn removing_a_parameter_removes_what_a_missing_declaration_fed_it() -> Outcome {
    let mut origin = document()?;
    let function = declare(&mut origin, &["value"], &[])?;
    let parameter = *function.inputs.first().ok_or(GraphError::InvalidPin)?;
    let mut authoring = stored(
        &origin,
        &[Kind::Get(MISSING), Kind::Call(function.id)],
        &[((0, Pin::Value), (1, Pin::Port(parameter)))],
    )?;
    let refactor = signature(function.id, Vec::new(), Vec::new());
    removes_the_connection(&mut authoring, &refactor)
}

#[test]
fn removing_a_result_removes_what_it_fed_a_missing_declaration() -> Outcome {
    let mut origin = document()?;
    let function = declare(&mut origin, &[], &["total"])?;
    let result = *function.outputs.first().ok_or(GraphError::InvalidPin)?;
    let mut authoring = stored(
        &origin,
        &[Kind::Call(function.id), Kind::Set(MISSING)],
        &[((0, Pin::Port(result)), (1, Pin::Value))],
    )?;
    let refactor = signature(function.id, Vec::new(), Vec::new());
    removes_the_connection(&mut authoring, &refactor)
}

#[test]
fn a_connection_from_a_missing_declaration_stays_while_its_port_does() -> Outcome {
    let mut origin = document()?;
    let function = declare(&mut origin, &["kept", "dropped"], &[])?;
    let kept = *function.inputs.first().ok_or(GraphError::InvalidPin)?;
    let mut authoring = stored(
        &origin,
        &[Kind::Get(MISSING), Kind::Call(function.id)],
        &[((0, Pin::Value), (1, Pin::Port(kept)))],
    )?;
    let remaining = Vec::from([port(Some(kept), "kept", DataType::Integer)]);
    let plan = authoring.plan(&signature(function.id, remaining, Vec::new()))?;
    assert_eq!(plan.impact().links, 0);
    authoring.commit(plan)?;
    assert_eq!(links(&authoring)?, (1, 1));
    let saved = authoring.snapshot()?;
    let reopened = Authoring::restore(&saved).map_err(|_| StructureError::MissingSymbol)?;
    assert_eq!(links(&reopened)?, (1, 1));
    authoring.undo()?;
    assert_eq!(links(&authoring)?, (1, 1));
    authoring.redo()?;
    assert_eq!(authoring.snapshot()?, saved);
    Ok(())
}

/// `Set Health → missing call → Set Health` as stored, plus two unconnected nodes.
fn around_a_missing_call() -> Result<(Authoring, Vec<NodeId>), StructureError> {
    let kinds = [
        Kind::SetHealth,
        Kind::Call(MISSING),
        Kind::SetHealth,
        Kind::SetHealth,
        Kind::Death,
    ];
    let history = [
        ((0, Pin::Next), (1, Pin::Enter)),
        ((1, Pin::Next), (2, Pin::Enter)),
    ];
    let authoring = stored(&document()?, &kinds, &history)?;
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let ids = session.graph().nodes().map(|node| node.id()).collect();
    Ok((authoring, ids))
}

#[test]
fn no_execution_connection_is_made_into_a_missing_declaration() -> Outcome {
    let (mut authoring, ids) = around_a_missing_call()?;
    let [_, missing, _, free, _] = ids.as_slice() else {
        return Err(StructureError::MissingSymbol);
    };
    let data = authoring.snapshot()?;
    let made = connect(
        &mut authoring,
        end(*free, Pin::Next),
        end(*missing, Pin::Enter),
    );
    assert_eq!(made, Err(GraphError::Unresolved));
    assert_eq!(authoring.snapshot()?, data);
    assert!(!authoring.can_undo());
    Ok(())
}

#[test]
fn no_execution_connection_is_made_from_a_missing_declaration() -> Outcome {
    let (mut authoring, ids) = around_a_missing_call()?;
    let [_, missing, _, _, death] = ids.as_slice() else {
        return Err(StructureError::MissingSymbol);
    };
    let data = authoring.snapshot()?;
    let made = connect(
        &mut authoring,
        end(*missing, Pin::Next),
        end(*death, Pin::Enter),
    );
    assert_eq!(made, Err(GraphError::Unresolved));
    assert_eq!(authoring.snapshot()?, data);
    assert!(!authoring.can_undo());
    Ok(())
}

#[test]
fn stored_execution_connections_of_a_missing_declaration_are_kept() -> Outcome {
    let (authoring, _) = around_a_missing_call()?;
    let session = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let graph = session.graph();
    assert_eq!(links(&authoring)?, (2, 2));
    for link in graph.edges() {
        let carried = graph.stored_type(link.from, link.to)?;
        assert_eq!(carried, visual::graph::ValueType::Execution);
    }
    let saved = authoring.snapshot()?;
    let reopened = Authoring::restore(&saved).map_err(|_| StructureError::MissingSymbol)?;
    assert_eq!(reopened.snapshot()?, saved);
    Ok(())
}

/// Paste two connected nodes of the stored chain straight into a session, with
/// a redo waiting, and require that the refusal changes nothing.
fn low_level_paste_is_refused(pair: [usize; 2]) -> Outcome {
    let (authoring, ids) = around_a_missing_call()?;
    let stored = authoring.session(MAIN).ok_or(GraphError::StaleRevision)?;
    let Ok(mut session) = Session::restore(&stored.snapshot()?, 16, 16) else {
        return Err(StructureError::MissingSymbol);
    };
    let [first, second] = pair.map(|index| ids.get(index).copied());
    let pair = [
        first.ok_or(GraphError::MissingNode)?,
        second.ok_or(GraphError::MissingNode)?,
    ];
    let fragment = Fragment::capture(session.graph(), &pair)?;
    let moved = Edit::Move(pair[0], Position::new(7, 7));
    session.apply(session.revision(), moved)?;
    session.undo(session.revision())?;
    let data = session.snapshot()?;
    let revision = session.revision();
    let pasted = session.paste_fragment(revision, &fragment, ORIGIN);
    assert_eq!(pasted, Err(GraphError::Unresolved));
    assert_eq!(session.snapshot()?, data);
    assert_eq!(session.revision(), revision);
    assert!(!session.can_undo());
    assert!(session.can_redo());
    Ok(())
}

#[test]
fn a_session_pastes_no_execution_connection_into_a_missing_declaration() -> Outcome {
    low_level_paste_is_refused([0, 1])
}

#[test]
fn a_session_pastes_no_execution_connection_from_a_missing_declaration() -> Outcome {
    low_level_paste_is_refused([1, 2])
}
