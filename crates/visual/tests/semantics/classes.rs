//! User signals and nominal classes: what they declare, where their members
//! may be used and what moving them takes away.

use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::{Refactor, StructureError};
use visual::document::DocumentId;
use visual::graph::{DataType, GraphError, Kind, Literal, Pin, Position, SymbolId};
use visual::semantic::{Scope, SymbolError, Visibility};

#[test]
fn emit_and_handler_present_the_declared_parameters() -> Outcome {
    let mut fixture = Fixture::new()?;
    let signal = fixture.declare(&Refactor::CreateSignal { owner: None })?;
    fixture.rename(signal, "DamageReceived")?;
    fixture.plan_commit(&Refactor::SetParameters {
        id: signal,
        parameters: Vec::from([
            field("amount", Literal::default_of(DataType::Float)),
            field("critical", Literal::Boolean(false)),
        ]),
    })?;
    let emit = fixture.place(Kind::Emit(signal))?;
    let handler = fixture.place(Kind::Handler(signal))?;
    assert_eq!(fixture.inputs(emit), 3);
    assert_eq!(fixture.outputs(handler), 3);
    let declared = fixture.authoring.symbols().signal(signal);
    let amount = declared.and_then(|s| s.parameters.first()).map(|p| p.id);
    let value = fixture.place(Kind::Literal(DataType::Float))?;
    let amount = amount.ok_or("missing parameter")?;
    fixture.connect((value, Pin::Value), (emit, Pin::Port(amount)))?;
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn removing_a_signal_parameter_previews_the_lost_connection() -> Outcome {
    let mut fixture = Fixture::new()?;
    let signal = fixture.declare(&Refactor::CreateSignal { owner: None })?;
    fixture.plan_commit(&Refactor::SetParameters {
        id: signal,
        parameters: Vec::from([field("amount", Literal::Integer(0))]),
    })?;
    let declared = fixture.authoring.symbols().signal(signal);
    let amount = declared.and_then(|s| s.parameters.first()).map(|p| p.id);
    let amount = amount.ok_or("missing parameter")?;
    let emit = fixture.place(Kind::Emit(signal))?;
    let value = fixture.place(Kind::Literal(DataType::Integer))?;
    fixture.connect((value, Pin::Value), (emit, Pin::Port(amount)))?;
    let plan = fixture.plan(&Refactor::SetParameters {
        id: signal,
        parameters: Vec::new(),
    })?;
    assert_eq!(plan.impact().links, 1);
    fixture.commit(plan)?;
    fixture.undo()?;
    assert_eq!(fixture.links(), 1);
    Ok(())
}

/// `CharacterStats` with a private member, and `PlayerStats` inheriting it.
fn stats() -> Made<(Fixture, SymbolId, SymbolId)> {
    let mut fixture = Fixture::new()?;
    let base = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(base, "CharacterStats")?;
    let derived = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(derived, "PlayerStats")?;
    fixture.plan_commit(&Refactor::Reparent {
        class: derived,
        base: Some(base),
    })?;
    Ok((fixture, base, derived))
}

/// A function owned by `class`, named `name`.
fn method(fixture: &mut Fixture, class: SymbolId, name: &str) -> Made<SymbolId> {
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (function, graph) = outcome.symbol.zip(outcome.graph).ok_or("no function")?;
    fixture.plan_commit(&Refactor::SetOwner {
        id: function,
        owner: Some(class),
    })?;
    let declared = fixture.authoring.symbols().class(class);
    let mut qualified = String::from(&*declared.ok_or("no class")?.name);
    qualified.push('.');
    qualified.push_str(name);
    let renamed = fixture.authoring.rename_graph(graph, &qualified);
    renamed.map_err(|error| error.message())?;
    Ok(function)
}

#[test]
fn inheritance_cannot_form_a_cycle() -> Outcome {
    let (fixture, base, derived) = stats()?;
    let result = fixture.authoring.plan(&Refactor::Reparent {
        class: base,
        base: Some(derived),
    });
    assert!(matches!(
        result,
        Err(StructureError::Symbol(SymbolError::InheritanceCycle))
    ));
    Ok(())
}

#[test]
fn a_private_member_is_usable_only_from_its_class() -> Outcome {
    let (mut fixture, base, derived) = stats()?;
    let health = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(base),
        ty: DataType::Float,
    })?;
    fixture.plan_commit(&Refactor::SetVisibility {
        id: health,
        visibility: Visibility::Private,
    })?;
    let own = method(&mut fixture, base, "heal")?;
    let child = method(&mut fixture, derived, "rest")?;
    let body = |fixture: &Fixture, id| {
        let function = fixture.authoring.symbols().function(id);
        function.map(|f| f.graph).ok_or("missing body")
    };
    let inside = body(&fixture, own)?;
    let below = body(&fixture, child)?;
    fixture.place_in(inside, Kind::Get(health), 0)?;
    let refused = fixture
        .authoring
        .place(below, Kind::Get(health), Position::new(0, 0));
    assert_eq!(refused, Err(GraphError::Inaccessible));
    fixture.plan_commit(&Refactor::SetVisibility {
        id: health,
        visibility: Visibility::Protected,
    })?;
    fixture.place_in(below, Kind::Get(health), 0)?;
    let main = fixture.main;
    let outside = fixture
        .authoring
        .place(main, Kind::Get(health), Position::new(0, 0));
    assert_eq!(outside, Err(GraphError::Inaccessible));
    Ok(())
}

#[test]
fn renaming_a_class_renames_the_bodies_of_its_functions() -> Outcome {
    let (mut fixture, base, _) = stats()?;
    let heal = method(&mut fixture, base, "heal")?;
    fixture.rename(base, "ActorStats")?;
    let graph = fixture.authoring.symbols().function(heal).map(|f| f.graph);
    let name = graph.and_then(|graph| fixture.authoring.name(graph));
    assert_eq!(name, Some("ActorStats.heal"));
    fixture.undo()?;
    let name = graph.and_then(|graph| fixture.authoring.name(graph));
    assert_eq!(name, Some("CharacterStats.heal"));
    Ok(())
}

#[test]
fn an_override_needs_the_inherited_name_and_signature() -> Outcome {
    let (mut fixture, base, derived) = stats()?;
    let inherited = method(&mut fixture, base, "total")?;
    let other = method(&mut fixture, derived, "other")?;
    let misnamed = fixture.authoring.plan(&Refactor::SetOverride {
        function: other,
        target: Some(inherited),
    });
    assert!(matches!(
        misnamed,
        Err(StructureError::IncompatibleOverride)
    ));
    Ok(())
}

#[test]
fn reparenting_away_releases_overrides_and_says_so() -> Outcome {
    let (mut fixture, base, derived) = stats()?;
    let inherited = method(&mut fixture, base, "total")?;
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let own = outcome.symbol.ok_or("no function")?;
    let graph = outcome.graph.ok_or("no body")?;
    let renamed = fixture.authoring.rename_graph(graph, "mine");
    renamed.map_err(|error| error.message())?;
    let mut data = fixture.snapshot()?;
    for function in &mut data.symbols.functions {
        if function.id == own {
            function.owner = Some(derived);
            function.overrides = Some(inherited);
        }
    }
    for named in &mut data.graphs {
        if named.id == graph {
            named.name = "PlayerStats.total".into();
        }
    }
    let restored = visual::authoring::Authoring::restore(&data);
    fixture.authoring = restored.map_err(|error| error.message())?;
    let plan = fixture.plan(&Refactor::Reparent {
        class: derived,
        base: None,
    })?;
    assert_eq!(plan.impact().overrides, 1);
    fixture.commit(plan)?;
    let function = fixture.authoring.symbols().function(own);
    assert_eq!(function.and_then(|f| f.overrides), None);
    Ok(())
}

#[test]
fn deleting_a_class_takes_its_members_and_reparents_its_children() -> Outcome {
    let (mut fixture, base, derived) = stats()?;
    let root = fixture.declare(&Refactor::CreateClass)?;
    fixture.plan_commit(&Refactor::Reparent {
        class: base,
        base: Some(root),
    })?;
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(base),
        ty: DataType::Float,
    })?;
    method(&mut fixture, base, "heal")?;
    let before = fixture.snapshot()?;
    let plan = fixture.plan(&Refactor::Delete(base))?;
    assert_eq!(plan.impact().members, 2);
    assert_eq!(plan.impact().graphs, 1);
    fixture.commit(plan)?;
    let child = fixture.authoring.symbols().class(derived);
    assert_eq!(child.and_then(|class| class.base), Some(root));
    assert!(fixture.authoring.symbols().variables.is_empty());
    fixture.undo()?;
    assert_eq!(fixture.snapshot()?.symbols, before.symbols);
    assert_eq!(fixture.snapshot()?.graphs, before.graphs);
    Ok(())
}

#[test]
fn a_duplicated_class_owns_new_members() -> Outcome {
    let (mut fixture, base, _) = stats()?;
    let health = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(base),
        ty: DataType::Float,
    })?;
    let heal = method(&mut fixture, base, "heal")?;
    let body = fixture.authoring.symbols().function(heal).map(|f| f.graph);
    let body = body.ok_or("missing body")?;
    fixture.place_in(body, Kind::Get(health), 300)?;
    let copy = fixture.declare(&Refactor::Duplicate(base))?;
    let symbols = fixture.authoring.symbols();
    let member = symbols
        .variables
        .iter()
        .find(|v| v.scope == Scope::Class(copy));
    let member = member.ok_or("missing copied member")?.id;
    let function = symbols.functions.iter().find(|f| f.owner == Some(copy));
    let graph = function.ok_or("missing copied function")?.graph;
    let session = fixture
        .authoring
        .session(graph)
        .ok_or("missing copied body")?;
    let mut kinds = session.graph().nodes().map(|node| node.kind());
    assert!(kinds.any(|kind| kind == Kind::Get(member)));
    assert_ne!(member, health);
    Ok(())
}

#[test]
fn an_import_is_identified_by_document_and_declaration() -> Outcome {
    let mut fixture = Fixture::new()?;
    let import = Refactor::Import {
        document: DocumentId::new(99),
        symbol: SymbolId::new(4),
        name: "Inventory".into(),
    };
    let id = fixture.declare(&import)?;
    let variable = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Object(id),
    })?;
    let value = fixture.authoring.symbols().variable(variable);
    assert_eq!(value.map(|v| v.ty()), Some(DataType::Object(id)));
    assert!(matches!(
        fixture.authoring.plan(&import),
        Err(StructureError::InvalidImport)
    ));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}
