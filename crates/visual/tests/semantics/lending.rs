//! Types, macros and functions of one document used by another: taken with
//! everything they need, kept apart from what the document declares itself,
//! and taken again after they changed.

use crate::engine::{catalog, offered};
use crate::support::{Fixture, Made, Outcome, field, port};
use visual::authoring::{CaseDraft, Code, Refactor, StructureError, TunnelDraft};
use visual::graph::{DataType, GraphError, Kind, Literal, Pin, SymbolId};
use visual::semantic::{Carries, Origin, Shape};

/// A document with `Team { Red }`, `Damage { amount, team }`, a macro that
/// takes a `Damage` and gives its amount, and a function of no class.
struct Lender {
    fixture: Fixture,
    team: SymbolId,
    damage: SymbolId,
    amount: SymbolId,
    weigh: SymbolId,
}

fn carried(id: Option<SymbolId>, name: &str, value: Literal) -> TunnelDraft {
    TunnelDraft {
        id,
        name: name.into(),
        carries: Carries::Data(value),
    }
}

fn zero(fixture: &Fixture, ty: DataType) -> Literal {
    fixture
        .authoring
        .symbols()
        .conform(&Literal::default_of(ty))
}

fn lender() -> Made<Lender> {
    let mut fixture = Fixture::numbered(40)?;
    let team = fixture.declare(&Refactor::CreateEnumeration)?;
    fixture.rename(team, "Team")?;
    let red = CaseDraft {
        id: None,
        name: "Red".into(),
    };
    let cases = vec![red];
    fixture.plan_commit(&Refactor::SetCases { id: team, cases })?;
    let damage = fixture.declare(&Refactor::CreateStructure)?;
    fixture.rename(damage, "Damage")?;
    let side = zero(&fixture, DataType::Enum(team));
    let fields = vec![field("amount", Literal::Integer(3)), field("side", side)];
    fixture.plan_commit(&Refactor::SetFields { id: damage, fields })?;
    let symbols = fixture.authoring.symbols();
    let held = symbols.structure(damage).ok_or("no structure")?;
    let amount = held.fields.first().ok_or("no field")?.id;
    let whole = zero(&fixture, DataType::Struct(damage));

    let outcome = fixture.plan_commit(&Refactor::CreateMacro)?;
    let weigh = outcome.symbol.ok_or("no macro")?;
    let graph = outcome.graph.ok_or("no body")?;
    let renamed = fixture.authoring.rename_graph(graph, "Weigh");
    renamed.map_err(|error| error.message())?;
    fixture.plan_commit(&Refactor::SetTunnels {
        id: weigh,
        inputs: vec![carried(None, "hit", whole)],
        outputs: vec![carried(None, "weight", Literal::Integer(0))],
    })?;
    let symbols = fixture.authoring.symbols();
    let item = symbols.expansion(weigh).ok_or("no macro")?;
    let graph = item.graph;
    let given = item.inputs.first().ok_or("no input")?.id;
    let out = item.outputs.first().ok_or("no output")?.id;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let node = |kind| {
        let mut nodes = session.graph().nodes();
        Some(nodes.find(|node| node.kind() == kind)?.id())
    };
    let entry = node(Kind::Inputs(weigh)).ok_or("no entry")?;
    let exit = node(Kind::Outputs(weigh)).ok_or("no exit")?;
    let parts = fixture.place_in(graph, Kind::Break(damage), 200)?;
    let from = (entry, Pin::Port(given));
    fixture.connect_in(graph, from, (parts, Pin::Value))?;
    let from = (parts, Pin::Port(amount));
    fixture.connect_in(graph, from, (exit, Pin::Port(out)))?;

    let free = fixture.declare(&Refactor::CreateFunction)?;
    let held = fixture.authoring.symbols().function(free);
    let graph = held.ok_or("no function")?.graph;
    let renamed = fixture.authoring.rename_graph(graph, "strongest");
    renamed.map_err(|error| error.message())?;
    let whole = zero(&fixture, DataType::Struct(damage));
    fixture.plan_commit(&Refactor::SetSignature {
        id: free,
        inputs: vec![port(None, "hit", whole)],
        outputs: Vec::new(),
    })?;
    Ok(Lender {
        fixture,
        team,
        damage,
        amount,
        weigh,
    })
}

fn borrow(to: &mut Fixture, from: &Fixture, id: SymbolId) -> Made<SymbolId> {
    let loans = from
        .authoring
        .lend(&[id])
        .map_err(StructureError::message)?;
    to.declare(&Refactor::Borrow(Box::new(loans)))
}

fn again(to: &Fixture, from: &Fixture, id: SymbolId) -> Made<Option<StructureError>> {
    let loans = from
        .authoring
        .lend(&[id])
        .map_err(StructureError::message)?;
    Ok(to.authoring.plan(&Refactor::Borrow(Box::new(loans))).err())
}

fn findings(of: &Fixture, open: Option<&Fixture>) -> Vec<(Code, Option<SymbolId>)> {
    let found = of.authoring.diagnostics_with(|_| Some(&open?.authoring));
    let found = found.iter().filter(|found| {
        matches!(
            found.code,
            Code::StaleImport | Code::MissingImport | Code::UnavailableImport
        )
    });
    found.map(|found| (found.code, found.symbol)).collect()
}

#[test]
fn a_macro_arrives_with_the_types_it_needs_and_is_kept_as_anothers() -> Outcome {
    let lender = lender()?;
    let mut fixture = Fixture::numbered(41)?;
    let weigh = borrow(&mut fixture, &lender.fixture, lender.weigh)?;
    let symbols = fixture.authoring.symbols();
    let names: Vec<&str> = symbols.structures.iter().map(|held| &*held.name).collect();
    assert_eq!(names, ["Damage"]);
    assert_eq!(symbols.enumerations.len(), 1);
    let damage = symbols.structures.first().ok_or("no structure")?.id;
    let origin = |symbol| {
        Some(Origin {
            document: lender.fixture.authoring.id(),
            symbol,
        })
    };
    assert_eq!(symbols.origin(damage), origin(lender.damage));
    assert_eq!(symbols.origin(weigh), origin(lender.weigh));
    let amount = symbols
        .structure(damage)
        .and_then(|held| held.fields.first());
    let amount = amount.ok_or("no field")?.id;
    assert_eq!(symbols.origin(amount), origin(lender.amount));
    let graph = symbols.expansion(weigh).ok_or("no macro")?.graph;
    assert_eq!(fixture.nodes_in(graph), 3);
    assert_eq!(fixture.links_in(graph), 2);

    let used = fixture.place(Kind::Expand(weigh))?;
    assert_eq!((fixture.inputs(used), fixture.outputs(used)), (1, 1));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    assert!(findings(&fixture, Some(&lender.fixture)).is_empty());
    assert_eq!(
        again(&fixture, &lender.fixture, lender.weigh)?,
        Some(GraphError::NoChange.into())
    );
    Ok(())
}

#[test]
fn what_another_document_declares_is_not_changed_here() -> Outcome {
    let lender = lender()?;
    let mut fixture = Fixture::numbered(41)?;
    let weigh = borrow(&mut fixture, &lender.fixture, lender.weigh)?;
    let symbols = fixture.authoring.symbols();
    let damage = symbols.structures.first().ok_or("no structure")?.id;
    let team = symbols.enumerations.first().ok_or("no enumeration")?.id;
    let graph = symbols.expansion(weigh).ok_or("no macro")?.graph;
    let fields = Vec::new();
    let cases = Vec::new();
    let (inputs, outputs) = (Vec::new(), Vec::new());
    let changes = [
        Refactor::SetFields { id: damage, fields },
        Refactor::SetCases { id: team, cases },
        Refactor::SetTunnels {
            id: weigh,
            inputs,
            outputs,
        },
        Refactor::Rename {
            id: damage,
            name: "Mine".into(),
        },
    ];
    for change in changes {
        let refused = fixture.authoring.plan(&change).err();
        assert_eq!(
            refused,
            Some(StructureError::DeclaredElsewhere),
            "{change:?}"
        );
    }
    assert!(fixture.place_in(graph, Kind::AddInteger, 0).is_err());
    assert!(fixture.authoring.is_borrowed(graph));
    assert!(fixture.authoring.rename_graph(graph, "Mine").is_err());
    // A copy is the document's own.
    let copy = fixture.declare(&Refactor::Duplicate(weigh))?;
    assert!(!fixture.authoring.symbols().is_foreign(copy));
    Ok(())
}

#[test]
fn a_change_where_it_is_declared_is_told_and_taken_keeping_identities() -> Outcome {
    let mut lender = lender()?;
    let mut fixture = Fixture::numbered(41)?;
    let weigh = borrow(&mut fixture, &lender.fixture, lender.weigh)?;
    let used = fixture.place(Kind::Expand(weigh))?;
    let damage = fixture.authoring.symbols().structures.first();
    let damage = damage.ok_or("no structure")?.clone();

    let side = zero(&lender.fixture, DataType::Enum(lender.team));
    let held = lender.fixture.authoring.symbols().structure(lender.damage);
    let team = held
        .and_then(|held| held.fields.last())
        .ok_or("no field")?
        .id;
    let fields = vec![
        port(Some(team), "side", side),
        field("critical", Literal::Boolean(true)),
        port(Some(lender.amount), "points", Literal::Integer(4)),
    ];
    let id = lender.damage;
    lender
        .fixture
        .plan_commit(&Refactor::SetFields { id, fields })?;
    let found = findings(&fixture, Some(&lender.fixture));
    assert!(
        found.contains(&(Code::StaleImport, Some(damage.id))),
        "{found:?}"
    );
    assert!(
        found.contains(&(Code::StaleImport, Some(weigh))),
        "{found:?}"
    );
    assert!(!findings(&fixture, None).is_empty());

    let before = fixture.snapshot()?;
    assert_eq!(borrow(&mut fixture, &lender.fixture, lender.weigh)?, weigh);
    let now = fixture.authoring.symbols().structure(damage.id);
    let now = now.ok_or("no structure")?;
    let names: Vec<&str> = now.fields.iter().map(|held| &*held.name).collect();
    assert_eq!(names, ["side", "critical", "points"]);
    assert_eq!(
        now.fields.last().map(|held| held.id),
        damage.fields.first().map(|held| held.id)
    );
    assert_eq!(fixture.outputs(used), 1, "the use stays");
    assert!(findings(&fixture, Some(&lender.fixture)).is_empty());
    fixture.undo()?;
    assert_eq!(fixture.snapshot()?.symbols, before.symbols);
    assert_eq!(fixture.snapshot()?.graphs, before.graphs);

    let id = lender.weigh;
    lender.fixture.plan_commit(&Refactor::Delete(id))?;
    let found = findings(&fixture, Some(&lender.fixture));
    assert!(
        found.contains(&(Code::MissingImport, Some(weigh))),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn the_functions_of_a_document_arrive_with_their_types_and_need_no_object() -> Outcome {
    let mut lender = lender()?;
    // One that needs no type, stated after the one that waits for one.
    let rest = lender.fixture.declare(&Refactor::CreateFunction)?;
    let held = lender.fixture.authoring.symbols().function(rest);
    let graph = held.ok_or("no function")?.graph;
    let renamed = lender.fixture.authoring.rename_graph(graph, "weakest");
    renamed.map_err(|error| error.message())?;
    let mut fixture = Fixture::numbered(41)?;
    let document = lender.fixture.authoring.id();
    let name = "Combat".into();
    let id = fixture.declare(&Refactor::ImportLibrary { document, name })?;
    assert!(!fixture.authoring.symbols().is_class(id));
    let open = |_| Some(&lender.fixture.authoring);
    let plain = fixture
        .authoring
        .interface_of(id, open)
        .ok_or("no interface")?;
    let update = |interface| Refactor::UpdateImport { id, interface };
    fixture.plan_commit(&update(plain))?;
    let import = fixture.authoring.symbols().import(id).ok_or("no import")?;
    assert_eq!(import.members.len(), 1);
    assert_eq!(import.withheld.as_slice(), [Box::from("strongest")]);

    let whole = fixture.authoring.interface_with_types(id, open);
    fixture.plan_commit(&update(whole.ok_or("no interface")?))?;
    let import = fixture.authoring.symbols().import(id).ok_or("no import")?;
    assert!(import.withheld.is_empty());
    // What waited for its type stands where its document states it, so the
    // same interface is held when it is asked for again.
    let names: Vec<&str> = import.members.iter().map(|held| &*held.name).collect();
    assert_eq!(names, ["strongest", "weakest"]);
    let again = fixture.authoring.interface_of(id, open);
    assert!(again.ok_or("no interface")?.matches(import));
    let member = import.members.first().ok_or("no member")?.id;
    assert_eq!(fixture.authoring.symbols().structures.len(), 1);
    let call = fixture.place(Kind::Call(member))?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let node = session.graph().node(call).ok_or("no call")?;
    assert!(node.inputs().iter().all(|pin| pin.pin != Pin::Target));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    assert!(findings(&fixture, Some(&lender.fixture)).is_empty());
    Ok(())
}

/// The class `fixture` calls a body of the engine, taken if it was not.
fn body(fixture: &mut Fixture) -> Made<SymbolId> {
    let catalog = catalog().ok_or("the engine is not well formed")?;
    let offer = offered(&catalog, "CharacterBody2D", "move_and_slide")?;
    fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let mut natives = fixture.authoring.symbols().natives.iter();
    let body = natives.find(|held| &*held.name == "CharacterBody2D");
    Ok(body.ok_or("the class was not taken")?.id)
}

/// A class of the engine is known by name alone, so what waits for a type has to
/// bring along the ones this document already has.
#[test]
fn what_waits_for_a_type_may_start_from_a_class_of_the_engine_held_here() -> Outcome {
    let mut lender = lender()?;
    let theirs = body(&mut lender.fixture)?;
    let mut functions = lender.fixture.authoring.symbols().functions.iter();
    let free = functions.find(|held| held.owner.is_none());
    let free = free.ok_or("no function")?.id;
    let whole = zero(&lender.fixture, DataType::Struct(lender.damage));
    let target = Literal::Absent(DataType::Object(theirs));
    lender.fixture.plan_commit(&Refactor::SetSignature {
        id: free,
        inputs: vec![port(None, "hit", whole), port(None, "target", target)],
        outputs: Vec::new(),
    })?;
    let mut fixture = Fixture::numbered(41)?;
    body(&mut fixture)?;
    let document = lender.fixture.authoring.id();
    let name = "Combat".into();
    let id = fixture.declare(&Refactor::ImportLibrary { document, name })?;
    let open = |_| Some(&lender.fixture.authoring);
    let whole = fixture.authoring.interface_with_types(id, open);
    let interface = whole.ok_or("no interface")?;
    fixture.plan_commit(&Refactor::UpdateImport { id, interface })?;
    let import = fixture.authoring.symbols().import(id).ok_or("no import")?;
    assert!(import.withheld.is_empty());
    assert_eq!(fixture.authoring.symbols().natives.len(), 1);
    assert!(findings(&fixture, Some(&lender.fixture)).is_empty());
    Ok(())
}

#[test]
fn a_constant_taken_from_a_document_is_read_back() -> Outcome {
    let mut lender = Fixture::numbered(7)?;
    let limit = lender.declare(&Refactor::CreateConstant(DataType::Float))?;
    let mut fixture = Fixture::numbered(41)?;
    let document = lender.authoring.id();
    let name = "Combat".into();
    let id = fixture.declare(&Refactor::ImportLibrary { document, name })?;
    let open = |_| Some(&lender.authoring);
    let interface = fixture.authoring.interface_of(id, open);
    let interface = interface.ok_or("no interface")?;
    fixture.plan_commit(&Refactor::UpdateImport { id, interface })?;
    let import = fixture.authoring.symbols().import(id).ok_or("no import")?;
    let member = import.members.first().ok_or("no member")?;
    assert_eq!(member.origin.symbol, limit);
    assert!(matches!(member.shape, Shape::Constant(_)));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}
