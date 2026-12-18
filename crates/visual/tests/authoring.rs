//! Declarations and the graphs that use them, changed through the same
//! commands the editor uses.

use visual::authoring::{
    Authoring, Code, Impact, PortDraft, Refactor, Role, StructureError, Version,
};
use visual::document::{DocumentId, GraphId};
use visual::graph::{
    DataType, Edit, Endpoint, Fragment, GraphError, Kind, Literal, NodeId, Pin, Position,
    Properties, SymbolId,
};
use visual::semantic::{Access, Function, Scope, SymbolError};

type Outcome = Result<(), StructureError>;

const ORIGIN: Position = Position::new(0, 0);
const MAIN: GraphId = GraphId::new(0);

fn document() -> Result<Authoring, StructureError> {
    let mut authoring = Authoring::new(DocumentId::new(1), [])?;
    authoring.create_graph("Event Graph")?;
    Ok(authoring)
}

fn run(authoring: &mut Authoring, refactor: Refactor) -> Result<SymbolId, StructureError> {
    let plan = authoring.plan(&refactor)?;
    let outcome = authoring.commit(plan)?;
    Ok(match outcome.symbol {
        Some(symbol) => symbol,
        None => SymbolId::new(u32::MAX),
    })
}

fn variable(
    authoring: &mut Authoring,
    scope: Scope,
    ty: DataType,
    name: &str,
) -> Result<SymbolId, StructureError> {
    let id = run(authoring, Refactor::CreateVariable { scope, ty })?;
    let name = String::from(name);
    run(authoring, Refactor::RenameVariable { id, name })
}

fn port(id: Option<SymbolId>, name: &str, ty: DataType) -> PortDraft {
    PortDraft {
        id,
        name: String::from(name),
        default: Literal::default_of(ty),
    }
}

fn function(authoring: &Authoring, id: SymbolId) -> Result<&Function, StructureError> {
    authoring
        .symbols()
        .function(id)
        .ok_or(StructureError::MissingSymbol)
}

fn place(authoring: &mut Authoring, graph: GraphId, kind: Kind) -> Result<NodeId, StructureError> {
    let placed = authoring.place(graph, kind, ORIGIN)?;
    placed.ok_or(StructureError::Graph(GraphError::MissingNode))
}

fn connect(
    authoring: &mut Authoring,
    graph: GraphId,
    from: (NodeId, Pin),
    to: (NodeId, Pin),
) -> Result<(), GraphError> {
    let edit = Edit::Connect(
        Endpoint {
            node: from.0,
            pin: from.1,
        },
        Endpoint {
            node: to.0,
            pin: to.1,
        },
    );
    let revision = authoring
        .session(graph)
        .map_or(visual::graph::Revision::default(), |session| {
            session.revision()
        });
    authoring.edit(graph).apply(revision, edit)?;
    Ok(())
}

fn links(authoring: &Authoring, graph: GraphId) -> usize {
    match authoring.session(graph) {
        Some(session) => session.graph().edges().count(),
        None => 0,
    }
}

fn nodes(authoring: &Authoring, graph: GraphId) -> usize {
    match authoring.session(graph) {
        Some(session) => session.graph().nodes().count(),
        None => 0,
    }
}

/// `AddScore(delta: i64) -> total: i64` over a member `Score`, called once from
/// the event graph with an integer literal wired into the call.
struct Fixture {
    authoring: Authoring,
    function: SymbolId,
    body: GraphId,
    score: SymbolId,
    delta: SymbolId,
    total: SymbolId,
    call: NodeId,
}

fn fixture() -> Result<Fixture, StructureError> {
    let mut authoring = document()?;
    let score = variable(&mut authoring, Scope::Member, DataType::Integer, "Score")?;
    let plan = authoring.plan(&Refactor::CreateFunction)?;
    let created = authoring.commit(plan)?;
    let id = created.symbol.ok_or(StructureError::MissingSymbol)?;
    let body = created.graph.ok_or(StructureError::MissingSymbol)?;
    authoring.rename_graph(body, "AddScore")?;
    run(
        &mut authoring,
        Refactor::SetSignature {
            id,
            inputs: Vec::from([port(None, "delta", DataType::Integer)]),
            outputs: Vec::from([port(None, "total", DataType::Integer)]),
        },
    )?;
    let signature = function(&authoring, id)?;
    let (Some(delta), Some(total)) = (signature.inputs.first(), signature.outputs.first()) else {
        return Err(StructureError::MissingSymbol);
    };
    let (delta, total) = (delta.id, total.id);
    let literal = place(&mut authoring, MAIN, Kind::Literal(DataType::Integer))?;
    let call = place(&mut authoring, MAIN, Kind::Call(id))?;
    connect(
        &mut authoring,
        MAIN,
        (literal, Pin::Value),
        (call, Pin::Port(delta)),
    )?;
    Ok(Fixture {
        authoring,
        function: id,
        body,
        score,
        delta,
        total,
        call,
    })
}

#[test]
fn a_variable_is_typed_named_and_reversible() -> Outcome {
    let mut authoring = document()?;
    let enabled = variable(&mut authoring, Scope::Member, DataType::Boolean, "Enabled")?;
    let version = authoring.version();
    run(
        &mut authoring,
        Refactor::SetDefault {
            id: enabled,
            value: Literal::Boolean(true),
        },
    )?;
    assert!(!authoring.is_at(&version));
    authoring.undo()?;
    assert!(authoring.is_at(&version));

    let wrong = authoring.plan(&Refactor::SetDefault {
        id: enabled,
        value: Literal::Integer(3),
    });
    assert_eq!(
        wrong.err(),
        Some(StructureError::Graph(GraphError::InvalidLiteral))
    );

    run(
        &mut authoring,
        Refactor::RetypeVariable {
            id: enabled,
            ty: DataType::Text,
        },
    )?;
    let retyped = authoring.symbols().variable(enabled);
    assert_eq!(retyped.map(|found| found.ty()), Some(DataType::Text));
    Ok(())
}

#[test]
fn names_follow_one_policy_without_shadowing() -> Outcome {
    let mut f = fixture()?;
    let rename = |authoring: &Authoring, name: &str| {
        let refactor = Refactor::RenameVariable {
            id: f.score,
            name: String::from(name),
        };
        authoring.plan(&refactor).err()
    };
    let invalid = Some(StructureError::Symbol(SymbolError::InvalidName));
    let taken = Some(StructureError::Symbol(SymbolError::NameTaken));
    assert_eq!(rename(&f.authoring, "2fast"), invalid);
    assert_eq!(rename(&f.authoring, "has space"), invalid);
    assert_eq!(rename(&f.authoring, "_"), invalid);
    assert_eq!(rename(&f.authoring, "addscore"), taken);
    assert_eq!(rename(&f.authoring, "DELTA"), taken);

    // A local may not hide a member, and two functions may reuse a name.
    let local = run(
        &mut f.authoring,
        Refactor::CreateVariable {
            scope: Scope::Local(f.function),
            ty: DataType::Integer,
        },
    )?;
    let hiding = f.authoring.plan(&Refactor::RenameVariable {
        id: local,
        name: String::from("score"),
    });
    assert_eq!(hiding.err(), taken);
    run(
        &mut f.authoring,
        Refactor::RenameVariable {
            id: local,
            name: String::from("step"),
        },
    )?;
    let plan = f.authoring.plan(&Refactor::CreateFunction)?;
    let other = f.authoring.commit(plan)?.symbol;
    let other = other.ok_or(StructureError::MissingSymbol)?;
    variable(
        &mut f.authoring,
        Scope::Local(other),
        DataType::Float,
        "step",
    )?;

    // The name of a function body is the function's name.
    assert_eq!(
        f.authoring.rename_graph(f.body, "Add Score"),
        Err(StructureError::Symbol(SymbolError::FunctionName))
    );
    assert_eq!(
        f.authoring.rename_graph(f.body, "Score"),
        Err(StructureError::Symbol(SymbolError::NameTaken))
    );
    Ok(())
}

#[test]
fn a_call_presents_the_signature_of_its_function() -> Outcome {
    let f = fixture()?;
    let session = f.authoring.session(MAIN);
    let call = session
        .and_then(|session| session.graph().node(f.call))
        .ok_or(GraphError::MissingNode)?;
    assert_eq!(call.title(), "Call AddScore");
    let inputs: Vec<&str> = call.inputs().iter().map(|spec| spec.label()).collect();
    assert_eq!(inputs.len(), 2);
    assert_eq!(inputs.last(), Some(&"delta"));
    assert_eq!(
        call.output_type(Pin::Port(f.total)),
        Some(DataType::Integer.value())
    );
    Ok(())
}

#[test]
fn renaming_and_reordering_parameters_keeps_connections() -> Outcome {
    let mut f = fixture()?;
    let inputs = Vec::from([
        port(None, "enabled", DataType::Boolean),
        port(Some(f.delta), "amount", DataType::Integer),
    ]);
    let plan = f.authoring.plan(&Refactor::SetSignature {
        id: f.function,
        inputs,
        outputs: Vec::from([port(Some(f.total), "total", DataType::Integer)]),
    })?;
    assert_eq!(plan.impact(), Impact::default());
    f.authoring.commit(plan)?;
    let session = f.authoring.session(MAIN);
    let call = session
        .and_then(|session| session.graph().node(f.call))
        .ok_or(GraphError::MissingNode)?;
    assert!(call.incoming_from(Pin::Port(f.delta)).is_some());
    let labels: Vec<&str> = call.inputs().iter().map(|spec| spec.label()).collect();
    assert_eq!(labels.get(1..), Some(["enabled", "amount"].as_slice()));
    f.authoring.rename_graph(f.body, "Accumulate")?;
    let session = f.authoring.session(MAIN);
    let call = session.and_then(|session| session.graph().node(f.call));
    assert_eq!(call.map(|call| call.title()), Some("Call Accumulate"));
    f.authoring.undo()?;
    let session = f.authoring.session(MAIN);
    let call = session.and_then(|session| session.graph().node(f.call));
    assert_eq!(call.map(|call| call.title()), Some("Call AddScore"));
    Ok(())
}

#[test]
fn an_incompatible_signature_states_its_impact_before_it_happens() -> Outcome {
    let mut f = fixture()?;
    let before = f.authoring.version();
    let refactor = Refactor::SetSignature {
        id: f.function,
        inputs: Vec::from([port(Some(f.delta), "delta", DataType::Text)]),
        outputs: Vec::from([port(Some(f.total), "total", DataType::Integer)]),
    };
    let plan = f.authoring.plan(&refactor)?;
    assert_eq!(plan.impact().links, 1);
    assert!(plan.impact().is_destructive());
    drop(plan);
    assert!(f.authoring.is_at(&before));
    assert_eq!(links(&f.authoring, MAIN), 1);

    let plan = f.authoring.plan(&refactor)?;
    f.authoring.commit(plan)?;
    assert_eq!(links(&f.authoring, MAIN), 0);
    f.authoring.undo()?;
    assert_eq!(links(&f.authoring, MAIN), 1);
    assert!(f.authoring.is_at(&before));
    f.authoring.redo()?;
    assert_eq!(links(&f.authoring, MAIN), 0);
    Ok(())
}

#[test]
fn a_prepared_plan_expires_with_any_change() -> Outcome {
    let mut f = fixture()?;
    let plan = f.authoring.plan(&Refactor::DeleteVariable(f.score))?;
    place(&mut f.authoring, MAIN, Kind::Get(f.score))?;
    assert_eq!(
        f.authoring.commit(plan).err(),
        Some(StructureError::Graph(GraphError::StaleRevision))
    );
    assert!(f.authoring.symbols().variable(f.score).is_some());

    // Undo and redo are changes too, even when they return to the same bytes.
    let plan = f.authoring.plan(&Refactor::DeleteVariable(f.score))?;
    f.authoring.undo()?;
    f.authoring.redo()?;
    assert!(f.authoring.commit(plan).is_err());
    Ok(())
}

#[test]
fn deleting_a_variable_removes_its_nodes_in_every_graph_as_one_step() -> Outcome {
    let mut f = fixture()?;
    place(&mut f.authoring, MAIN, Kind::Get(f.score))?;
    let get = place(&mut f.authoring, f.body, Kind::Get(f.score))?;
    let set = place(&mut f.authoring, f.body, Kind::Set(f.score))?;
    connect(
        &mut f.authoring,
        f.body,
        (get, Pin::Value),
        (set, Pin::Value),
    )?;
    let (main, body) = (nodes(&f.authoring, MAIN), nodes(&f.authoring, f.body));

    let plan = f.authoring.plan(&Refactor::DeleteVariable(f.score))?;
    assert_eq!(plan.impact().nodes, 3);
    assert_eq!(plan.impact().links, 1);
    f.authoring.commit(plan)?;
    assert_eq!(nodes(&f.authoring, MAIN), main - 1);
    assert_eq!(nodes(&f.authoring, f.body), body - 2);
    assert_eq!(links(&f.authoring, f.body), 0);

    f.authoring.undo()?;
    assert_eq!(nodes(&f.authoring, MAIN), main);
    assert_eq!(nodes(&f.authoring, f.body), body);
    assert_eq!(links(&f.authoring, f.body), 1);
    assert!(f.authoring.symbols().variable(f.score).is_some());
    Ok(())
}

#[test]
fn deleting_a_function_takes_its_body_locals_and_calls_with_it() -> Outcome {
    let mut f = fixture()?;
    let local = variable(
        &mut f.authoring,
        Scope::Local(f.function),
        DataType::Float,
        "step",
    )?;
    assert_eq!(
        f.authoring.delete_graph(f.body),
        Err(StructureError::FunctionGraph)
    );
    let plan = f.authoring.plan(&Refactor::DeleteFunction(f.function))?;
    let impact = plan.impact();
    assert_eq!((impact.graphs, impact.nodes, impact.links), (1, 1, 1));
    f.authoring.commit(plan)?;
    assert!(f.authoring.session(f.body).is_none());
    assert!(f.authoring.symbols().variable(local).is_none());
    assert_eq!(links(&f.authoring, MAIN), 0);

    f.authoring.undo()?;
    assert_eq!(f.authoring.name(f.body), Some("AddScore"));
    assert!(f.authoring.symbols().variable(local).is_some());
    assert_eq!(links(&f.authoring, MAIN), 1);
    f.authoring.redo()?;
    assert!(f.authoring.session(f.body).is_none());
    Ok(())
}

#[test]
fn a_duplicated_function_owns_its_ports_locals_and_body() -> Outcome {
    let mut f = fixture()?;
    let local = variable(
        &mut f.authoring,
        Scope::Local(f.function),
        DataType::Integer,
        "step",
    )?;
    place(&mut f.authoring, f.body, Kind::Get(local))?;
    place(&mut f.authoring, f.body, Kind::Get(f.score))?;
    let copy = f.authoring.duplicate_graph(f.body)?;
    assert_eq!(f.authoring.name(copy), Some("AddScore_copy"));
    let symbols = f.authoring.symbols();
    let owner = symbols
        .function_of(copy)
        .ok_or(StructureError::MissingSymbol)?;
    assert_ne!(owner.id, f.function);
    assert_ne!(owner.inputs.first().map(|port| port.id), Some(f.delta));
    let copied = symbols
        .locals(owner.id)
        .next()
        .ok_or(StructureError::MissingSymbol)?;
    let kinds: Vec<Kind> = match f.authoring.session(copy) {
        Some(session) => session.graph().nodes().map(|node| node.kind()).collect(),
        None => Vec::new(),
    };
    assert_eq!(
        kinds,
        [
            Kind::Entry(owner.id),
            Kind::Get(copied.id),
            Kind::Get(f.score)
        ]
    );
    assert!(
        f.authoring
            .diagnostics()
            .iter()
            .all(|found| found.graph != copy || found.code == Code::MissingReturn)
    );
    Ok(())
}

#[test]
fn references_are_found_by_identity_across_graphs() -> Outcome {
    let mut f = fixture()?;
    let read = place(&mut f.authoring, MAIN, Kind::Get(f.score))?;
    let write = place(&mut f.authoring, f.body, Kind::Set(f.score))?;
    run(
        &mut f.authoring,
        Refactor::RenameVariable {
            id: f.score,
            name: String::from("Points"),
        },
    )?;
    let found = f.authoring.references(f.score);
    let roles: Vec<_> = found
        .iter()
        .map(|reference| (reference.role, reference.graph, reference.node))
        .collect();
    assert_eq!(
        roles,
        [
            (Role::Declaration, None, None),
            (Role::Read, Some(MAIN), Some(read)),
            (Role::Write, Some(f.body), Some(write)),
        ]
    );
    let calls = f.authoring.references(f.function);
    assert!(
        calls
            .iter()
            .any(|reference| reference.role == Role::Call && reference.node == Some(f.call))
    );
    Ok(())
}

#[test]
fn a_local_is_placed_only_inside_its_function() -> Outcome {
    let mut f = fixture()?;
    let local = variable(
        &mut f.authoring,
        Scope::Local(f.function),
        DataType::Integer,
        "step",
    )?;
    let version = f.authoring.version();
    assert_eq!(
        f.authoring.place(MAIN, Kind::Get(local), ORIGIN),
        Err(GraphError::OutOfScope)
    );
    assert_eq!(
        f.authoring.place(MAIN, Kind::Return(f.function), ORIGIN),
        Err(GraphError::OutOfScope)
    );
    assert!(f.authoring.is_at(&version));
    place(&mut f.authoring, f.body, Kind::Get(local))?;
    Ok(())
}

#[test]
fn references_are_pasted_only_into_the_document_that_declares_them() -> Outcome {
    let mut f = fixture()?;
    let session = f.authoring.session(MAIN).ok_or(GraphError::MissingNode)?;
    let fragment = Fragment::capture(session.graph(), &[f.call])?;
    let version = f.authoring.version();
    assert_eq!(
        f.authoring
            .paste(MAIN, DocumentId::new(2), &fragment, ORIGIN),
        Err(GraphError::Unresolved)
    );
    assert!(f.authoring.is_at(&version));
    let pasted = f
        .authoring
        .paste(MAIN, DocumentId::new(1), &fragment, ORIGIN)?;
    assert_eq!(pasted.len(), 1);
    Ok(())
}

#[test]
fn promoting_a_pin_declares_places_and_connects_in_one_step() -> Outcome {
    let mut authoring = document()?;
    let add = place(&mut authoring, MAIN, Kind::AddInteger)?;
    let before = authoring.version();
    let input = authoring
        .session(MAIN)
        .and_then(|session| session.graph().node(add))
        .and_then(|node| {
            let data = node.inputs().iter().find(|spec| spec.ty.data().is_some());
            data.map(|spec| spec.pin)
        })
        .ok_or(GraphError::InvalidPin)?;
    let endpoint = Endpoint {
        node: add,
        pin: input,
    };
    let plan = authoring.plan(&Refactor::Promote {
        graph: MAIN,
        endpoint,
        output: false,
    })?;
    let outcome = authoring.commit(plan)?;
    let id = outcome.symbol.ok_or(StructureError::MissingSymbol)?;
    let placed = outcome.node.ok_or(GraphError::MissingNode)?;
    let node = authoring
        .session(MAIN)
        .and_then(|session| session.graph().node(add))
        .ok_or(GraphError::MissingNode)?;
    assert_eq!(
        node.incoming_from(input),
        Some(Endpoint {
            node: placed,
            pin: Pin::Value
        })
    );
    assert_eq!(
        authoring.symbols().variable(id).map(|found| found.ty()),
        Some(DataType::Integer)
    );
    authoring.undo()?;
    assert!(authoring.symbols().is_empty());
    assert_eq!(nodes(&authoring, MAIN), 1);
    assert_eq!(links(&authoring, MAIN), 0);
    let mut after = Version::default();
    authoring.record(&mut after);
    assert_ne!(after, before, "allocated identities stay spent");
    Ok(())
}

#[test]
fn an_integer_needs_an_explicit_conversion_to_reach_a_float() -> Outcome {
    let mut authoring = document()?;
    let literal = place(&mut authoring, MAIN, Kind::Literal(DataType::Integer))?;
    let add = place(&mut authoring, MAIN, Kind::Add)?;
    let input = authoring
        .session(MAIN)
        .and_then(|session| session.graph().node(add))
        .and_then(|node| node.inputs().first().map(|spec| spec.pin))
        .ok_or(GraphError::InvalidPin)?;
    assert_eq!(
        connect(&mut authoring, MAIN, (literal, Pin::Value), (add, input)),
        Err(GraphError::NeedsConversion)
    );
    assert_eq!(links(&authoring, MAIN), 0);
    Ok(())
}

#[test]
fn a_read_only_variable_reports_its_writes() -> Outcome {
    let mut f = fixture()?;
    place(&mut f.authoring, MAIN, Kind::Set(f.score))?;
    run(
        &mut f.authoring,
        Refactor::SetAccess {
            id: f.score,
            access: Access::ReadOnly,
        },
    )?;
    let codes: Vec<Code> = f
        .authoring
        .diagnostics()
        .iter()
        .filter(|found| found.graph == MAIN)
        .map(|found| found.code)
        .collect();
    assert_eq!(codes, [Code::ReadOnlyWrite, Code::UnconnectedValue]);
    Ok(())
}

#[test]
fn an_incomplete_function_is_diagnosed_until_it_is_completed() -> Outcome {
    let mut f = fixture()?;
    let codes = |authoring: &Authoring| -> Vec<Code> {
        authoring
            .diagnostics()
            .iter()
            .map(|found| found.code)
            .collect()
    };
    assert_eq!(codes(&f.authoring), [Code::MissingReturn]);
    let result = place(&mut f.authoring, f.body, Kind::Return(f.function))?;
    assert_eq!(
        codes(&f.authoring),
        [
            Code::UnconnectedResult,
            Code::FallThrough,
            Code::IsolatedReturn
        ]
    );
    let entry = f
        .authoring
        .session(f.body)
        .and_then(|session| session.graph().nodes().next().map(|node| node.id()))
        .ok_or(GraphError::MissingNode)?;
    connect(
        &mut f.authoring,
        f.body,
        (entry, Pin::Port(f.delta)),
        (result, Pin::Port(f.total)),
    )?;
    // A connected result is not enough: execution must reach the Return.
    assert_eq!(
        codes(&f.authoring),
        [Code::FallThrough, Code::IsolatedReturn]
    );
    connect(
        &mut f.authoring,
        f.body,
        (entry, Pin::Next),
        (result, Pin::Enter),
    )?;
    assert!(codes(&f.authoring).is_empty());
    Ok(())
}

#[test]
fn a_cycle_of_calls_is_a_warning() -> Outcome {
    let mut f = fixture()?;
    place(&mut f.authoring, f.body, Kind::Call(f.function))?;
    assert!(
        f.authoring
            .diagnostics()
            .iter()
            .any(|found| found.code == Code::RecursiveCall && found.graph == f.body)
    );
    Ok(())
}

#[test]
fn graphs_without_declarations_have_no_findings() -> Outcome {
    let mut authoring = document()?;
    for kind in Kind::ALL {
        place(&mut authoring, MAIN, kind)?;
    }
    assert!(authoring.diagnostics().is_empty());
    Ok(())
}

#[test]
fn one_history_orders_edits_from_different_graphs() -> Outcome {
    let mut f = fixture()?;
    let start = f.authoring.version();
    place(&mut f.authoring, f.body, Kind::Get(f.score))?;
    run(
        &mut f.authoring,
        Refactor::RenameVariable {
            id: f.score,
            name: String::from("Points"),
        },
    )?;
    place(&mut f.authoring, MAIN, Kind::Get(f.score))?;
    f.authoring.undo()?;
    f.authoring.undo()?;
    let name = f.authoring.symbols().variable(f.score);
    assert_eq!(name.map(|found| &*found.name), Some("Score"));
    f.authoring.undo()?;
    assert_eq!(nodes(&f.authoring, f.body), 1);
    assert!(!f.authoring.is_at(&start), "node identities stay spent");
    f.authoring.redo()?;
    f.authoring.redo()?;
    f.authoring.redo()?;
    let name = f.authoring.symbols().variable(f.score);
    assert_eq!(name.map(|found| &*found.name), Some("Points"));
    Ok(())
}

#[test]
fn only_a_change_of_meaning_changes_what_a_build_was_made_from() -> Outcome {
    let mut authoring = document()?;
    let node = place(&mut authoring, MAIN, Kind::Literal(DataType::Integer))?;
    let built = authoring.build_identity();
    let revision = |authoring: &Authoring| {
        authoring
            .session(MAIN)
            .map(|session| session.revision())
            .ok_or(StructureError::MissingSymbol)
    };

    // How it is shown and debugged: position, title, breakpoint.
    let at = revision(&authoring)?;
    authoring
        .edit(MAIN)
        .move_nodes(at, vec![(node, Position::new(40, 8))])?;
    let at = revision(&authoring)?;
    let title = Edit::Rename(node, String::from("Health"));
    authoring.edit(MAIN).apply(at, title)?;
    let at = revision(&authoring)?;
    let watched = Properties {
        breakpoint: true,
        ..Properties::default()
    };
    authoring
        .edit(MAIN)
        .apply(at, Edit::Properties(node, watched))?;
    assert_eq!(authoring.build_identity(), built);
    for _ in 0..3 {
        authoring.undo()?;
    }
    assert_eq!(authoring.build_identity(), built);

    // What it means: a value, and undoing it is a change too.
    let at = revision(&authoring)?;
    let value = Edit::Literal(node, Literal::Integer(7));
    authoring.edit(MAIN).apply(at, value)?;
    let changed = authoring.build_identity();
    assert_ne!(changed, built);
    authoring.undo()?;
    assert_ne!(authoring.build_identity(), changed);
    assert_ne!(authoring.build_identity(), built);

    // Another opening of the same bytes is another document to a build.
    let data = authoring.snapshot()?;
    let Ok(reopened) = Authoring::restore(&data) else {
        return Err(StructureError::MissingSymbol);
    };
    let (other, _) = reopened.build_identity();
    assert_ne!(other, authoring.build_identity().0);
    Ok(())
}
