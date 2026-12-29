//! User signals and nominal classes: what they declare, where their members
//! may be used and what moving them takes away.

use crate::engine::catalog;
use crate::support::{Fixture, Made, Outcome, field, port};
use visual::authoring::{Code, Inherited, Refactor, StructureError};
use visual::document::DocumentId;
use visual::graph::{
    DataType, Element, Gather, GraphError, Key, Kind, Listen, Literal, Pin, Position, Refer,
    Several, SymbolId,
};
use visual::semantic::{Purity, Receiver, Scope, SymbolError, Visibility};

#[test]
fn emit_and_handler_present_the_declared_parameters() -> Outcome {
    let mut fixture = Fixture::new()?;
    let signal = fixture.declare(&Refactor::CreateSignal { owner: None })?;
    fixture.rename(signal, "damage_received")?;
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

#[test]
fn a_class_starts_what_it_inherits_its_own_way_and_says_so_when_reopened() -> Outcome {
    let (mut fixture, base, derived) = stats()?;
    let scope = Scope::Class(base);
    let ty = DataType::Integer;
    let health = fixture.declare(&Refactor::CreateVariable { scope, ty })?;
    let start = |class, value| Refactor::SetStart {
        class,
        member: health,
        value,
    };
    fixture.plan_commit(&start(derived, Some(Literal::Integer(7))))?;
    let is_abstract = true;
    fixture.plan_commit(&Refactor::SetAbstract {
        class: base,
        is_abstract,
    })?;
    let symbols = fixture.authoring.symbols();
    assert_eq!(symbols.start(derived, health), Some(&Literal::Integer(7)));
    assert_eq!(symbols.start(base, health), Some(&Literal::Integer(0)));
    // Only what is inherited, and only with a value of its type.
    for refused in [
        start(base, Some(Literal::Integer(1))),
        start(derived, Some(Literal::Boolean(true))),
    ] {
        assert!(fixture.authoring.plan(&refused).is_err());
    }
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);

    // A change of type takes the value away, and undoing it brings it back.
    fixture.plan_commit(&Refactor::RetypeVariable {
        id: health,
        ty: DataType::Text,
    })?;
    let text = Literal::default_of(DataType::Text);
    let now = fixture.authoring.symbols().start(derived, health);
    assert_eq!(now, Some(&text));
    fixture.undo()?;
    let now = fixture.authoring.symbols().start(derived, health);
    assert_eq!(now, Some(&Literal::Integer(7)));
    Ok(())
}

#[test]
fn only_what_replaces_a_function_calls_the_one_it_replaces() -> Outcome {
    let (mut fixture, base, derived) = stats()?;
    let heal = method(&mut fixture, base, "heal")?;
    let parent = Kind::Parent(heal);
    let itself = Kind::Refer(Refer::Itself(base));
    let at = Position::new(0, 200);
    let main = visual::document::GraphId::new(0);
    for kind in [parent, itself] {
        let placed = fixture.authoring.place(main, kind, at);
        assert_eq!(placed, Err(GraphError::OutOfScope));
    }
    let inherited = Inherited::Known(heal);
    let class = derived;
    let made = fixture.plan_commit(&Refactor::Override { class, inherited })?;
    let graph = made.graph.ok_or("no body")?;
    for kind in [
        parent,
        itself,
        Kind::Refer(Refer::Valid(derived)),
        Kind::Refer(Refer::Is(base, derived)),
        Kind::Refer(Refer::Cast(base, derived)),
    ] {
        let placed = fixture.authoring.place(graph, kind, at);
        assert!(placed.map_err(GraphError::message)?.is_some());
    }
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    // What it replaces goes back to itself through no call of its own.
    let found = fixture.authoring.diagnostics();
    assert!(!found.iter().any(|held| held.code == Code::RecursiveCall));
    Ok(())
}

/// The first input a function states.
fn stated_port(fixture: &Fixture, function: SymbolId) -> Made<SymbolId> {
    let held = fixture.authoring.symbols().function(function);
    let port = held.and_then(|held| held.inputs.first());
    Ok(port.ok_or("no input")?.id)
}

#[test]
fn a_class_owes_what_its_interface_states() -> Outcome {
    let mut fixture = Fixture::new()?;
    let interface = fixture.declare(&Refactor::CreateInterface)?;
    let hurt = method(&mut fixture, interface, "hurt")?;
    let amount = port(None, "amount", Literal::Integer(0));
    fixture.plan_commit(&Refactor::SetSignature {
        id: hurt,
        inputs: vec![amount.clone()],
        outputs: Vec::new(),
    })?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let has = |has| Refactor::Implement {
        class,
        interface,
        has,
    };
    fixture.plan_commit(&has(true))?;
    let symbols = fixture.authoring.symbols();
    assert!(symbols.inherits(class, interface));
    assert!(!symbols.inherits(interface, class));
    let given = fixture.authoring.provider(class, hurt);
    let given = given.ok_or("it was not given the function")?;
    assert!(fixture.authoring.diagnostics().is_empty());
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);

    // A change of the interface leaves the class owing it until it is fixed.
    fixture.plan_commit(&Refactor::SetSignature {
        id: hurt,
        inputs: vec![amount.clone(), port(None, "again", Literal::Boolean(false))],
        outputs: Vec::new(),
    })?;
    let codes = |fixture: &Fixture| {
        let found = fixture.authoring.diagnostics().into_iter();
        found.map(|held| held.code).collect::<Vec<_>>()
    };
    assert_eq!(codes(&fixture), [Code::UnkeptInterface]);
    fixture.undo()?;
    assert!(codes(&fixture).is_empty());

    // Turning it on again brings the function it was given up to date, keeps
    // its identity and that of the port that stayed, and adds what is new.
    let ports = |fixture: &Fixture| {
        let held = fixture.authoring.symbols().function(given);
        let held = held.map(|held| held.inputs.iter());
        held.map(|held| held.map(|port| port.id).collect::<Vec<_>>())
    };
    let before = ports(&fixture).ok_or("no function")?;
    let kept = before.first().copied().ok_or("no input")?;
    fixture.plan_commit(&Refactor::SetSignature {
        id: hurt,
        inputs: vec![
            port(
                Some(stated_port(&fixture, hurt)?),
                "amount",
                Literal::Integer(0),
            ),
            port(None, "again", Literal::Boolean(false)),
        ],
        outputs: Vec::new(),
    })?;
    let heal = method(&mut fixture, interface, "heal")?;
    fixture.plan_commit(&has(true))?;
    assert!(codes(&fixture).is_empty());
    assert_eq!(fixture.authoring.provider(class, hurt), Some(given));
    assert!(fixture.authoring.provider(class, heal).is_some());
    let after = ports(&fixture).ok_or("no function")?;
    assert_eq!(after.len(), 2);
    assert_eq!(after.first(), Some(&kept));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    fixture.plan_commit(&Refactor::DeleteFunction(given))?;
    assert_eq!(codes(&fixture), [Code::UnkeptInterface]);
    fixture.plan_commit(&has(true))?;
    assert!(codes(&fixture).is_empty());

    // It states functions, and has nothing else of a class.
    let symbols = fixture.authoring.symbols();
    let graph = symbols.function(hurt).ok_or("no function")?.graph;
    fixture.place_in(graph, Kind::Branch, 300)?;
    assert_eq!(codes(&fixture), [Code::InterfaceBody]);
    let scope = Scope::Class(interface);
    let refused = [
        Refactor::CreateVariable {
            scope,
            ty: DataType::Integer,
        },
        Refactor::Reparent {
            class,
            base: Some(interface),
        },
        Refactor::SetVisibility {
            id: hurt,
            visibility: Visibility::Private,
        },
    ];
    for refactor in refused {
        assert!(fixture.authoring.plan(&refactor).is_err());
    }
    fixture.plan_commit(&has(false))?;
    let symbols = fixture.authoring.symbols();
    assert!(!symbols.inherits(class, interface));
    Ok(())
}

#[test]
fn a_static_function_is_called_without_an_object() -> Outcome {
    let (mut fixture, base, derived) = stats()?;
    let heal = method(&mut fixture, base, "heal")?;
    let call = fixture.place(Kind::Call(heal))?;
    // The arrival and, while it needs one, the object.
    assert_eq!(fixture.inputs(call), 2);
    let receiver = Receiver::Static;
    fixture.plan_commit(&Refactor::SetReceiver { id: heal, receiver })?;
    assert_eq!(fixture.inputs(call), 1);
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    // It runs as nobody, and nobody replaces it.
    let symbols = fixture.authoring.symbols();
    let graph = symbols.function(heal).ok_or("no function")?.graph;
    assert!(!symbols.runs_as(base, graph));
    let replaces = Refactor::Override {
        class: derived,
        inherited: Inherited::Known(heal),
    };
    assert!(fixture.authoring.plan(&replaces).is_err());
    fixture.undo()?;
    assert_eq!(fixture.inputs(call), 2);
    Ok(())
}

#[test]
fn a_signal_is_joined_only_to_a_function_that_takes_what_it_carries() -> Outcome {
    let (mut fixture, base, derived) = stats()?;
    let owner = Some(base);
    let signal = fixture.declare(&Refactor::CreateSignal { owner })?;
    let parameters = Vec::from([port(None, "by", Literal::Null(derived))]);
    let id = signal;
    fixture.plan_commit(&Refactor::SetParameters { id, parameters })?;
    let hear = method(&mut fixture, base, "hear")?;
    for link in Listen::of(signal) {
        fixture.place(Kind::Listen(link))?;
    }
    let codes = |fixture: &Fixture| {
        let found = fixture.authoring.diagnostics().into_iter();
        let found = found.map(|held| held.code);
        found.filter(|code| *code == Code::UnsuitedListener).count()
    };
    assert_eq!(codes(&fixture), 3, "no function was chosen");
    let [link, ..] = Listen::of(signal);
    let method = Some(hear);
    fixture.place(Kind::Listen(Listen { method, ..link }))?;
    assert_eq!(codes(&fixture), 4);
    let symbols = fixture.authoring.symbols();
    assert!(!symbols.answers(signal, hear));
    // An object of the derived class is one of the base.
    fixture.plan_commit(&Refactor::SetSignature {
        id: hear,
        inputs: Vec::from([port(None, "who", Literal::Null(base))]),
        outputs: Vec::new(),
    })?;
    assert_eq!(codes(&fixture), 3);
    assert!(fixture.authoring.symbols().answers(signal, hear));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn a_list_is_gone_over_only_with_a_pure_function_that_takes_its_items() -> Outcome {
    let (mut fixture, base, _) = stats()?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    let id = function;
    fixture.plan_commit(&Refactor::SetSignature {
        id,
        inputs: Vec::from([
            port(None, "item", Literal::Text(Box::default())),
            port(None, "limit", Literal::Integer(3)),
        ]),
        outputs: Vec::from([port(None, "out", Literal::Boolean(false))]),
    })?;
    let contract = |fixture: &Fixture, gather| {
        let symbols = fixture.authoring.symbols();
        symbols.contract(Kind::Gather(gather, id), |graph| {
            fixture.authoring.name(graph)
        })
    };
    assert!(contract(&fixture, Gather::Filter).is_none(), "it runs");
    let purity = Purity::Pure;
    fixture.plan_commit(&Refactor::SetPurity { id, purity })?;
    let filter = contract(&fixture, Gather::Filter).ok_or("no filter")?;
    let texts = DataType::List(Element::Text).value();
    let inputs: Vec<_> = filter.inputs().iter().map(|spec| spec.ty).collect();
    assert_eq!(inputs, [texts, DataType::Integer.value()]);
    let map = contract(&fixture, Gather::Map).ok_or("no map")?;
    let flags = DataType::List(Element::Boolean).value();
    assert!(map.outputs().iter().all(|spec| spec.ty == flags));
    assert!(contract(&fixture, Gather::Sort).is_none(), "no order");
    assert!(contract(&fixture, Gather::Reduce).is_none());
    fixture.place(Kind::Gather(Gather::Filter, id))?;
    fixture.place(Kind::Several(Several::List(Element::Integer, 3)))?;
    fixture.place(Kind::Several(Several::Text(2)))?;
    let hear = method(&mut fixture, base, "hear")?;
    fixture.place(Kind::Reference(hear))?;
    assert!(fixture.place(Kind::Several(Several::Text(0))).is_err());
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn members_that_keep_each_other_are_said() -> Outcome {
    let mut fixture = Fixture::new()?;
    let engine = catalog().ok_or("the engine is not well formed")?;
    let offer = engine.offer_class("RefCounted").ok_or("no class")?;
    let counted = Some(fixture.declare(&Refactor::Take(Box::new(offer)))?);
    let one = fixture.declare(&Refactor::CreateClass)?;
    let other = fixture.declare(&Refactor::CreateClass)?;
    for class in [one, other] {
        fixture.plan_commit(&Refactor::Reparent {
            class,
            base: counted,
        })?;
    }
    let said = |fixture: &Fixture| {
        let found = fixture.authoring.diagnostics();
        found.iter().any(|held| held.code == Code::CountedCycle)
    };
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(one),
        ty: DataType::Object(other),
    })?;
    assert!(!said(&fixture));
    let back = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(other),
        ty: DataType::Object(one),
    })?;
    assert!(said(&fixture));
    fixture.plan_commit(&Refactor::RetypeVariable {
        id: back,
        ty: DataType::Weak(one),
    })?;
    assert!(!said(&fixture));
    Ok(())
}

/// A document whose classes can extend the engine's counted class.
fn counting() -> Made<(Fixture, Option<SymbolId>)> {
    let mut fixture = Fixture::new()?;
    let engine = catalog().ok_or("the engine is not well formed")?;
    let offer = engine.offer_class("RefCounted").ok_or("no class")?;
    let counted = Some(fixture.declare(&Refactor::Take(Box::new(offer)))?);
    Ok((fixture, counted))
}

fn heir(fixture: &mut Fixture, base: Option<SymbolId>) -> Made<SymbolId> {
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.plan_commit(&Refactor::Reparent { class, base })?;
    Ok(class)
}

fn kept_by(fixture: &mut Fixture, class: SymbolId, ty: DataType) -> Made<SymbolId> {
    let scope = Scope::Class(class);
    fixture.declare(&Refactor::CreateVariable { scope, ty })
}

fn circles(fixture: &Fixture) -> Vec<Option<SymbolId>> {
    let found = fixture.authoring.diagnostics().into_iter();
    let said = found.filter(|held| held.code == Code::CountedCycle);
    said.map(|held| held.symbol).collect()
}

#[test]
fn a_record_that_holds_itself_is_looked_through() -> Outcome {
    let (mut fixture, counted) = counting()?;
    let owner = heir(&mut fixture, counted)?;
    let tree = fixture.declare(&Refactor::CreateStructure)?;
    let other = fixture.declare(&Refactor::CreateStructure)?;
    let many = DataType::List(Element::Struct(tree));
    fixture.plan_commit(&Refactor::SetFields {
        id: tree,
        fields: Vec::from([field("children", Literal::default_of(many))]),
    })?;
    let member = kept_by(&mut fixture, owner, DataType::Struct(tree))?;
    assert_eq!(circles(&fixture), []);
    // Each through the other, and behind a map inside a list.
    let lists = DataType::List(Element::Struct(other));
    let tables = DataType::Map(Key::Integer, Element::of(lists).ok_or("nested")?);
    let deep = DataType::List(Element::of(tables).ok_or("nested")?);
    fixture.plan_commit(&Refactor::SetFields {
        id: tree,
        fields: Vec::from([field("children", Literal::default_of(deep))]),
    })?;
    let back = DataType::List(Element::Struct(tree));
    fixture.plan_commit(&Refactor::SetFields {
        id: other,
        fields: Vec::from([field("back", Literal::default_of(back))]),
    })?;
    assert_eq!(circles(&fixture), []);
    let fields = |last| {
        Vec::from([
            field("back", Literal::default_of(back)),
            field("who", Literal::default_of(last)),
        ])
    };
    fixture.plan_commit(&Refactor::SetFields {
        id: other,
        fields: fields(DataType::Object(owner)),
    })?;
    assert_eq!(circles(&fixture), [Some(member)]);
    fixture.undo()?;
    fixture.plan_commit(&Refactor::SetFields {
        id: other,
        fields: fields(DataType::Weak(owner)),
    })?;
    assert_eq!(circles(&fixture), []);
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn a_member_of_a_base_can_hold_any_of_its_heirs() -> Outcome {
    let (mut fixture, counted) = counting()?;
    let first = heir(&mut fixture, counted)?;
    let second = heir(&mut fixture, counted)?;
    let one = heir(&mut fixture, Some(first))?;
    let two = heir(&mut fixture, Some(second))?;
    let from_first = kept_by(&mut fixture, first, DataType::Object(second))?;
    assert_eq!(circles(&fixture), []);
    // Only the heirs name each other: a `second` that is a `two` holds a
    // `first` that may be a `one`, which holds a `second`.
    let from_two = kept_by(&mut fixture, two, DataType::Object(first))?;
    let mut said = circles(&fixture);
    said.sort();
    assert_eq!(said, [Some(from_first), Some(from_two)]);
    fixture.plan_commit(&Refactor::RetypeVariable {
        id: from_two,
        ty: DataType::Object(one),
    })?;
    assert_eq!(circles(&fixture).len(), 2);
    // A class of its own holds itself without any other.
    let alone = heir(&mut fixture, counted)?;
    let itself = kept_by(&mut fixture, alone, DataType::Object(alone))?;
    assert!(circles(&fixture).contains(&Some(itself)));
    Ok(())
}

#[test]
fn an_object_of_a_class_without_an_interface_may_still_be_cast_to_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let engine = catalog().ok_or("the engine is not well formed")?;
    let offer = engine.offer_class("CharacterBody2D").ok_or("no class")?;
    let body = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let offer = engine.offer_class("Node").ok_or("no class")?;
    let node = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let interface = fixture.declare(&Refactor::CreateInterface)?;
    // Neither class has the interface; one that inherits from it may.
    for of in [node, body] {
        let cast = Kind::Refer(Refer::Cast(of, interface));
        let asks = Kind::Refer(Refer::Is(of, interface));
        fixture.place(cast)?;
        fixture.place(asks)?;
    }
    // Two classes that are not related stay apart.
    let offer = engine.offer_class("RefCounted").ok_or("no class")?;
    let counted = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let cast = Kind::Refer(Refer::Cast(counted, body));
    assert!(fixture.place(cast).is_err());
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}
