//! Variables and functions through the messages the interface sends.

use super::{Act, NewSymbol, PortEdit};
use crate::studio::files::{Action, Dialog, GraphCommand};
use crate::studio::{DockTab, Message, Studio};
use visual::authoring::Code;
use visual::graph::{DataType, Edit, Endpoint, GraphError, Kind, Literal, NodeId, Pin, SymbolId};
use visual::semantic::Access;

type Outcome = Result<(), GraphError>;

fn send(studio: &mut Studio, message: Message) {
    drop(studio.update(message));
}

fn act(studio: &mut Studio, act: Act) {
    send(studio, Message::Declare(act));
}

fn file(studio: &mut Studio, action: Action) {
    send(studio, Message::File(action));
}

/// An untitled document in front, with one empty event graph.
fn studio() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.shown(""));
    studio.follow_declarations();
    Ok(studio)
}

fn selected(studio: &Studio) -> Result<SymbolId, GraphError> {
    studio.declarations.selected().ok_or(GraphError::Unresolved)
}

fn add(studio: &mut Studio, kind: Kind) -> Result<NodeId, GraphError> {
    send(studio, Message::Add(kind));
    studio.selected().ok_or(GraphError::MissingNode)
}

fn links(studio: &Studio) -> usize {
    studio.session().graph().edges().count()
}

fn connect(studio: &mut Studio, from: (NodeId, Pin), to: (NodeId, Pin)) {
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
    let (tab, revision) = (studio.workspace.active, studio.session().revision());
    send(studio, Message::Commit(tab, revision, edit));
}

fn rename(studio: &mut Studio, name: &str) {
    act(studio, Act::Name(String::from(name)));
    act(studio, Act::CommitName);
}

/// `AddScore(value: i64)` called from the event graph with a literal wired in.
struct Called {
    studio: Studio,
    function: SymbolId,
}

fn called() -> Result<Called, GraphError> {
    let mut studio = studio()?;
    let main = studio.workspace.active;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let function = selected(&studio)?;
    rename(&mut studio, "AddScore");
    act(&mut studio, Act::Port(false, PortEdit::Add));
    act(&mut studio, Act::ApplySignature);
    send(&mut studio, Message::OpenGraph(main));
    let literal = add(&mut studio, Kind::Literal(DataType::Integer))?;
    let call = add(&mut studio, Kind::Call(function))?;
    let port = studio
        .workspace
        .document()
        .and_then(|document| document.authoring().symbols().function(function))
        .and_then(|found| found.inputs.first().map(|port| port.id))
        .ok_or(GraphError::Unresolved)?;
    connect(&mut studio, (literal, Pin::Value), (call, Pin::Port(port)));
    assert_eq!(links(&studio), 1);
    Ok(Called { studio, function })
}

fn retype_parameter(studio: &mut Studio, function: SymbolId) {
    act(studio, Act::Select(function));
    act(studio, Act::Port(false, PortEdit::Type(0, DataType::Text)));
    act(studio, Act::ApplySignature);
}

#[test]
fn a_variable_is_created_named_typed_and_given_a_default() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let id = selected(&studio)?;
    rename(&mut studio, "Score");
    act(&mut studio, Act::Value(String::from("42")));
    act(&mut studio, Act::CommitValue);
    act(&mut studio, Act::Access(Access::ReadOnly));
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let variable = document.authoring().symbols().variable(id);
    let found = variable.map(|found| (&*found.name, found.default.clone(), found.access));
    assert_eq!(
        found,
        Some(("Score", Literal::Integer(42), Access::ReadOnly))
    );
    assert!(document.is_dirty());
    Ok(())
}

#[test]
fn an_invalid_name_is_explained_and_changes_nothing() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let id = selected(&studio)?;
    rename(&mut studio, "2 fast");
    assert!(studio.declarations.error.is_some());
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let variable = document.authoring().symbols().variable(id);
    assert_eq!(variable.map(|found| &*found.name), Some("constant"));
    Ok(())
}

#[test]
fn a_value_that_does_not_parse_as_the_declared_type_is_refused() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let id = selected(&studio)?;
    act(&mut studio, Act::Value(String::from("forty")));
    act(&mut studio, Act::CommitValue);
    assert!(studio.declarations.error.is_some());
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let variable = document.authoring().symbols().variable(id);
    assert_eq!(
        variable.map(|found| found.default.clone()),
        Some(Literal::Integer(0))
    );
    Ok(())
}

#[test]
fn a_new_function_opens_its_body_with_an_entry() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let function = selected(&studio)?;
    let kinds: Vec<Kind> = studio.session().graph().nodes().map(|n| n.kind()).collect();
    assert_eq!(kinds, [Kind::Entry(function)]);
    assert_eq!(studio.workspace.label(studio.workspace.active), "function");
    Ok(())
}

#[test]
fn a_change_that_cuts_connections_waits_for_a_decision() -> Outcome {
    let mut fixture = called()?;
    let studio = &mut fixture.studio;
    retype_parameter(studio, fixture.function);
    assert!(matches!(studio.files.dialog, Some(Dialog::Impact { .. })));
    assert_eq!(links(studio), 1);

    // Enter has no default on this decision.
    file(studio, Action::Default);
    assert!(matches!(studio.files.dialog, Some(Dialog::Impact { .. })));
    assert_eq!(links(studio), 1);

    file(studio, Action::Cancel);
    assert!(studio.files.dialog.is_none());
    assert_eq!(links(studio), 1);

    retype_parameter(studio, fixture.function);
    file(studio, Action::Confirm);
    assert!(studio.files.dialog.is_none());
    assert_eq!(links(studio), 0);

    send(studio, Message::Undo);
    assert_eq!(links(studio), 1);
    send(studio, Message::Redo);
    assert_eq!(links(studio), 0);
    Ok(())
}

/// Committing the plan has no task of its own, so the one unit of work the
/// confirmation returns is the operation that focuses the canvas again.
#[test]
fn confirming_the_decision_gives_the_focus_back() -> Outcome {
    let mut fixture = called()?;
    let studio = &mut fixture.studio;
    retype_parameter(studio, fixture.function);
    let waiting = studio.update(Message::File(Action::Default));
    assert!(matches!(studio.files.dialog, Some(Dialog::Impact { .. })));
    assert_eq!(waiting.units(), 0);

    let confirmed = studio.update(Message::File(Action::Confirm));
    assert!(studio.files.dialog.is_none());
    assert_eq!(links(studio), 0);
    assert_eq!(confirmed.units(), 1);
    Ok(())
}

#[test]
fn nothing_behind_the_decision_can_change_the_document() -> Outcome {
    let mut fixture = called()?;
    let studio = &mut fixture.studio;
    retype_parameter(studio, fixture.function);
    let nodes = studio.session().graph().nodes().count();
    send(studio, Message::Add(Kind::Health));
    act(studio, Act::Create(NewSymbol::Member));
    send(studio, Message::Undo);
    assert_eq!(studio.session().graph().nodes().count(), nodes);
    assert_eq!(links(studio), 1);
    Ok(())
}

#[test]
fn deleting_the_body_of_a_function_asks_as_a_deletion_of_the_function() -> Outcome {
    let mut fixture = called()?;
    let studio = &mut fixture.studio;
    act(studio, Act::OpenBody(fixture.function));
    assert_eq!(studio.workspace.label(studio.workspace.active), "AddScore");
    file(studio, Action::Graph(GraphCommand::Delete(None)));
    assert!(matches!(studio.files.dialog, Some(Dialog::Impact { .. })));
    file(studio, Action::Confirm);
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    assert!(document.authoring().symbols().functions.is_empty());
    assert_eq!(document.graphs().count(), 1);
    assert_eq!(studio.declarations.selected(), None);
    assert_eq!(links(studio), 0);

    send(studio, Message::Undo);
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    assert_eq!(document.graphs().count(), 2);
    Ok(())
}

#[test]
fn references_lead_to_the_node_in_its_graph() -> Outcome {
    let mut fixture = called()?;
    let studio = &mut fixture.studio;
    act(studio, Act::References(fixture.function));
    assert_eq!(studio.dock, DockTab::References);
    let references = studio.declarations.references().to_vec();
    assert_eq!(references.len(), 3);
    let entry = references
        .iter()
        .find(|reference| reference.role == visual::authoring::Role::Entry)
        .ok_or(GraphError::MissingNode)?;
    let graph = entry.graph.ok_or(GraphError::MissingNode)?;
    act(studio, Act::Goto(graph, entry.node));
    assert_eq!(studio.workspace.active.graph(), graph);
    assert_eq!(studio.selected(), entry.node);
    assert_eq!(studio.declarations.selected(), Some(fixture.function));
    Ok(())
}

#[test]
fn go_to_definition_selects_the_function_behind_a_call() -> Outcome {
    let mut fixture = called()?;
    let studio = &mut fixture.studio;
    let call = studio
        .session()
        .graph()
        .nodes()
        .find(|node| matches!(node.kind(), Kind::Call(_)))
        .map(|node| node.id());
    send(studio, Message::Select(call));
    assert_eq!(studio.declarations.selected(), None);
    act(studio, Act::Definition);
    assert_eq!(studio.declarations.selected(), Some(fixture.function));
    Ok(())
}

#[test]
fn diagnostics_follow_every_change_and_clear_when_fixed() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    // The new function's graph is in front, and is then code of the class.
    act(&mut studio, Act::Create(NewSymbol::Function));
    act(&mut studio, Act::Owner(Some(class)));
    act(&mut studio, Act::Create(NewSymbol::ClassMember(class)));
    let id = selected(&studio)?;
    act(&mut studio, Act::Access(Access::ReadWrite));
    assert!(studio.declarations.findings().is_empty());
    let entry = studio.session().graph().nodes();
    let entry = { entry }
        .find(|node| matches!(node.kind(), Kind::Entry(_)))
        .map(|node| node.id())
        .ok_or(GraphError::MissingNode)?;
    let set = add(&mut studio, Kind::Set(id))?;
    connect(&mut studio, (entry, Pin::Next), (set, Pin::Enter));
    assert_eq!(studio.declarations.findings().len(), 1);
    let literal = add(&mut studio, Kind::Literal(DataType::Integer))?;
    connect(&mut studio, (literal, Pin::Value), (set, Pin::Value));
    assert!(studio.declarations.findings().is_empty());
    send(&mut studio, Message::Undo);
    assert_eq!(studio.declarations.findings().len(), 1);
    Ok(())
}

#[test]
fn promoting_an_input_declares_a_variable_and_selects_it() -> Outcome {
    let mut studio = studio()?;
    let node = add(&mut studio, Kind::ToFloat)?;
    let input = studio
        .session()
        .graph()
        .node(node)
        .and_then(|node| node.inputs().first().map(|spec| spec.pin))
        .ok_or(GraphError::InvalidPin)?;
    let endpoint = Endpoint { node, pin: input };
    act(&mut studio, Act::Promote(endpoint, false));
    let id = selected(&studio)?;
    assert_eq!(links(&studio), 1);
    assert!(
        studio
            .session()
            .graph()
            .nodes()
            .any(|node| node.kind() == Kind::Get(id))
    );
    send(&mut studio, Message::Undo);
    assert_eq!(links(&studio), 0);
    assert_eq!(studio.declarations.selected(), None);
    Ok(())
}

#[test]
fn a_literal_is_edited_from_the_inspector_as_one_history_step() -> Outcome {
    let mut studio = studio()?;
    let node = add(&mut studio, Kind::Literal(DataType::Integer))?;
    act(&mut studio, Act::NodeValue(String::from("7")));
    act(&mut studio, Act::CommitNodeValue);
    let value = |studio: &Studio| {
        let found = studio.session().graph().node(node);
        found.and_then(|node| node.literal().cloned())
    };
    assert_eq!(value(&studio), Some(Literal::Integer(7)));
    act(&mut studio, Act::NodeValue(String::from("seven")));
    act(&mut studio, Act::CommitNodeValue);
    assert_eq!(value(&studio), Some(Literal::Integer(7)));
    assert!(studio.declarations.error.is_some());
    send(&mut studio, Message::Undo);
    assert_eq!(value(&studio), Some(Literal::Integer(0)));
    Ok(())
}

#[test]
fn a_return_added_to_a_body_covers_neither_the_entry_nor_another_return() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let function = selected(&studio)?;
    for _ in 0..12 {
        act(&mut studio, Act::Port(true, PortEdit::Add));
    }
    act(&mut studio, Act::ApplySignature);
    let mut before: Vec<_> = studio.session().graph().nodes().map(placed).collect();
    assert_eq!(before.len(), 1, "a new body holds its entry");
    for _ in 0..3 {
        let id = add(&mut studio, Kind::Return(function))?;
        let graph = studio.session().graph();
        let node = graph.node(id).ok_or(GraphError::MissingNode)?;
        let added = placed(node);
        for (other, bounds) in &before {
            assert!(!added.1.intersects(bounds), "{id:?} covers {other:?}");
            let kept = graph.node(*other).map(placed);
            assert_eq!(kept, Some((*other, *bounds)), "nothing else moved");
        }
        before.push(added);
    }
    send(&mut studio, Message::Undo);
    assert_eq!(studio.session().graph().nodes().count(), 3);
    Ok(())
}

fn placed(node: &visual::graph::Node) -> (NodeId, iced::Rectangle) {
    (node.id(), crate::graph::node_bounds(node))
}

mod carry;
mod constants;
mod deletion;
mod deprecation;
mod drafts;
mod interfaces;
mod natives;
mod nominal;
mod purity;
mod refresh;

/// A member that refers to an instance of a class and has no value yet.
fn reference(studio: &mut Studio) -> Result<(SymbolId, SymbolId), GraphError> {
    act(studio, Act::Create(NewSymbol::Class));
    let class = selected(studio)?;
    act(studio, Act::Create(NewSymbol::Member));
    let member = selected(studio)?;
    act(studio, Act::Retype(DataType::Object(class)));
    Ok((class, member))
}

fn default_of(studio: &Studio, id: SymbolId) -> Option<Literal> {
    let symbols = studio.workspace.document()?.authoring().symbols();
    Some(symbols.variable(id)?.default.clone())
}

#[test]
fn a_reference_can_be_given_null_as_its_default() -> Outcome {
    let mut studio = studio()?;
    let (class, member) = reference(&mut studio)?;
    assert_eq!(
        default_of(&studio, member),
        Some(Literal::Absent(DataType::Object(class)))
    );
    act(&mut studio, Act::Null);
    assert_eq!(default_of(&studio, member), Some(Literal::Null(class)));
    assert!(studio.declarations.error.is_none());
    Ok(())
}

#[test]
fn null_is_not_offered_to_a_variable_that_is_not_a_reference() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let member = selected(&studio)?;
    let before = default_of(&studio, member);
    act(&mut studio, Act::Null);
    assert_eq!(default_of(&studio, member), before);
    Ok(())
}

#[test]
fn a_member_without_a_value_leads_to_its_declaration() -> Outcome {
    let mut studio = studio()?;
    let (class, member) = reference(&mut studio)?;
    act(&mut studio, Act::Select(class));
    let findings = studio.declarations.findings();
    let missing = findings.iter().find(|f| f.code == Code::MissingValue);
    let target = missing.map(|finding| studio.finding_target(finding));
    act(&mut studio, target.ok_or(GraphError::Unresolved)?);
    assert_eq!(selected(&studio)?, member);
    Ok(())
}
