//! Nodes that decide which way execution goes and how many times.

use crate::analysis::{Body, body};
use crate::support::{Fixture, Outcome};
use visual::authoring::{Code, Refactor};
use visual::graph::{
    Builtin, DataType, Edit, Element, Flow, FrameRect, GraphError, Key, Kind, NodeId, OUTPUTS,
    Operation, Operator, Pin, Position,
};

fn at(body: &Body, code: Code) -> Vec<NodeId> {
    let found = body.fixture.authoring.diagnostics();
    let same = found.iter().filter(|finding| finding.code == code);
    same.filter_map(|finding| finding.node).collect()
}

#[test]
fn every_kind_of_flow_and_of_value_is_written_and_read_back() -> Outcome {
    let mut fixture = Fixture::new()?;
    let whole = Element::of(DataType::Integer).ok_or("no element")?;
    let key = Key::of(DataType::Text).ok_or("no key")?;
    let (list, set) = (DataType::List(whole), DataType::Set(key));
    let map = DataType::Map(key, whole);
    let mut kinds: Vec<Kind> = Flow::OFFERED.into_iter().map(Kind::Flow).collect();
    let flows = [
        Flow::Gate(false),
        Flow::Once(true),
        Flow::Multi(*OUTPUTS.end()),
        Flow::Sequence(*OUTPUTS.end()),
        Flow::Match(DataType::Text, *OUTPUTS.end()),
        Flow::Each(list),
        Flow::Each(set),
        Flow::Each(map),
    ];
    kinds.extend(flows.map(Kind::Flow));
    kinds.extend([
        Kind::Compose(Builtin::Vector2),
        Kind::Decompose(Builtin::Transform3D),
        Kind::Operate(Operator::Scale, Builtin::Vector3),
        Kind::Same(DataType::Text),
        Kind::Select(list),
        Kind::Collection(Operation::Items, set),
        Kind::Collection(Operation::Keys, map),
        Kind::Collection(Operation::Values, map),
    ]);
    for kind in &kinds {
        fixture.place(*kind)?;
    }
    let order = fixture.place(Kind::Flow(Flow::Sequence(3)))?;
    let turns = fixture.place(Kind::Flow(Flow::For))?;
    fixture.connect((order, Pin::Slot(2)), (turns, Pin::Enter))?;
    let again = fixture.reopened()?;
    assert_eq!(again, fixture.snapshot()?);
    Ok(())
}

#[test]
fn a_node_has_only_the_outputs_and_types_it_can_have() -> Outcome {
    let mut fixture = Fixture::new()?;
    let refused = [
        Flow::Sequence(1),
        Flow::Sequence(*OUTPUTS.end() + 1),
        Flow::Match(DataType::Boolean, 2),
        Flow::Each(DataType::Integer),
    ];
    for flow in refused {
        assert!(fixture.place(Kind::Flow(flow)).is_err(), "{flow:?}");
    }
    Ok(())
}

#[test]
fn a_path_that_comes_back_does_not_end_the_body() -> Outcome {
    let mut b = body()?;
    let order = b.place(Kind::Flow(Flow::Sequence(2)))?;
    b.wire((b.entry, Pin::Next), (order, Pin::Enter))?;
    let first = b.place(Kind::Print)?;
    b.wire((order, Pin::Slot(0)), (first, Pin::Enter))?;
    let last = b.place(Kind::Print)?;
    b.wire((order, Pin::Slot(1)), (last, Pin::Enter))?;
    b.place(Kind::Return(b.function))?;
    assert_eq!(at(&b, Code::FallThrough), [last]);
    b.returns((last, Pin::Next))?;
    assert_eq!(at(&b, Code::FallThrough), []);
    Ok(())
}

#[test]
fn a_loop_ends_where_it_completes() -> Outcome {
    let mut b = body()?;
    let turns = b.place(Kind::Flow(Flow::For))?;
    b.wire((b.entry, Pin::Next), (turns, Pin::Enter))?;
    let print = b.place(Kind::Print)?;
    b.wire((turns, Pin::Body), (print, Pin::Enter))?;
    b.place(Kind::Return(b.function))?;
    assert_eq!(at(&b, Code::FallThrough), [turns]);
    b.returns((turns, Pin::Completed))?;
    assert_eq!(at(&b, Code::FallThrough), []);
    Ok(())
}

#[test]
fn only_the_inside_of_a_loop_leaves_it_and_nothing_there_begins_it_again() -> Outcome {
    let mut b = body()?;
    let turns = b.place(Kind::Flow(Flow::For))?;
    let order = b.place(Kind::Flow(Flow::Sequence(2)))?;
    b.wire((b.entry, Pin::Next), (order, Pin::Enter))?;
    b.wire((order, Pin::Slot(0)), (turns, Pin::Break))?;
    b.wire((order, Pin::Slot(1)), (turns, Pin::Enter))?;
    assert_eq!(at(&b, Code::OutsideLoop), [turns]);
    assert_eq!(at(&b, Code::Reentry), []);
    let print = b.place(Kind::Print)?;
    b.wire((turns, Pin::Body), (print, Pin::Enter))?;
    b.wire((print, Pin::Next), (turns, Pin::Enter))?;
    assert_eq!(at(&b, Code::Reentry), [turns]);
    b.wire((print, Pin::Next), (turns, Pin::Continue))?;
    assert_eq!(at(&b, Code::Reentry), []);
    Ok(())
}

#[test]
fn an_item_exists_only_while_its_turn_lasts() -> Outcome {
    let mut b = body()?;
    let of = Element::of(DataType::Text).ok_or("no element")?;
    let each = b.place(Kind::Flow(Flow::Each(DataType::List(of))))?;
    b.wire((b.entry, Pin::Next), (each, Pin::Enter))?;
    let print = b.place(Kind::Print)?;
    b.wire((each, Pin::Item), (print, Pin::Message))?;
    b.wire((each, Pin::Body), (print, Pin::Enter))?;
    assert_eq!(at(&b, Code::UnavailableValue), []);
    b.wire((each, Pin::Completed), (print, Pin::Enter))?;
    assert_eq!(at(&b, Code::UnavailableValue), [print]);
    Ok(())
}

#[test]
fn what_a_node_needs_to_work_is_asked_where_it_is_missing() -> Outcome {
    let mut b = body()?;
    let choose = b.place(Kind::Flow(Flow::Match(DataType::Integer, 2)))?;
    b.wire((b.entry, Pin::Next), (choose, Pin::Enter))?;
    assert_eq!(at(&b, Code::UnhandledValue), [choose]);
    let once = b.place(Kind::Flow(Flow::Once(false)))?;
    b.wire((choose, Pin::Fallback), (once, Pin::Enter))?;
    assert_eq!(at(&b, Code::UnhandledValue), []);
    assert_eq!(at(&b, Code::NoInstance), [once]);
    let owner = Some(b.fixture.declare(&Refactor::CreateClass)?);
    let id = b.function;
    b.fixture.plan_commit(&Refactor::SetOwner { id, owner })?;
    assert_eq!(at(&b, Code::NoInstance), []);
    Ok(())
}

#[test]
fn a_node_with_one_more_output_is_still_the_one_its_author_placed() -> Outcome {
    let mut fixture = Fixture::new()?;
    let order = fixture.place(Kind::Flow(Flow::Sequence(2)))?;
    let (first, last) = (fixture.place(Kind::Print)?, fixture.place(Kind::Print)?);
    fixture.connect((order, Pin::Slot(0)), (first, Pin::Enter))?;
    fixture.connect((order, Pin::Slot(1)), (last, Pin::Enter))?;
    let name = Edit::Rename(order, String::from("Opening"));
    fixture.edit(name).map_err(GraphError::message)?;
    let graph = fixture.main;
    let revision = fixture.authoring.session(graph).ok_or("no graph")?;
    let revision = revision.revision();
    let rect = FrameRect::new(Position::new(0, 0), 600, 400).map_err(GraphError::message)?;
    let edit = fixture.authoring.edit(graph);
    let frame = edit
        .add_frame(revision, "Start", rect, &[order])
        .map_err(GraphError::message)?;
    let recast = |node, count| Refactor::ReplaceNode {
        graph,
        node,
        kind: Kind::Flow(Flow::Sequence(count)),
    };
    let made = fixture.plan_commit(&recast(order, 3))?;
    let node = made.node.ok_or("no node")?;
    let body = fixture.authoring.session(graph).ok_or("no graph")?.graph();
    let placed = body.node(node).ok_or("not placed")?;
    assert_eq!(placed.title(), "Opening");
    assert_eq!(placed.outputs().len(), 3);
    assert_eq!(body.edges().count(), 2);
    let held = body.frame(frame).ok_or("no frame")?;
    assert!(held.has_member(node) && !held.has_member(order));
    let fewer = fixture.plan(&recast(node, 2))?;
    assert!(!fewer.impact().is_destructive());
    fixture.commit(fewer)?;
    fixture.undo()?;
    fixture.undo()?;
    let body = fixture.authoring.session(graph).ok_or("no graph")?.graph();
    assert!(body.frame(frame).ok_or("no frame")?.has_member(order));
    assert_eq!(fixture.links(), 2);
    Ok(())
}
