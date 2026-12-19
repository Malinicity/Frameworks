//! A value that has not been given, a null reference and a default are three
//! different things, and only the first stops a program from being complete.

use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::{CaseDraft, Code, Refactor, TunnelDraft};
use visual::document::DocumentId;
use visual::graph::{DataType, Kind, Literal, NodeId, Pin, SymbolId};
use visual::semantic::Scope;

/// An enumeration without cases has no value a default could be.
fn unset(fixture: &mut Fixture) -> Made<SymbolId> {
    fixture.declare(&Refactor::CreateEnumeration)
}

fn missing(fixture: &Fixture) -> Vec<(Option<NodeId>, Option<Pin>)> {
    let found = fixture.authoring.diagnostics();
    let same = found
        .iter()
        .filter(|finding| finding.code == Code::MissingValue);
    same.map(|finding| (finding.node, finding.pin)).collect()
}

fn member(fixture: &mut Fixture, ty: DataType) -> Made<SymbolId> {
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty,
    })
}

#[test]
fn a_member_without_an_initial_value_is_reported() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = unset(&mut fixture)?;
    member(&mut fixture, DataType::Enum(kind))?;
    assert_eq!(missing(&fixture), [(None, None)]);
    Ok(())
}

#[test]
fn a_member_with_a_default_is_not() -> Outcome {
    let mut fixture = Fixture::new()?;
    member(&mut fixture, DataType::Integer)?;
    assert_eq!(missing(&fixture), []);
    Ok(())
}

#[test]
fn a_null_reference_is_a_value() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let id = member(&mut fixture, DataType::Object(class))?;
    assert_eq!(missing(&fixture), [(None, None)]);
    fixture.plan_commit(&Refactor::SetDefault {
        id,
        value: Literal::Null(class),
    })?;
    assert_eq!(missing(&fixture), []);
    Ok(())
}

#[test]
fn a_local_is_judged_where_it_is_read() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = unset(&mut fixture)?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Local(function),
        ty: DataType::Enum(kind),
    })?;
    assert_eq!(missing(&fixture), []);
    Ok(())
}

#[test]
fn a_required_parameter_is_reported_at_the_call_until_it_is_connected() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = unset(&mut fixture)?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    fixture.plan_commit(&Refactor::SetSignature {
        id: function,
        inputs: Vec::from([
            field("which", Literal::Absent(DataType::Enum(kind))),
            field("amount", Literal::Integer(3)),
        ]),
        outputs: Vec::new(),
    })?;
    let declared = fixture.authoring.symbols().function(function);
    let port = declared.and_then(|f| f.inputs.first()).map(|p| p.id);
    let pin = Pin::Port(port.ok_or("no port")?);
    let call = fixture.place(Kind::Call(function))?;
    assert_eq!(missing(&fixture), [(Some(call), Some(pin))]);
    let source = member(&mut fixture, DataType::Enum(kind))?;
    let read = fixture.place(Kind::Get(source))?;
    fixture.connect((read, Pin::Value), (call, pin))?;
    // What remains is the member itself.
    assert_eq!(missing(&fixture), [(None, None)]);
    Ok(())
}

#[test]
fn what_a_node_works_on_is_reported_until_it_is_connected() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = unset(&mut fixture)?;
    let switch = fixture.place(Kind::Switch(kind))?;
    assert_eq!(missing(&fixture), [(Some(switch), Some(Pin::Value))]);
    let held = member(&mut fixture, DataType::Enum(kind))?;
    let read = fixture.place(Kind::Get(held))?;
    fixture.connect((read, Pin::Value), (switch, Pin::Value))?;
    // What remains is the member itself.
    assert_eq!(missing(&fixture), [(None, None)]);
    Ok(())
}

/// A structure with one field that has no default, inside `fixture`.
fn partial(fixture: &mut Fixture) -> Made<(SymbolId, SymbolId, SymbolId)> {
    let kind = unset(fixture)?;
    let structure = fixture.declare(&Refactor::CreateStructure)?;
    fixture.plan_commit(&Refactor::SetFields {
        id: structure,
        fields: Vec::from([field("which", Literal::Absent(DataType::Enum(kind)))]),
    })?;
    let declared = fixture.authoring.symbols().structure(structure);
    let id = declared.and_then(|s| s.fields.first()).map(|f| f.id);
    Ok((kind, structure, id.ok_or("no field")?))
}

#[test]
fn a_field_without_a_default_is_reported_where_the_structure_is_made() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (_, structure, id) = partial(&mut fixture)?;
    let make = fixture.place(Kind::Make(structure))?;
    assert_eq!(missing(&fixture), [(Some(make), Some(Pin::Port(id)))]);
    Ok(())
}

#[test]
fn a_structure_value_is_complete_only_with_every_field() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (_, structure, _) = partial(&mut fixture)?;
    let id = member(&mut fixture, DataType::Struct(structure))?;
    assert_eq!(missing(&fixture), [(None, None)]);
    let symbols = fixture.authoring.symbols();
    let held = symbols
        .variable(id)
        .map(|variable| variable.default.clone());
    assert!(matches!(held, Some(Literal::Record { .. })));
    Ok(())
}

#[test]
fn a_structure_whose_fields_all_have_defaults_needs_nothing() -> Outcome {
    let mut fixture = Fixture::new()?;
    let structure = fixture.declare(&Refactor::CreateStructure)?;
    fixture.plan_commit(&Refactor::SetFields {
        id: structure,
        fields: Vec::from([field("amount", Literal::Integer(0))]),
    })?;
    member(&mut fixture, DataType::Struct(structure))?;
    fixture.place(Kind::Make(structure))?;
    assert_eq!(missing(&fixture), []);
    Ok(())
}

#[test]
fn a_literal_without_a_value_is_reported_once_something_reads_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = unset(&mut fixture)?;
    let literal = fixture.place(Kind::Literal(DataType::Enum(kind)))?;
    assert_eq!(missing(&fixture), []);
    let switch = fixture.place(Kind::Switch(kind))?;
    fixture.connect((literal, Pin::Value), (switch, Pin::Value))?;
    assert_eq!(missing(&fixture), [(Some(literal), None)]);
    Ok(())
}

#[test]
fn a_tunnel_without_a_default_is_reported_at_the_use() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = unset(&mut fixture)?;
    let id = fixture.declare(&Refactor::CreateMacro)?;
    fixture.plan_commit(&Refactor::SetTunnels {
        id,
        inputs: Vec::from([TunnelDraft {
            id: None,
            name: "which".into(),
            carries: visual::semantic::Carries::Data(Literal::Absent(DataType::Enum(kind))),
        }]),
        outputs: Vec::new(),
    })?;
    let declared = fixture.authoring.symbols().expansion(id);
    let port = declared.and_then(|m| m.inputs.first()).map(|t| t.id);
    let pin = Pin::Port(port.ok_or("no tunnel")?);
    let usage = fixture.place(Kind::Expand(id))?;
    assert_eq!(missing(&fixture), [(Some(usage), Some(pin))]);
    Ok(())
}

#[test]
fn absent_and_null_are_still_different_after_saving() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let absent = member(&mut fixture, DataType::Object(class))?;
    let null = member(&mut fixture, DataType::Object(class))?;
    fixture.plan_commit(&Refactor::SetDefault {
        id: null,
        value: Literal::Null(class),
    })?;
    let data = fixture.reopened()?;
    let held = |id| data.symbols.variable(id).map(|v| v.default.clone());
    assert_eq!(held(absent), Some(Literal::Absent(DataType::Object(class))));
    assert_eq!(held(null), Some(Literal::Null(class)));
    assert_eq!(data.id, DocumentId::new(7));
    Ok(())
}

#[test]
fn a_case_given_to_the_enumeration_makes_a_default_possible() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = unset(&mut fixture)?;
    let id = member(&mut fixture, DataType::Enum(kind))?;
    fixture.plan_commit(&Refactor::SetCases {
        id: kind,
        cases: Vec::from([CaseDraft {
            id: None,
            name: "only".into(),
        }]),
    })?;
    let symbols = fixture.authoring.symbols();
    let case = symbols.enumeration(kind).and_then(|e| e.cases.first());
    let value = Literal::Case {
        of: kind,
        case: case.ok_or("no case")?.id,
    };
    fixture.plan_commit(&Refactor::SetDefault { id, value })?;
    assert_eq!(missing(&fixture), []);
    Ok(())
}

/// Structures where each holds the one before it twice, so the innermost
/// default is reached by two to the power of `levels` paths.
fn doubled(fixture: &mut Fixture, levels: usize, innermost: Literal) -> Made<Literal> {
    let mut inner = innermost;
    for _ in 0..levels {
        let id = fixture.declare(&Refactor::CreateStructure)?;
        fixture.plan_commit(&Refactor::SetFields {
            id,
            fields: Vec::from([field("a", inner.clone()), field("b", inner)]),
        })?;
        inner = Literal::Record {
            of: id,
            fields: Box::default(),
        };
    }
    Ok(inner)
}

#[test]
fn a_structure_reached_by_many_paths_is_examined_once() -> Outcome {
    let mut fixture = Fixture::new()?;
    let outer = doubled(&mut fixture, 48, Literal::Integer(0))?;
    assert!(fixture.authoring.symbols().is_complete(&outer));
    let mut fixture = Fixture::new()?;
    let kind = unset(&mut fixture)?;
    let outer = doubled(&mut fixture, 48, Literal::Absent(DataType::Enum(kind)))?;
    assert!(!fixture.authoring.symbols().is_complete(&outer));
    Ok(())
}
