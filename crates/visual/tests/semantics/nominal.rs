//! Declared structures and enumerations: stable identities, the nodes that use
//! them, what changing them takes away, and how they persist.

use crate::support::{Fixture, Outcome, field, port};
use visual::authoring::{CaseDraft, Refactor, StructureError};
use visual::document::{decode, encode};
use visual::graph::{DataType, Edit, GraphError, Kind, Literal, Pin, SymbolId};
use visual::semantic::{Scope, SymbolError};

/// `DamageInfo { amount: f32, critical: bool }` and a graph that makes one and
/// reads both fields back.
fn damage() -> Result<(Fixture, SymbolId), Box<dyn std::error::Error>> {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    fixture.rename(info, "DamageInfo")?;
    fixture.plan_commit(&Refactor::SetFields {
        id: info,
        fields: Vec::from([
            field("amount", Literal::default_of(DataType::Float)),
            field("critical", Literal::Boolean(false)),
        ]),
    })?;
    Ok((fixture, info))
}

fn fields(fixture: &Fixture, info: SymbolId) -> Vec<SymbolId> {
    let found = fixture.authoring.symbols().structure(info);
    found
        .into_iter()
        .flat_map(|item| item.fields.iter().map(|field| field.id))
        .collect()
}

#[test]
fn make_and_break_follow_the_declared_fields() -> Outcome {
    let (mut fixture, info) = damage()?;
    let ids = fields(&fixture, info);
    let make = fixture.place(Kind::Make(info))?;
    let split = fixture.place(Kind::Break(info))?;
    fixture.connect((make, Pin::Value), (split, Pin::Value))?;
    assert_eq!(fixture.inputs(make), 2);
    assert_eq!(fixture.outputs(split), 2);
    assert_eq!(ids.len(), 2);
    assert_eq!(fixture.links(), 1);
    Ok(())
}

#[test]
fn renaming_and_reordering_fields_keeps_connections() -> Outcome {
    let (mut fixture, info) = damage()?;
    let ids = fields(&fixture, info);
    let [amount, critical] = ids.as_slice() else {
        return Err("expected two fields".into());
    };
    let (amount, critical) = (*amount, *critical);
    let split = fixture.place(Kind::Break(info))?;
    let value = fixture.place(Kind::Literal(DataType::Float))?;
    let make = fixture.place(Kind::Make(info))?;
    fixture.connect((value, Pin::Value), (make, Pin::Port(amount)))?;
    fixture.connect((make, Pin::Value), (split, Pin::Value))?;
    let plan = fixture.plan(&Refactor::SetFields {
        id: info,
        fields: Vec::from([
            port(Some(critical), "lethal", Literal::Boolean(false)),
            port(
                Some(amount),
                "magnitude",
                Literal::default_of(DataType::Float),
            ),
        ]),
    })?;
    assert!(!plan.impact().is_destructive());
    fixture.commit(plan)?;
    assert_eq!(fields(&fixture, info), [critical, amount]);
    assert_eq!(fixture.links(), 2);
    Ok(())
}

#[test]
fn retyping_a_connected_field_is_previewed_cancelled_and_undone() -> Outcome {
    let (mut fixture, info) = damage()?;
    let ids = fields(&fixture, info);
    let (Some(amount), Some(critical)) = (ids.first(), ids.get(1)) else {
        return Err("expected two fields".into());
    };
    let value = fixture.place(Kind::Literal(DataType::Float))?;
    let make = fixture.place(Kind::Make(info))?;
    fixture.connect((value, Pin::Value), (make, Pin::Port(*amount)))?;
    let before = fixture.snapshot()?;
    let change = Refactor::SetFields {
        id: info,
        fields: Vec::from([
            port(Some(*amount), "amount", Literal::Integer(0)),
            port(Some(*critical), "critical", Literal::Boolean(false)),
        ]),
    };
    // Cancelling is not committing: the preview alone changes nothing.
    let preview = fixture.plan(&change)?;
    assert_eq!(preview.impact().links, 1);
    drop(preview);
    assert_eq!(fixture.snapshot()?, before);
    fixture.plan_commit(&change)?;
    let changed = fixture.snapshot()?;
    assert_eq!(fixture.links(), 0);
    fixture.undo()?;
    assert_eq!(fixture.snapshot()?.symbols, before.symbols);
    assert_eq!(fixture.links(), 1);
    fixture.redo()?;
    assert_eq!(fixture.snapshot()?.symbols, changed.symbols);
    assert_eq!(fixture.links(), 0);
    Ok(())
}

#[test]
fn a_function_takes_and_returns_the_structure() -> Outcome {
    let (mut fixture, info) = damage()?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    let value = Literal::default_of(DataType::Struct(info));
    fixture.plan_commit(&Refactor::SetSignature {
        id: function,
        inputs: Vec::from([field("hit", value.clone())]),
        outputs: Vec::from([field("result", value)]),
    })?;
    let call = fixture.place(Kind::Call(function))?;
    let make = fixture.place(Kind::Make(info))?;
    let signature = fixture.authoring.symbols().function(function);
    let hit = signature.and_then(|f| f.inputs.first()).map(|p| p.id);
    let hit = hit.ok_or("missing parameter")?;
    fixture.connect((make, Pin::Value), (call, Pin::Port(hit)))?;
    let reopened = fixture.reopened()?;
    assert_eq!(reopened.symbols, fixture.snapshot()?.symbols);
    Ok(())
}

#[test]
fn deleting_a_structure_reports_and_removes_its_nodes() -> Outcome {
    let (mut fixture, info) = damage()?;
    fixture.place(Kind::Make(info))?;
    fixture.place(Kind::Break(info))?;
    let plan = fixture.plan(&Refactor::Delete(info))?;
    assert_eq!(plan.impact().nodes, 2);
    assert!(plan.impact().is_destructive());
    fixture.commit(plan)?;
    assert_eq!(fixture.nodes(), 0);
    fixture.undo()?;
    assert_eq!(fixture.nodes(), 2);
    Ok(())
}

#[test]
fn a_structure_cannot_contain_itself_by_value() -> Outcome {
    let (fixture, info) = damage()?;
    let ids = fields(&fixture, info);
    let kept = ids.first().copied();
    let result = fixture.authoring.plan(&Refactor::SetFields {
        id: info,
        fields: Vec::from([port(
            kept,
            "inner",
            Literal::default_of(DataType::Struct(info)),
        )]),
    });
    assert!(matches!(
        result,
        Err(StructureError::Symbol(SymbolError::ValueCycle))
    ));
    Ok(())
}

#[test]
fn field_names_are_unique_and_identities_are_not_names() -> Outcome {
    let (fixture, info) = damage()?;
    let ids = fields(&fixture, info);
    let result = fixture.authoring.plan(&Refactor::SetFields {
        id: info,
        fields: Vec::from([
            port(ids.first().copied(), "same", Literal::Integer(0)),
            port(ids.get(1).copied(), "same", Literal::Integer(0)),
        ]),
    });
    assert!(matches!(
        result,
        Err(StructureError::Symbol(SymbolError::NameTaken))
    ));
    Ok(())
}

fn kinds() -> Result<(Fixture, SymbolId, Vec<SymbolId>), Box<dyn std::error::Error>> {
    let mut fixture = Fixture::new()?;
    let kind = fixture.declare(&Refactor::CreateEnumeration)?;
    fixture.rename(kind, "DamageKind")?;
    let case = |name: &str| CaseDraft {
        id: None,
        name: name.into(),
    };
    fixture.plan_commit(&Refactor::SetCases {
        id: kind,
        cases: Vec::from([case("physical"), case("fire"), case("ice")]),
    })?;
    let ids = fixture.authoring.symbols().enumeration(kind);
    let ids = ids
        .into_iter()
        .flat_map(|item| item.cases.iter().map(|case| case.id))
        .collect();
    Ok((fixture, kind, ids))
}

#[test]
fn discriminants_survive_reordering_and_are_never_reused() -> Outcome {
    let (mut fixture, kind, ids) = kinds()?;
    let [physical, fire, ice] = ids.as_slice() else {
        return Err("expected three cases".into());
    };
    let case = |id: Option<SymbolId>, name: &str| CaseDraft {
        id,
        name: name.into(),
    };
    fixture.plan_commit(&Refactor::SetCases {
        id: kind,
        cases: Vec::from([case(Some(*ice), "frost"), case(Some(*physical), "physical")]),
    })?;
    fixture.plan_commit(&Refactor::SetCases {
        id: kind,
        cases: Vec::from([
            case(Some(*ice), "frost"),
            case(Some(*physical), "physical"),
            case(None, "poison"),
        ]),
    })?;
    let found = fixture.authoring.symbols().enumeration(kind);
    let found = found.ok_or("missing enumeration")?;
    let discriminants: Vec<_> = found.cases.iter().map(|c| c.discriminant).collect();
    assert_eq!(discriminants, [2, 0, 3]);
    assert!(found.case(*fire).is_none());
    Ok(())
}

#[test]
fn removing_a_case_removes_its_switch_output_and_clears_stored_values() -> Outcome {
    let (mut fixture, kind, ids) = kinds()?;
    let [physical, fire, ice] = ids.as_slice() else {
        return Err("expected three cases".into());
    };
    let variable = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Enum(kind),
    })?;
    fixture.plan_commit(&Refactor::SetDefault {
        id: variable,
        value: Literal::Case {
            of: kind,
            case: *fire,
        },
    })?;
    let literal = fixture.place(Kind::Literal(DataType::Enum(kind)))?;
    fixture
        .edit(Edit::Literal(
            literal,
            Literal::Case {
                of: kind,
                case: *fire,
            },
        ))
        .map_err(GraphError::message)?;
    let switch = fixture.place(Kind::Switch(kind))?;
    let merge = fixture.place(Kind::Merge)?;
    fixture.connect((switch, Pin::Port(*fire)), (merge, Pin::Left))?;
    let case = |id: SymbolId, name: &str| CaseDraft {
        id: Some(id),
        name: name.into(),
    };
    let plan = fixture.plan(&Refactor::SetCases {
        id: kind,
        cases: Vec::from([case(*physical, "physical"), case(*ice, "ice")]),
    })?;
    assert_eq!(plan.impact().links, 1);
    assert_eq!(plan.impact().values, 2);
    fixture.commit(plan)?;
    let absent = Literal::Absent(DataType::Enum(kind));
    assert_eq!(fixture.literal(literal), Some(absent.clone()));
    let default = fixture.authoring.symbols().variable(variable);
    assert_eq!(default.map(|v| v.default.clone()), Some(absent));
    fixture.undo()?;
    assert_eq!(
        fixture.literal(literal),
        Some(Literal::Case {
            of: kind,
            case: *fire
        })
    );
    assert_eq!(fixture.links(), 1);
    Ok(())
}

#[test]
fn a_literal_cannot_hold_a_case_the_enumeration_does_not_have() -> Outcome {
    let (mut fixture, kind, _) = kinds()?;
    let literal = fixture.place(Kind::Literal(DataType::Enum(kind)))?;
    let value = Literal::Case {
        of: kind,
        case: SymbolId::new(9000),
    };
    let result = fixture.edit(Edit::Literal(literal, value));
    assert_eq!(result, Err(GraphError::InvalidLiteral));
    Ok(())
}

#[test]
fn splitting_and_recombining_a_structure_pin() -> Outcome {
    let (mut fixture, info) = damage()?;
    let source = fixture.place(Kind::Make(info))?;
    let graph = fixture.main;
    let endpoint = fixture.endpoint(source, Pin::Value);
    let outcome = fixture.plan_commit(&Refactor::Split {
        graph,
        endpoint,
        output: true,
    })?;
    let split = outcome.node.ok_or("split node")?;
    assert_eq!(fixture.nodes(), 2);
    assert_eq!(fixture.links(), 1);
    fixture.plan_commit(&Refactor::Recombine { graph, node: split })?;
    assert_eq!(fixture.nodes(), 1);
    assert_eq!(fixture.links(), 0);
    Ok(())
}

#[test]
fn replacing_a_node_keeps_the_connections_that_still_fit() -> Outcome {
    let mut fixture = Fixture::new()?;
    let left = fixture.place(Kind::Literal(DataType::Integer))?;
    let add = fixture.place(Kind::AddInteger)?;
    fixture.connect((left, Pin::Value), (add, Pin::Left))?;
    let graph = fixture.main;
    let node = add;
    let kept = fixture.plan(&Refactor::ReplaceNode {
        graph,
        node,
        kind: Kind::MultiplyInteger,
    })?;
    assert_eq!(kept.impact().links, 0);
    let lost = fixture.plan(&Refactor::ReplaceNode {
        graph,
        node,
        kind: Kind::Branch,
    })?;
    assert_eq!(lost.impact().links, 1);
    fixture.commit(kept)?;
    assert_eq!(fixture.links(), 1);
    fixture.undo()?;
    assert_eq!(fixture.links(), 1);
    Ok(())
}

#[test]
fn nominal_declarations_survive_writing_and_reading() -> Outcome {
    let (mut fixture, info) = damage()?;
    fixture.place(Kind::Make(info))?;
    let text = encode(&fixture.snapshot()?).map_err(|e| e.problem.message())?;
    assert!(text.starts_with("frameworks-document 4"));
    let data = decode(&text).map_err(|e| e.problem.message())?;
    assert_eq!(data, fixture.snapshot()?);
    let again = encode(&data).map_err(|e| e.problem.message())?;
    assert_eq!(again, text);
    Ok(())
}
