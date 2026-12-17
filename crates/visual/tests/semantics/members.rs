//! Whether a member without a default has been written where it is read. Only
//! a private member can be answered for: anything else can be read by code
//! this document does not hold.

use crate::analysis::{Body, body};
use crate::support::{Made, Outcome};
use visual::authoring::{CaseDraft, Code, Extraction, Refactor};
use visual::document::GraphId;
use visual::graph::{DataType, Kind, NodeId, Pin, SymbolId};
use visual::semantic::{Scope, Visibility};

/// A function body with a member of an enumeration, which has no default, and
/// a switch that reads the member.
struct Reading {
    body: Body,
    kind: SymbolId,
    member: SymbolId,
    read: NodeId,
    switch: NodeId,
}

fn reading(visibility: Visibility) -> Made<Reading> {
    let mut body = body()?;
    let kind = body.fixture.declare(&Refactor::CreateEnumeration)?;
    body.fixture.plan_commit(&Refactor::SetCases {
        id: kind,
        cases: Vec::from([CaseDraft {
            id: None,
            name: "only".into(),
        }]),
    })?;
    let member = body.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Enum(kind),
    })?;
    if visibility != Visibility::Public {
        body.fixture.plan_commit(&Refactor::SetVisibility {
            id: member,
            visibility,
        })?;
    }
    let switch = body.place(Kind::Switch(kind))?;
    let read = body.place(Kind::Get(member))?;
    body.wire((read, Pin::Value), (switch, Pin::Value))?;
    Ok(Reading {
        body,
        kind,
        member,
        read,
        switch,
    })
}

impl Reading {
    fn unassigned(&self) -> Vec<GraphId> {
        self.found(Code::UnassignedMember)
    }

    fn found(&self, code: Code) -> Vec<GraphId> {
        let found = self.body.fixture.authoring.diagnostics();
        let same = found.iter().filter(|finding| finding.code == code);
        same.map(|finding| finding.graph).collect()
    }

    /// Whether the member itself is reported as lacking a value. A literal
    /// without one is a separate finding, at its node.
    fn declaration_needs_a_value(&self) -> bool {
        let found = self.body.fixture.authoring.diagnostics();
        found.iter().any(|finding| {
            let here = finding.node.is_none() && finding.symbol == Some(self.member);
            here && finding.code == Code::MissingValue
        })
    }

    fn enter(&mut self) -> Outcome {
        self.body
            .wire((self.body.entry, Pin::Next), (self.switch, Pin::Enter))
    }

    /// Entry, a write of a value to the member, then the switch.
    fn written(visibility: Visibility) -> Made<(Self, NodeId)> {
        let mut r = reading(visibility)?;
        let value = r.body.place(Kind::Literal(DataType::Enum(r.kind)))?;
        let write = r.body.place(Kind::Set(r.member))?;
        r.body.wire((value, Pin::Value), (write, Pin::Value))?;
        r.body
            .wire((r.body.entry, Pin::Next), (write, Pin::Enter))?;
        r.body.wire((write, Pin::Next), (r.switch, Pin::Enter))?;
        Ok((r, write))
    }

    fn extract(&mut self, nodes: &[NodeId], into: Extraction) -> Outcome {
        self.body.fixture.plan_commit(&Refactor::Extract {
            graph: self.body.graph,
            nodes: nodes.to_vec(),
            into,
        })?;
        Ok(())
    }

    fn inner(&self) -> Made<GraphId> {
        let macros = &self.body.fixture.authoring.symbols().macros;
        Ok(macros.first().ok_or("nothing was extracted")?.graph)
    }
}

#[test]
fn a_private_member_read_before_any_write_is_reported_where_it_is_read() -> Outcome {
    let mut r = reading(Visibility::Private)?;
    r.enter()?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    let found = r.body.fixture.authoring.diagnostics();
    let finding = found.iter().find(|f| f.code == Code::UnassignedMember);
    assert_eq!(finding.and_then(|f| f.node), Some(r.switch));
    assert_eq!(finding.and_then(|f| f.pin), Some(Pin::Value));
    Ok(())
}

#[test]
fn a_private_member_needs_no_default_of_its_own() -> Outcome {
    let (r, _) = Reading::written(Visibility::Private)?;
    assert!(!r.declaration_needs_a_value());
    assert_eq!(r.unassigned(), []);
    Ok(())
}

#[test]
fn a_member_that_other_code_can_read_still_needs_a_default() -> Outcome {
    for visibility in [Visibility::Public, Visibility::Protected] {
        let (r, _) = Reading::written(visibility)?;
        assert!(r.declaration_needs_a_value());
        assert_eq!(r.unassigned(), []);
    }
    Ok(())
}

#[test]
fn a_write_on_one_side_of_a_branch_is_not_enough() -> Outcome {
    let mut r = reading(Visibility::Private)?;
    let value = r.body.place(Kind::Literal(DataType::Enum(r.kind)))?;
    let branch = r.body.place(Kind::Branch)?;
    let join = r.body.place(Kind::Merge)?;
    let write = r.body.place(Kind::Set(r.member))?;
    let b = &mut r.body;
    b.wire((b.entry, Pin::Next), (branch, Pin::Enter))?;
    b.wire((branch, Pin::True), (write, Pin::Enter))?;
    b.wire((value, Pin::Value), (write, Pin::Value))?;
    b.wire((write, Pin::Next), (join, Pin::Left))?;
    b.wire((branch, Pin::False), (join, Pin::Right))?;
    b.wire((join, Pin::Next), (r.switch, Pin::Enter))?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    Ok(())
}

#[test]
fn a_write_with_nothing_connected_assigns_nothing() -> Outcome {
    let mut r = reading(Visibility::Private)?;
    let write = r.body.place(Kind::Set(r.member))?;
    r.body
        .wire((r.body.entry, Pin::Next), (write, Pin::Enter))?;
    r.body.wire((write, Pin::Next), (r.switch, Pin::Enter))?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    Ok(())
}

#[test]
fn a_member_with_a_whole_default_is_read_freely() -> Outcome {
    let mut body = body()?;
    let member = body.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Boolean,
    })?;
    body.fixture.plan_commit(&Refactor::SetVisibility {
        id: member,
        visibility: Visibility::Private,
    })?;
    let branch = body.place(Kind::Branch)?;
    let read = body.place(Kind::Get(member))?;
    body.wire((read, Pin::Value), (branch, Pin::Condition))?;
    body.wire((body.entry, Pin::Next), (branch, Pin::Enter))?;
    body.returns((branch, Pin::True))?;
    body.returns((branch, Pin::False))?;
    assert_eq!(body.codes(), []);
    Ok(())
}

#[test]
fn a_write_inside_a_collapsed_graph_counts() -> Outcome {
    let (mut r, write) = Reading::written(Visibility::Private)?;
    r.extract(&[write], Extraction::Collapse)?;
    assert_eq!(r.unassigned(), []);
    Ok(())
}

#[test]
fn a_read_inside_a_collapsed_graph_sees_the_write_before_the_use() -> Outcome {
    let (mut r, _) = Reading::written(Visibility::Private)?;
    r.extract(&[r.read, r.switch], Extraction::Collapse)?;
    assert_eq!(r.unassigned(), []);
    Ok(())
}

#[test]
fn a_read_inside_a_collapsed_graph_sees_that_nothing_wrote_the_member() -> Outcome {
    let mut r = reading(Visibility::Private)?;
    r.enter()?;
    r.extract(&[r.read, r.switch], Extraction::Collapse)?;
    assert_eq!(r.unassigned(), [r.inner()?]);
    Ok(())
}

#[test]
fn a_write_inside_a_reusable_macro_counts() -> Outcome {
    let (mut r, write) = Reading::written(Visibility::Private)?;
    r.extract(&[write], Extraction::Macro)?;
    assert_eq!(r.unassigned(), []);
    Ok(())
}

#[test]
fn a_reusable_macro_answers_for_its_own_reads() -> Outcome {
    let (mut r, _) = Reading::written(Visibility::Private)?;
    r.extract(&[r.read, r.switch], Extraction::Macro)?;
    assert_eq!(r.unassigned(), [r.inner()?]);
    Ok(())
}

#[test]
fn a_write_in_a_called_function_is_not_assumed() -> Outcome {
    let (mut r, write) = Reading::written(Visibility::Private)?;
    r.extract(&[write], Extraction::Function)?;
    assert_eq!(r.unassigned(), [r.body.graph]);
    Ok(())
}

#[test]
fn a_handler_starts_with_nothing_written() -> Outcome {
    let mut r = reading(Visibility::Private)?;
    let main = r.body.fixture.main;
    let fixture = &mut r.body.fixture;
    let signal = fixture.declare(&Refactor::CreateSignal { owner: None })?;
    let handler = fixture.place_in(main, Kind::Handler(signal), 0)?;
    let switch = fixture.place_in(main, Kind::Switch(r.kind), 300)?;
    let read = fixture.place_in(main, Kind::Get(r.member), 150)?;
    fixture.connect_in(main, (read, Pin::Value), (switch, Pin::Value))?;
    fixture.connect_in(main, (handler, Pin::Next), (switch, Pin::Enter))?;
    assert_eq!(r.unassigned(), [main]);
    Ok(())
}
