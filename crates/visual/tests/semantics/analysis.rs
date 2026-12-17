//! Static findings about execution paths and about declarations, and finding
//! the uses of a declaration.

use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::{CaseDraft, Code, Extraction, Refactor, Role};
use visual::document::GraphId;
use visual::graph::{DataType, Kind, Literal, NodeId, Pin, SymbolId};
use visual::semantic::Scope;

/// A function with one Boolean result and its entry node.
pub(crate) struct Body {
    pub fixture: Fixture,
    pub function: SymbolId,
    pub graph: GraphId,
    pub entry: NodeId,
    pub result: SymbolId,
}

pub(crate) fn body() -> Made<Body> {
    let mut fixture = Fixture::new()?;
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (function, graph) = outcome.symbol.zip(outcome.graph).ok_or("no function")?;
    fixture.plan_commit(&Refactor::SetSignature {
        id: function,
        inputs: Vec::new(),
        outputs: Vec::from([field("ok", Literal::Boolean(false))]),
    })?;
    let declared = fixture.authoring.symbols().function(function);
    let result = declared.and_then(|f| f.outputs.first()).map(|p| p.id);
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let entry = session.graph().nodes().next().map(|node| node.id());
    Ok(Body {
        function,
        graph,
        entry: entry.ok_or("no entry")?,
        result: result.ok_or("no result")?,
        fixture,
    })
}

impl Body {
    pub fn place(&mut self, kind: Kind) -> Made<NodeId> {
        self.fixture.place_in(self.graph, kind, 300)
    }

    pub fn wire(&mut self, from: (NodeId, Pin), to: (NodeId, Pin)) -> Outcome {
        self.fixture.connect_in(self.graph, from, to)
    }

    /// A Return that hands back a constant, reached from `from`.
    pub fn returns(&mut self, from: (NodeId, Pin)) -> Made<NodeId> {
        let node = self.place(Kind::Return(self.function))?;
        let value = self.place(Kind::Literal(DataType::Boolean))?;
        self.wire((value, Pin::Value), (node, Pin::Port(self.result)))?;
        self.wire(from, (node, Pin::Enter))?;
        Ok(node)
    }

    pub fn codes(&self) -> Vec<Code> {
        let found = self.fixture.authoring.diagnostics();
        found.iter().map(|finding| finding.code).collect()
    }
}

#[test]
fn a_disconnected_return_is_not_valid() -> Outcome {
    let mut body = body()?;
    let node = body.place(Kind::Return(body.function))?;
    assert!(body.codes().contains(&Code::IsolatedReturn));
    let found = body.fixture.authoring.diagnostics();
    let isolated = found.iter().find(|f| f.code == Code::IsolatedReturn);
    assert_eq!(isolated.and_then(|f| f.node), Some(node));
    Ok(())
}

#[test]
fn both_paths_returning_is_clean() -> Outcome {
    let mut body = body()?;
    let branch = body.place(Kind::Branch)?;
    let condition = body.place(Kind::Literal(DataType::Boolean))?;
    body.wire((condition, Pin::Value), (branch, Pin::Condition))?;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    body.returns((branch, Pin::True))?;
    body.returns((branch, Pin::False))?;
    assert_eq!(body.codes(), []);
    Ok(())
}

#[test]
fn one_path_that_does_not_return_is_reported_at_its_pin() -> Outcome {
    let mut body = body()?;
    let branch = body.place(Kind::Branch)?;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    body.returns((branch, Pin::True))?;
    let found = body.fixture.authoring.diagnostics();
    let open: Vec<_> = found
        .iter()
        .filter(|finding| finding.code == Code::FallThrough)
        .map(|finding| (finding.node, finding.pin))
        .collect();
    assert_eq!(open, [(Some(branch), Some(Pin::False))]);
    Ok(())
}

#[test]
fn two_branches_joined_before_the_return_are_clean() -> Outcome {
    let mut body = body()?;
    let branch = body.place(Kind::Branch)?;
    let join = body.place(Kind::Merge)?;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    body.wire((branch, Pin::True), (join, Pin::Left))?;
    body.wire((branch, Pin::False), (join, Pin::Right))?;
    body.returns((join, Pin::Next))?;
    assert!(!body.codes().contains(&Code::FallThrough));
    assert!(!body.codes().contains(&Code::UnreachableNode));
    Ok(())
}

#[test]
fn a_node_execution_never_reaches_is_a_warning() -> Outcome {
    let mut body = body()?;
    body.returns((body.entry, Pin::Next))?;
    body.place(Kind::Branch)?;
    assert_eq!(body.codes(), [Code::UnreachableNode]);
    Ok(())
}

/// A local enumeration without a default, written on one or both sides of a
/// branch and read after they join.
fn local_after_join(both: bool) -> Made<Vec<Code>> {
    let mut body = body()?;
    let kind = body.fixture.declare(&Refactor::CreateEnumeration)?;
    body.fixture.plan_commit(&Refactor::SetCases {
        id: kind,
        cases: Vec::from([CaseDraft {
            id: None,
            name: "only".into(),
        }]),
    })?;
    let local = body.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Local(body.function),
        ty: DataType::Enum(kind),
    })?;
    let branch = body.place(Kind::Branch)?;
    let join = body.place(Kind::Merge)?;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    let value = body.place(Kind::Literal(DataType::Enum(kind)))?;
    let write = body.place(Kind::Set(local))?;
    body.wire((value, Pin::Value), (write, Pin::Value))?;
    body.wire((branch, Pin::True), (write, Pin::Enter))?;
    body.wire((write, Pin::Next), (join, Pin::Left))?;
    if both {
        let other = body.place(Kind::Set(local))?;
        body.wire((value, Pin::Value), (other, Pin::Value))?;
        body.wire((branch, Pin::False), (other, Pin::Enter))?;
        body.wire((other, Pin::Next), (join, Pin::Right))?;
    } else {
        body.wire((branch, Pin::False), (join, Pin::Right))?;
    }
    let switch = body.place(Kind::Switch(kind))?;
    let read = body.place(Kind::Get(local))?;
    body.wire((read, Pin::Value), (switch, Pin::Value))?;
    body.wire((join, Pin::Next), (switch, Pin::Enter))?;
    Ok(body.codes())
}

#[test]
fn a_local_assigned_on_one_path_is_not_assigned_after_the_join() -> Outcome {
    assert!(local_after_join(false)?.contains(&Code::UnassignedLocal));
    Ok(())
}

#[test]
fn a_local_assigned_on_both_paths_is_assigned_after_the_join() -> Outcome {
    assert!(!local_after_join(true)?.contains(&Code::UnassignedLocal));
    Ok(())
}

#[test]
fn a_local_with_a_default_needs_no_assignment() -> Outcome {
    let mut body = body()?;
    let local = body.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Local(body.function),
        ty: DataType::Boolean,
    })?;
    let node = body.place(Kind::Return(body.function))?;
    let read = body.place(Kind::Get(local))?;
    body.wire((read, Pin::Value), (node, Pin::Port(body.result)))?;
    body.wire((body.entry, Pin::Next), (node, Pin::Enter))?;
    assert_eq!(body.codes(), []);
    Ok(())
}

#[test]
fn a_result_read_on_a_path_where_the_call_has_not_run() -> Outcome {
    let mut body = body()?;
    let call = body.place(Kind::Call(body.function))?;
    let branch = body.place(Kind::Branch)?;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    body.wire((branch, Pin::True), (call, Pin::Enter))?;
    body.returns((call, Pin::Next))?;
    let early = body.place(Kind::Return(body.function))?;
    body.wire((branch, Pin::False), (early, Pin::Enter))?;
    body.wire(
        (call, Pin::Port(body.result)),
        (early, Pin::Port(body.result)),
    )?;
    let found = body.fixture.authoring.diagnostics();
    let unavailable = found.iter().find(|f| f.code == Code::UnavailableValue);
    assert_eq!(unavailable.and_then(|f| f.node), Some(early));
    Ok(())
}

#[test]
fn a_result_read_after_the_call_is_available() -> Outcome {
    let mut body = body()?;
    let call = body.place(Kind::Call(body.function))?;
    body.wire((body.entry, Pin::Next), (call, Pin::Enter))?;
    let end = body.place(Kind::Return(body.function))?;
    body.wire((call, Pin::Next), (end, Pin::Enter))?;
    body.wire(
        (call, Pin::Port(body.result)),
        (end, Pin::Port(body.result)),
    )?;
    // Recursion is allowed; it is reported as a warning and nothing else.
    assert_eq!(body.codes(), [Code::RecursiveCall]);
    Ok(())
}

#[test]
fn a_loop_with_a_way_out_is_clean_and_one_without_is_not() -> Outcome {
    let mut body = body()?;
    let join = body.place(Kind::Merge)?;
    let branch = body.place(Kind::Branch)?;
    body.wire((body.entry, Pin::Next), (join, Pin::Left))?;
    body.wire((join, Pin::Next), (branch, Pin::Enter))?;
    body.wire((branch, Pin::True), (join, Pin::Right))?;
    body.returns((branch, Pin::False))?;
    assert!(!body.codes().contains(&Code::EndlessLoop));

    let mut closed = self::body()?;
    let join = closed.place(Kind::Merge)?;
    let print = closed.place(Kind::Print)?;
    closed.wire((closed.entry, Pin::Next), (join, Pin::Left))?;
    closed.wire((join, Pin::Next), (print, Pin::Enter))?;
    closed.wire((print, Pin::Next), (join, Pin::Right))?;
    assert!(closed.codes().contains(&Code::EndlessLoop));
    Ok(())
}

#[test]
fn findings_do_not_depend_on_where_nodes_stand() -> Outcome {
    let mut body = body()?;
    let branch = body.place(Kind::Branch)?;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    body.returns((branch, Pin::True))?;
    let before = body.fixture.authoring.diagnostics();
    let session = body.fixture.authoring.session(body.graph);
    let revision = session.ok_or("no body")?.revision();
    let moves = Vec::from([(branch, visual::graph::Position::new(900, -400))]);
    let moved = body.fixture.authoring.edit(body.graph);
    let moved = moved.move_nodes(revision, moves);
    moved.map_err(visual::graph::GraphError::message)?;
    assert_eq!(body.fixture.authoring.diagnostics(), before);
    Ok(())
}

#[test]
fn a_macro_cannot_be_given_a_use_of_itself() -> Outcome {
    let mut fixture = Fixture::new()?;
    let outcome = fixture.plan_commit(&Refactor::CreateMacro)?;
    let (id, graph) = outcome.symbol.zip(outcome.graph).ok_or("no macro")?;
    assert!(fixture.place_in(graph, Kind::Expand(id), 0).is_err());
    let other = fixture.plan_commit(&Refactor::CreateMacro)?;
    let (outer, outer_graph) = other.symbol.zip(other.graph).ok_or("no macro")?;
    fixture.place_in(outer_graph, Kind::Expand(id), 0)?;
    assert!(fixture.place_in(graph, Kind::Expand(outer), 0).is_err());
    Ok(())
}

#[test]
fn a_missing_type_and_an_unavailable_import_are_reported() -> Outcome {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Struct(info),
    })?;
    fixture.plan_commit(&Refactor::Delete(info))?;
    fixture.plan_commit(&Refactor::Import {
        document: visual::document::DocumentId::new(41),
        symbol: SymbolId::new(2),
        name: "Inventory".into(),
    })?;
    let found = fixture.authoring.diagnostics();
    let codes: Vec<_> = found.iter().map(|finding| finding.code).collect();
    assert_eq!(codes, [Code::MissingType, Code::UnavailableImport]);
    Ok(())
}

#[test]
fn a_macro_output_left_unconnected_is_reported() -> Outcome {
    let mut fixture = Fixture::new()?;
    let value = fixture.place(Kind::Literal(DataType::Integer))?;
    let add = fixture.place(Kind::AddInteger)?;
    let to = fixture.place(Kind::ToFloat)?;
    fixture.connect((value, Pin::Value), (add, Pin::Left))?;
    fixture.connect((add, Pin::Result), (to, Pin::Value))?;
    let graph = fixture.main;
    let made = fixture.plan_commit(&Refactor::Extract {
        graph,
        nodes: Vec::from([add]),
        into: Extraction::Macro,
    })?;
    let body = made.graph.ok_or("no body")?;
    assert!(fixture.authoring.diagnostics().is_empty());
    let session = fixture.authoring.session(body).ok_or("no body")?;
    let revision = session.revision();
    let inner = session.graph().nodes().next().map(|node| node.id());
    let inner = inner.ok_or("no node")?;
    let deleted = fixture.authoring.edit(body);
    let deleted = deleted.delete_nodes(revision, &[inner]);
    deleted.map_err(visual::graph::GraphError::message)?;
    let found = fixture.authoring.diagnostics();
    assert!(found.iter().any(|f| f.code == Code::UnconnectedTunnel));
    Ok(())
}

#[test]
fn references_name_every_way_a_structure_is_used() -> Outcome {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    fixture.plan_commit(&Refactor::SetFields {
        id: info,
        fields: Vec::from([field("amount", Literal::Integer(0))]),
    })?;
    let declared = fixture.authoring.symbols().structure(info);
    let amount = declared.and_then(|s| s.fields.first()).map(|f| f.id);
    let amount = amount.ok_or("no field")?;
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Struct(info),
    })?;
    fixture.place(Kind::Make(info))?;
    fixture.place(Kind::Break(info))?;
    fixture.place(Kind::Field(amount))?;
    fixture.place(Kind::With(amount))?;
    let found = fixture.authoring.references(info);
    let roles: Vec<_> = found.iter().map(|reference| reference.role).collect();
    let expected = [
        Role::Declaration,
        Role::Type,
        Role::Construct,
        Role::Destructure,
        Role::Read,
        Role::Write,
    ];
    assert_eq!(roles, expected);
    let field_uses = fixture.authoring.references(amount);
    assert_eq!(field_uses.len(), 3);
    Ok(())
}
