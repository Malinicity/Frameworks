//! Whether a local without a default has been written where it is read, when
//! part of the body has been collapsed.

use crate::analysis::{Body, body};
use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::{CaseDraft, Code, Extraction, Refactor};
use visual::document::GraphId;
use visual::graph::{DataType, Kind, Literal, NodeId, Pin, SymbolId};
use visual::semantic::{Access, Scope};

/// A body with a local that has no default, and a switch that reads it.
struct Reading {
    body: Body,
    kind: SymbolId,
    local: SymbolId,
    read: NodeId,
    switch: NodeId,
}

fn reading() -> Made<Reading> {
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
    let switch = body.place(Kind::Switch(kind))?;
    let read = body.place(Kind::Get(local))?;
    body.wire((read, Pin::Value), (switch, Pin::Value))?;
    Ok(Reading {
        body,
        kind,
        local,
        read,
        switch,
    })
}

impl Reading {
    fn collapse(&mut self, nodes: &[NodeId]) -> Made<NodeId> {
        let made = self.body.fixture.plan_commit(&Refactor::Extract {
            graph: self.body.graph,
            nodes: nodes.to_vec(),
            into: Extraction::Collapse,
        })?;
        made.node.ok_or_else(|| "no collapsed node".into())
    }

    fn unassigned(&self) -> Vec<GraphId> {
        let found = self.body.fixture.authoring.diagnostics();
        let same = found
            .iter()
            .filter(|finding| finding.code == Code::UnassignedLocal);
        same.map(|finding| finding.graph).collect()
    }

    /// A node that holds a value of the local's type.
    fn value(&mut self) -> Made<NodeId> {
        self.body.place(Kind::Literal(DataType::Enum(self.kind)))
    }

    /// Entry, a write of a value to the local, then the switch.
    fn written() -> Made<(Self, NodeId)> {
        let (mut r, write) = Self::unvalued()?;
        let value = r.value()?;
        r.body.wire((value, Pin::Value), (write, Pin::Value))?;
        Ok((r, write))
    }

    /// Entry, a Set of the local with nothing connected to it, then the switch.
    fn unvalued() -> Made<(Self, NodeId)> {
        let mut r = reading()?;
        let write = r.body.place(Kind::Set(r.local))?;
        r.body
            .wire((r.body.entry, Pin::Next), (write, Pin::Enter))?;
        r.body.wire((write, Pin::Next), (r.switch, Pin::Enter))?;
        Ok((r, write))
    }

    /// Entry, a branch that writes the local on one side or on both, a join,
    /// then the switch. Returns the nodes before the switch.
    fn branched(both: bool) -> Made<(Self, Vec<NodeId>)> {
        let mut r = reading()?;
        let value = r.value()?;
        let b = &mut r.body;
        let branch = b.place(Kind::Branch)?;
        let join = b.place(Kind::Merge)?;
        let write = b.place(Kind::Set(r.local))?;
        b.wire((b.entry, Pin::Next), (branch, Pin::Enter))?;
        b.wire((branch, Pin::True), (write, Pin::Enter))?;
        b.wire((value, Pin::Value), (write, Pin::Value))?;
        b.wire((write, Pin::Next), (join, Pin::Left))?;
        let mut nodes = Vec::from([branch, join, write]);
        if both {
            let other = b.place(Kind::Set(r.local))?;
            b.wire((branch, Pin::False), (other, Pin::Enter))?;
            b.wire((value, Pin::Value), (other, Pin::Value))?;
            b.wire((other, Pin::Next), (join, Pin::Right))?;
            nodes.push(other);
        } else {
            b.wire((branch, Pin::False), (join, Pin::Right))?;
        }
        b.wire((join, Pin::Next), (r.switch, Pin::Enter))?;
        Ok((r, nodes))
    }

    fn inner(&self) -> Made<GraphId> {
        let macros = &self.body.fixture.authoring.symbols().macros;
        Ok(macros.first().ok_or("nothing was collapsed")?.graph)
    }
}

#[test]
fn a_read_inside_a_collapsed_graph_sees_that_nothing_wrote_the_local() -> Outcome {
    let mut r = reading()?;
    r.body
        .wire((r.body.entry, Pin::Next), (r.switch, Pin::Enter))?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    r.collapse(&[r.read, r.switch])?;
    assert_eq!(r.unassigned(), [r.inner()?]);
    Ok(())
}

#[test]
fn a_read_inside_a_collapsed_graph_sees_the_write_before_the_use() -> Outcome {
    let (mut r, _) = Reading::written()?;
    r.collapse(&[r.read, r.switch])?;
    assert_eq!(r.unassigned(), []);
    Ok(())
}

#[test]
fn a_write_inside_a_collapsed_graph_reaches_the_read_after_the_use() -> Outcome {
    let (mut r, write) = Reading::written()?;
    r.collapse(&[write])?;
    assert_eq!(r.unassigned(), []);
    Ok(())
}

#[test]
fn writes_on_both_paths_inside_a_collapsed_graph_reach_the_read() -> Outcome {
    let (mut r, nodes) = Reading::branched(true)?;
    r.collapse(&nodes)?;
    assert_eq!(r.unassigned(), []);
    Ok(())
}

#[test]
fn a_write_on_one_path_inside_a_collapsed_graph_does_not() -> Outcome {
    let (mut r, nodes) = Reading::branched(false)?;
    r.collapse(&nodes)?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    Ok(())
}

#[test]
fn a_write_two_collapses_deep_reaches_the_read() -> Outcome {
    let (mut r, write) = Reading::written()?;
    let usage = r.collapse(&[write])?;
    r.collapse(&[usage])?;
    assert_eq!(r.unassigned(), []);
    Ok(())
}

#[test]
fn expanding_gives_the_same_answer_as_before_collapsing() -> Outcome {
    let (mut r, write) = Reading::written()?;
    let before = r.body.codes();
    let usage = r.collapse(&[write])?;
    assert_eq!(r.body.codes(), before);
    r.body.fixture.plan_commit(&Refactor::ExpandNode {
        graph: r.body.graph,
        node: usage,
    })?;
    assert_eq!(r.body.codes(), before);
    Ok(())
}

#[test]
fn analysis_changes_nothing_in_the_document() -> Outcome {
    let (mut r, nodes) = Reading::branched(false)?;
    r.collapse(&nodes)?;
    let before = r.body.fixture.snapshot()?;
    let version = r.body.fixture.authoring.version();
    r.body.fixture.authoring.diagnostics();
    assert_eq!(r.body.fixture.snapshot()?, before);
    assert!(r.body.fixture.authoring.is_at(&version));
    Ok(())
}

#[test]
fn a_write_without_a_value_does_not_assign() -> Outcome {
    let (r, _) = Reading::unvalued()?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    Ok(())
}

#[test]
fn a_write_to_a_read_only_local_does_not_assign() -> Outcome {
    let (mut r, write) = Reading::written()?;
    assert_eq!(r.unassigned(), []);
    r.body.fixture.plan_commit(&Refactor::SetAccess {
        id: r.local,
        access: Access::ReadOnly,
    })?;
    let session = r.body.fixture.authoring.session(r.body.graph);
    let graph = session.ok_or("no body")?.graph();
    assert!(graph.node(write).is_some());
    assert_eq!(r.unassigned(), [r.body.graph]);
    Ok(())
}

#[test]
fn a_read_through_a_collapsed_graph_that_only_holds_data_is_checked() -> Outcome {
    let mut r = reading()?;
    r.body
        .wire((r.body.entry, Pin::Next), (r.switch, Pin::Enter))?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    r.collapse(&[r.read])?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    Ok(())
}

#[test]
fn a_write_inside_a_loop_body_that_may_not_run_does_not_assign() -> Outcome {
    let mut r = reading()?;
    let literal = r.value()?;
    let b = &mut r.body;
    let join = b.place(Kind::Merge)?;
    let branch = b.place(Kind::Branch)?;
    let write = b.place(Kind::Set(r.local))?;
    b.wire((literal, Pin::Value), (write, Pin::Value))?;
    b.wire((b.entry, Pin::Next), (join, Pin::Left))?;
    b.wire((join, Pin::Next), (branch, Pin::Enter))?;
    b.wire((branch, Pin::True), (write, Pin::Enter))?;
    b.wire((write, Pin::Next), (join, Pin::Right))?;
    b.wire((branch, Pin::False), (r.switch, Pin::Enter))?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    Ok(())
}

/// A function with a local of a structure that has one field without a
/// default, whose body passes the local to a member. With `assigned`, the body
/// writes the local from that member first.
fn reads_a_partial_structure(assigned: bool) -> Made<(Fixture, NodeId)> {
    let mut fixture = Fixture::new()?;
    let kind = fixture.declare(&Refactor::CreateEnumeration)?;
    let structure = fixture.declare(&Refactor::CreateStructure)?;
    fixture.plan_commit(&Refactor::SetFields {
        id: structure,
        fields: Vec::from([
            field("amount", Literal::Integer(10)),
            field("kind", Literal::Absent(DataType::Enum(kind))),
        ]),
    })?;
    let ty = DataType::Struct(structure);
    let member = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty,
    })?;
    let made = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (function, body) = made.symbol.zip(made.graph).ok_or("no function")?;
    let local = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Local(function),
        ty,
    })?;
    let session = fixture.authoring.session(body).ok_or("no body")?;
    let entry = session.graph().nodes().next().ok_or("no entry")?.id();
    let read = fixture.place_in(body, Kind::Get(local), 100)?;
    let use_it = fixture.place_in(body, Kind::Set(member), 400)?;
    fixture.connect_in(body, (read, Pin::Value), (use_it, Pin::Value))?;
    if assigned {
        let source = fixture.place_in(body, Kind::Get(member), 100)?;
        let write = fixture.place_in(body, Kind::Set(local), 200)?;
        fixture.connect_in(body, (source, Pin::Value), (write, Pin::Value))?;
        fixture.connect_in(body, (entry, Pin::Next), (write, Pin::Enter))?;
        fixture.connect_in(body, (write, Pin::Next), (use_it, Pin::Enter))?;
    } else {
        fixture.connect_in(body, (entry, Pin::Next), (use_it, Pin::Enter))?;
    }
    Ok((fixture, use_it))
}

fn unassigned(fixture: &Fixture) -> Vec<Option<NodeId>> {
    let found = fixture.authoring.diagnostics();
    let same = found
        .iter()
        .filter(|finding| finding.code == Code::UnassignedLocal);
    same.map(|finding| finding.node).collect()
}

#[test]
fn a_local_whose_default_misses_a_field_is_unassigned_until_written() -> Outcome {
    let (fixture, reader) = reads_a_partial_structure(false)?;
    assert_eq!(unassigned(&fixture), [Some(reader)]);
    Ok(())
}

#[test]
fn a_local_whose_default_misses_a_field_is_assigned_by_a_write() -> Outcome {
    let (fixture, _) = reads_a_partial_structure(true)?;
    assert_eq!(unassigned(&fixture), []);
    Ok(())
}
