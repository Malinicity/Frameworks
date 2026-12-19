//! Demonstration content offered at startup and from the File menu: a class
//! that loses health, and says when none is left.

use visual::authoring::{Authoring, PortDraft, Refactor, StructureError};
use visual::document::GraphId;
use visual::graph::{
    DataType, Edit, Endpoint, Float, FrameRect, GraphError, Kind, Literal, NodeId, Pin, Position,
    Relation, Revision, Session, SymbolId,
};
use visual::semantic::Scope;

/// Change the empty document `authoring` into the demonstration.
pub(super) fn fill(authoring: &mut Authoring) -> Result<(), GraphError> {
    let class = declare(authoring, &Refactor::CreateClass)?;
    let name = String::from("PlayerHealth");
    commit(authoring, &Refactor::Rename { id: class, name })?;
    let scope = Scope::Class(class);
    let ty = DataType::Float;
    let health = declare(authoring, &Refactor::CreateVariable { scope, ty })?;
    let name = String::from("health");
    commit(authoring, &Refactor::RenameVariable { id: health, name })?;
    let value = Float::new(100.0).map(Literal::Float);
    let value = value.ok_or(GraphError::Capacity)?;
    commit(authoring, &Refactor::SetDefault { id: health, value })?;
    let owner = Some(class);
    let died = declare(authoring, &Refactor::CreateSignal { owner })?;
    let name = String::from("died");
    commit(authoring, &Refactor::Rename { id: died, name })?;
    let (function, body) = commit(authoring, &Refactor::CreateFunction)?;
    let function = function.ok_or(GraphError::MissingNode)?;
    let body = body.ok_or(GraphError::MissingNode)?;
    authoring
        .rename_graph(body, "take_damage")
        .map_err(refusal)?;
    let amount = PortDraft {
        id: None,
        name: String::from("amount"),
        default: Literal::default_of(DataType::Float),
    };
    let signature = Refactor::SetSignature {
        id: function,
        inputs: Vec::from([amount]),
        outputs: Vec::new(),
    };
    commit(authoring, &signature)?;
    let id = function;
    commit(authoring, &Refactor::SetOwner { id, owner })?;
    authoring
        .delete_graph(GraphId::default())
        .map_err(refusal)?;
    draw(authoring, body, function, health, died)
}

fn refusal(error: StructureError) -> GraphError {
    match error {
        StructureError::Graph(error) => error,
        _ => GraphError::Capacity,
    }
}

fn revision(authoring: &Authoring, graph: GraphId) -> Result<Revision, GraphError> {
    let session = authoring.session(graph).ok_or(GraphError::StaleRevision)?;
    Ok(session.revision())
}

fn apply(
    authoring: &mut Authoring,
    graph: GraphId,
    edit: Edit,
) -> Result<Option<NodeId>, GraphError> {
    let revision = revision(authoring, graph)?;
    authoring.edit(graph).apply(revision, edit)
}

fn commit(
    authoring: &mut Authoring,
    refactor: &Refactor,
) -> Result<(Option<SymbolId>, Option<GraphId>), GraphError> {
    let plan = authoring.plan(refactor).map_err(refusal)?;
    let outcome = authoring.commit(plan).map_err(refusal)?;
    Ok((outcome.symbol, outcome.graph))
}

fn declare(authoring: &mut Authoring, refactor: &Refactor) -> Result<SymbolId, GraphError> {
    commit(authoring, refactor)?
        .0
        .ok_or(GraphError::MissingNode)
}

fn draw(
    authoring: &mut Authoring,
    graph: GraphId,
    function: SymbolId,
    health: SymbolId,
    died: SymbolId,
) -> Result<(), GraphError> {
    let declared = authoring.symbols().function(function);
    let amount = declared.and_then(|declared| declared.inputs.first());
    let amount = Pin::Port(amount.ok_or(GraphError::InvalidPin)?.id);
    let nodes = authoring.session(graph).map(Session::graph);
    let entry = nodes.and_then(|graph| graph.nodes().next());
    let entry = entry.ok_or(GraphError::MissingNode)?.id();
    let mut add = |kind: Kind, x: i32, y: i32| -> Result<NodeId, GraphError> {
        let placed = authoring.place(graph, kind, Position::new(x, y))?;
        placed.ok_or(GraphError::MissingNode)
    };
    let read = add(Kind::Get(health), 62, 265)?;
    let subtract = add(Kind::Subtract, 268, 190)?;
    let write = add(Kind::Set(health), 493, 112)?;
    let compare = add(
        Kind::Relate(Relation::LessOrEqual, DataType::Float),
        493,
        276,
    )?;
    let branch = add(Kind::Branch, 719, 112)?;
    let emit = add(Kind::Emit(died), 934, 112)?;
    apply(authoring, graph, Edit::Move(entry, Position::new(34, 115)))?;
    for (a, ap, b, bp) in [
        (entry, Pin::Next, write, Pin::Enter),
        (read, Pin::Value, subtract, Pin::Left),
        (entry, amount, subtract, Pin::Right),
        (subtract, Pin::Result, write, Pin::Value),
        (subtract, Pin::Result, compare, Pin::Left),
        (write, Pin::Next, branch, Pin::Enter),
        (compare, Pin::Result, branch, Pin::Condition),
        (branch, Pin::True, emit, Pin::Enter),
    ] {
        let end = |node, pin| Endpoint { node, pin };
        apply(authoring, graph, Edit::Connect(end(a, ap), end(b, bp)))?;
    }
    let around = FrameRect::new(Position::new(15, 62), 1135, 365)?;
    let revision = revision(authoring, graph)?;
    let title = "Update player health when damage is received";
    let framed = [entry, read, subtract, write, compare, branch, emit];
    let edit = authoring.edit(graph);
    edit.add_frame(revision, title, around, &framed)?;
    Ok(())
}
