//! Whose member a node reads, writes, calls or emits. A member of a class
//! belongs to an instance: code that runs as such an instance uses its own,
//! and any other code says which object it means.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Authoring, CaseDraft, Code, Refactor};
use visual::document::{DocumentId, GraphId, decode, encode};
use visual::graph::{DataType, GraphError, Kind, NodeId, Pin, Session, SymbolId, ValueType};
use visual::semantic::{Scope, Visibility};

fn class(fixture: &mut Fixture, name: &str) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(id, name)?;
    Ok(id)
}

fn member(fixture: &mut Fixture, class: SymbolId, ty: DataType) -> Made<SymbolId> {
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(class),
        ty,
    })
}

/// The body of a new function owned by `class`.
fn method(fixture: &mut Fixture, class: SymbolId) -> Made<(SymbolId, GraphId)> {
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (id, graph) = outcome.symbol.zip(outcome.graph).ok_or("no function")?;
    fixture.plan_commit(&Refactor::SetOwner {
        id,
        owner: Some(class),
    })?;
    Ok((id, graph))
}

/// An object of `class` that graphs of this document can read.
fn object(fixture: &mut Fixture, class: SymbolId) -> Made<SymbolId> {
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Object(class),
    })
}

/// The nodes reported for not saying which object they mean.
fn unaddressed(fixture: &Fixture) -> Vec<NodeId> {
    let findings = fixture.authoring.diagnostics();
    let found = findings.iter().filter(|f| f.code == Code::MissingTarget);
    found.filter_map(|f| f.node).collect()
}

fn inputs(fixture: &Fixture, node: NodeId) -> Made<Vec<(Pin, ValueType)>> {
    let session = fixture.authoring.session(fixture.main);
    let found = session.and_then(|session| session.graph().node(node));
    let specs = found.ok_or("no node")?.inputs();
    Ok(specs.iter().map(|spec| (spec.pin, spec.ty)).collect())
}

#[test]
fn every_use_of_a_class_member_has_a_typed_target() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let health = member(&mut fixture, stats, DataType::Float)?;
    let (heal, _) = method(&mut fixture, stats)?;
    let died = fixture.declare(&Refactor::CreateSignal { owner: Some(stats) })?;
    let target = (Pin::Target, DataType::Object(stats).value());
    for kind in [
        Kind::Get(health),
        Kind::Set(health),
        Kind::Call(heal),
        Kind::Emit(died),
    ] {
        let node = fixture.place(kind)?;
        assert_eq!(inputs(&fixture, node)?.last(), Some(&target), "{kind:?}");
    }
    Ok(())
}

#[test]
fn members_of_the_document_have_no_target() -> Outcome {
    let mut fixture = Fixture::new()?;
    let score = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    })?;
    let node = fixture.place(Kind::Get(score))?;
    assert_eq!(inputs(&fixture, node)?, []);
    assert_eq!(unaddressed(&fixture), []);
    Ok(())
}

#[test]
fn a_member_used_from_outside_its_class_needs_an_object() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let health = member(&mut fixture, stats, DataType::Float)?;
    let held = object(&mut fixture, stats)?;
    let read = fixture.place(Kind::Get(health))?;
    assert_eq!(unaddressed(&fixture), [read]);
    let whose = fixture.place(Kind::Get(held))?;
    fixture.connect((whose, Pin::Value), (read, Pin::Target))?;
    assert_eq!(unaddressed(&fixture), []);
    Ok(())
}

#[test]
fn a_method_uses_the_members_of_its_own_instance() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let health = member(&mut fixture, stats, DataType::Float)?;
    let (_, body) = method(&mut fixture, stats)?;
    fixture.place_in(body, Kind::Get(health), 300)?;
    assert_eq!(unaddressed(&fixture), []);
    Ok(())
}

#[test]
fn a_method_of_a_derived_class_uses_what_it_inherits() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let player = class(&mut fixture, "Player")?;
    fixture.plan_commit(&Refactor::Reparent {
        class: player,
        base: Some(stats),
    })?;
    let health = member(&mut fixture, stats, DataType::Float)?;
    let (_, body) = method(&mut fixture, player)?;
    fixture.place_in(body, Kind::Get(health), 300)?;
    assert_eq!(unaddressed(&fixture), []);
    Ok(())
}

#[test]
fn a_method_of_an_unrelated_class_needs_an_object() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let door = class(&mut fixture, "Door")?;
    let health = member(&mut fixture, stats, DataType::Float)?;
    let (_, body) = method(&mut fixture, door)?;
    let read = fixture.place_in(body, Kind::Get(health), 300)?;
    assert_eq!(unaddressed(&fixture), [read]);
    Ok(())
}

#[test]
fn a_method_of_a_base_class_is_not_an_instance_of_a_derived_one() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let player = class(&mut fixture, "Player")?;
    fixture.plan_commit(&Refactor::Reparent {
        class: player,
        base: Some(stats),
    })?;
    let lives = member(&mut fixture, player, DataType::Integer)?;
    let (_, body) = method(&mut fixture, stats)?;
    let read = fixture.place_in(body, Kind::Get(lives), 300)?;
    assert_eq!(unaddressed(&fixture), [read]);
    Ok(())
}

#[test]
fn an_object_of_an_unrelated_class_is_not_a_target() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let door = class(&mut fixture, "Door")?;
    let health = member(&mut fixture, stats, DataType::Float)?;
    let held = object(&mut fixture, door)?;
    let read = fixture.place(Kind::Get(health))?;
    let whose = fixture.place(Kind::Get(held))?;
    assert!(
        fixture
            .connect((whose, Pin::Value), (read, Pin::Target))
            .is_err()
    );
    Ok(())
}

#[test]
fn an_object_of_a_derived_class_is_a_target() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let player = class(&mut fixture, "Player")?;
    fixture.plan_commit(&Refactor::Reparent {
        class: player,
        base: Some(stats),
    })?;
    let health = member(&mut fixture, stats, DataType::Float)?;
    let held = object(&mut fixture, player)?;
    let read = fixture.place(Kind::Get(health))?;
    let whose = fixture.place(Kind::Get(held))?;
    fixture.connect((whose, Pin::Value), (read, Pin::Target))?;
    assert_eq!(unaddressed(&fixture), []);
    Ok(())
}

#[test]
fn a_handler_receives_the_signals_of_its_own_instance_only() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let died = fixture.declare(&Refactor::CreateSignal { owner: Some(stats) })?;
    let handler = fixture.place(Kind::Handler(died))?;
    assert_eq!(inputs(&fixture, handler)?, []);
    assert_eq!(unaddressed(&fixture), [handler]);
    Ok(())
}

#[test]
fn a_reusable_macro_runs_as_no_instance() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let health = member(&mut fixture, stats, DataType::Float)?;
    let outcome = fixture.plan_commit(&Refactor::CreateMacro)?;
    let body = outcome.graph.ok_or("no macro body")?;
    let read = fixture.place_in(body, Kind::Get(health), 300)?;
    assert_eq!(unaddressed(&fixture), [read]);
    Ok(())
}

#[test]
fn an_imported_member_needs_an_object_outside_a_derived_method() -> Outcome {
    let mut source = Fixture::new()?;
    let stats = class(&mut source, "Stats")?;
    member(&mut source, stats, DataType::Float)?;
    let session = Session::new(256, 256).map_err(GraphError::message)?;
    let graphs = [(Box::from("Main"), session)];
    let authoring = Authoring::new(DocumentId::new(99), graphs);
    let mut user = Fixture {
        authoring: authoring.map_err(|error| error.message())?,
        main: GraphId::new(0),
    };
    let import = user.declare(&Refactor::Import {
        document: source.authoring.id(),
        symbol: stats,
        name: "Stats".into(),
    })?;
    let other = &source.authoring;
    let interface = user
        .authoring
        .interface_of(import, |id| (id == other.id()).then_some(other))
        .ok_or("the import did not resolve")?;
    user.plan_commit(&Refactor::UpdateImport {
        id: import,
        interface,
    })?;
    let held = user.authoring.symbols().import(import);
    let taken = held.and_then(|import| import.members.first());
    let health = taken.ok_or("nothing was taken")?.id;
    let outside = user.place(Kind::Get(health))?;
    assert_eq!(unaddressed(&user), [outside]);
    assert_eq!(
        inputs(&user, outside)?,
        [(Pin::Target, DataType::Object(import).value())]
    );
    let player = class(&mut user, "Player")?;
    user.plan_commit(&Refactor::Reparent {
        class: player,
        base: Some(import),
    })?;
    let (_, body) = method(&mut user, player)?;
    user.place_in(body, Kind::Get(health), 300)?;
    assert_eq!(unaddressed(&user), [outside]);
    Ok(())
}

/// A method that writes a private member without a default, of its own
/// instance or of another, and then reads it, again of its own instance or of
/// another. Whether the read is reported as not written.
fn read_after_write(write_of_another: bool, read_of_another: bool) -> Made<bool> {
    let mut fixture = Fixture::new()?;
    let kind = fixture.declare(&Refactor::CreateEnumeration)?;
    fixture.plan_commit(&Refactor::SetCases {
        id: kind,
        cases: Vec::from([CaseDraft {
            id: None,
            name: "only".into(),
        }]),
    })?;
    let owner = class(&mut fixture, "Stats")?;
    let state = member(&mut fixture, owner, DataType::Enum(kind))?;
    fixture.plan_commit(&Refactor::SetVisibility {
        id: state,
        visibility: Visibility::Private,
    })?;
    let other = object(&mut fixture, owner)?;
    let (_, body) = method(&mut fixture, owner)?;
    let session = fixture.authoring.session(body).ok_or("no body")?;
    let entry = session.graph().nodes().next().ok_or("no entry")?.id();
    let value = fixture.place_in(body, Kind::Literal(DataType::Enum(kind)), 100)?;
    let write = fixture.place_in(body, Kind::Set(state), 200)?;
    let read = fixture.place_in(body, Kind::Get(state), 300)?;
    let switch = fixture.place_in(body, Kind::Switch(kind), 400)?;
    fixture.connect_in(body, (value, Pin::Value), (write, Pin::Value))?;
    if write_of_another {
        let whose = fixture.place_in(body, Kind::Get(other), 100)?;
        fixture.connect_in(body, (whose, Pin::Value), (write, Pin::Target))?;
    }
    if read_of_another {
        let whose = fixture.place_in(body, Kind::Get(other), 300)?;
        fixture.connect_in(body, (whose, Pin::Value), (read, Pin::Target))?;
    }
    fixture.connect_in(body, (entry, Pin::Next), (write, Pin::Enter))?;
    fixture.connect_in(body, (write, Pin::Next), (switch, Pin::Enter))?;
    fixture.connect_in(body, (read, Pin::Value), (switch, Pin::Value))?;
    let findings = fixture.authoring.diagnostics();
    Ok(findings.iter().any(|f| f.code == Code::UnassignedMember))
}

#[test]
fn writing_the_member_of_another_instance_does_not_assign_ones_own() -> Outcome {
    assert!(!read_after_write(false, false)?);
    assert!(read_after_write(true, false)?);
    Ok(())
}

#[test]
fn what_self_wrote_proves_nothing_about_the_object_a_member_is_read_from() -> Outcome {
    // Own write, own read: the control.
    assert!(!read_after_write(false, false)?);
    // Own write, then a read through a connected target: the write was on self.
    assert!(read_after_write(false, true)?);
    // Both through a connected target: which object each names is not proved.
    assert!(read_after_write(true, true)?);
    Ok(())
}

#[test]
fn a_connected_target_is_written_in_schema_seven_and_read_back() -> Outcome {
    let mut fixture = Fixture::new()?;
    let stats = class(&mut fixture, "Stats")?;
    let health = member(&mut fixture, stats, DataType::Integer)?;
    let held = object(&mut fixture, stats)?;
    let read = fixture.place(Kind::Get(health))?;
    let before = fixture.snapshot()?.schema();
    assert!(before < 7, "an unconnected target needs nothing new");
    let whose = fixture.place(Kind::Get(held))?;
    fixture.connect((whose, Pin::Value), (read, Pin::Target))?;
    let data = fixture.snapshot()?;
    assert_eq!(data.schema(), 7);
    let text = encode(&data).map_err(|error| error.problem.message())?;
    assert!(text.contains(".target"));
    assert_eq!(
        decode(&text).map_err(|error| error.problem.message())?,
        data
    );
    let older = text.replace("frameworks-document 7", "frameworks-document 6");
    assert!(decode(&older).is_err(), "schema 6 has no target pin");
    Ok(())
}
