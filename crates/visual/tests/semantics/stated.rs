//! What an author says of objects whose members nobody else states, and what
//! is kept of the marks that left functions open to scripts.

use crate::engine::{self, catalog, entry, method, offered, pin, plain};
use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Authoring, Refactor, StructureError, Usage, Use};
use visual::catalog::{Catalog, Owner};
use visual::graph::{DataType, Kind, Literal, Position, SymbolId};
use visual::semantic::{Dispatch, NativeSort, Route};

/// The engine and one script of the game.
fn known() -> Made<Catalog> {
    let strike = method(
        Vec::from([pin("amount", plain(DataType::Integer))]),
        Some(plain(DataType::Integer)),
    );
    let lineage = ["Node2D", "CanvasItem", "Node", "Object"];
    let members = Vec::from([entry("strike", strike)]);
    let script = Owner {
        sort: NativeSort::Script {
            uid: "uid://enemy".into(),
            path: "res://enemy.gd".into(),
            engine: "Node2D".into(),
        },
        ..engine::class("Enemy", &lineage, members)
    };
    let own = Catalog::new("4.8", Vec::from([script]), Vec::new());
    let own = own.ok_or("the script is not well formed")?;
    let engine = catalog().ok_or("the engine is not well formed")?;
    Ok(engine.joined(&own))
}

fn take(fixture: &mut Fixture, owner: &str, name: &str) -> Made<SymbolId> {
    let wanted = Use {
        offer: offered(&known()?, owner, name)?,
        usage: Usage::Call,
        graph: fixture.main,
        position: Position::new(0, 0),
        wire: None,
    };
    let made = fixture.plan_commit(&Refactor::Use(Box::new(wanted)))?;
    Ok(made.symbol.ok_or("nothing was taken")?)
}

fn refused(fixture: &Fixture, change: &Refactor) -> Option<StructureError> {
    fixture.authoring.plan(change).err()
}

#[test]
fn a_script_is_kept_with_where_it_is_and_what_it_extends() -> Outcome {
    let mut fixture = Fixture::new()?;
    take(&mut fixture, "Enemy", "strike")?;
    let symbols = fixture.authoring.symbols();
    let enemy = symbols.native_named("Enemy").ok_or("no script")?;
    let NativeSort::Script { uid, path, engine } = &enemy.sort else {
        return Err("it is not held as a script".into());
    };
    assert_eq!(
        (&**uid, &**path, &**engine),
        ("uid://enemy", "res://enemy.gd", "Node2D")
    );
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn an_author_states_a_function_nobody_declares() -> Outcome {
    let mut fixture = Fixture::new()?;
    let strike = take(&mut fixture, "Enemy", "strike")?;
    let symbols = fixture.authoring.symbols();
    let enemy = symbols.native_named("Enemy").ok_or("no script")?.id;
    let yell = fixture.declare(&Refactor::Declare(enemy))?;
    fixture.rename(yell, "yell")?;
    let signature = |outputs| Refactor::SetSignature {
        id: yell,
        inputs: vec![port(None, "times", Literal::Integer(2))],
        outputs,
    };
    let said = |name| port(None, name, Literal::default_of(DataType::Text));
    let several = refused(&fixture, &signature(vec![said("a"), said("b")]));
    assert_eq!(several, Some(StructureError::SeveralResults));
    fixture.plan_commit(&signature(vec![said("said")]))?;
    let node = fixture.place(Kind::Call(yell))?;
    // The arrival, the object and what it takes; the way on and what it gives.
    assert_eq!((fixture.inputs(node), fixture.outputs(node)), (3, 2));
    let held = fixture.authoring.symbols().native_member(yell);
    let (_, held) = held.ok_or("it was not kept")?;
    assert_eq!((&*held.name, &held.route), ("yell", &Route::Stated));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);

    // What the engine or a script states is not the author's to change.
    let rename = |id| Refactor::Rename {
        id,
        name: String::from("hit"),
    };
    assert!(refused(&fixture, &rename(strike)).is_some());
    // Dropping the record the document keeps of it changes nothing of it.
    assert!(refused(&fixture, &Refactor::Delete(strike)).is_none());
    let other = Refactor::SetSignature {
        id: strike,
        inputs: Vec::new(),
        outputs: Vec::new(),
    };
    let wrong = refused(&fixture, &other);
    assert_eq!(wrong, Some(StructureError::DeclaredElsewhere));

    fixture.plan_commit(&Refactor::Delete(yell))?;
    assert!(fixture.authoring.symbols().native_member(yell).is_none());
    fixture.undo()?;
    assert!(fixture.authoring.symbols().native_member(yell).is_some());
    Ok(())
}

#[test]
fn a_value_the_engine_leaves_open_takes_the_type_its_author_says() -> Outcome {
    let mut fixture = Fixture::new()?;
    let set_meta = take(&mut fixture, "Object", "set_meta")?;
    let held = fixture.authoring.symbols().native_member(set_meta);
    let (_, held) = held.ok_or("it was not kept")?;
    let visual::semantic::Shape::Function { inputs, .. } = &held.shape else {
        return Err("it is not a function".into());
    };
    let ports = |types: [DataType; 2]| {
        let each = inputs
            .iter()
            .zip(types)
            .map(|(held, ty)| port(Some(held.port.id), &held.port.name, Literal::default_of(ty)));
        Refactor::SetSignature {
            id: set_meta,
            inputs: each.collect(),
            outputs: Vec::new(),
        }
    };
    // The name is the engine's: only the value is open.
    let wrong = ports([DataType::Text, DataType::Integer]);
    assert_eq!(
        refused(&fixture, &wrong),
        Some(StructureError::DeclaredElsewhere)
    );
    let right = ports([engine::NAME, DataType::Boolean]);
    fixture.plan_commit(&right)?;
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn a_mark_left_by_scripts_is_kept_and_can_only_be_turned_off() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateFunction)?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let owner = Some(class);
    fixture.plan_commit(&Refactor::SetOwner { id, owner })?;
    let set = |dispatch| Refactor::SetDispatch { id, dispatch };
    let open = refused(&fixture, &set(Dispatch::Scripts));
    assert_eq!(open, Some(StructureError::ScriptsRetired));
    // As a document saved while scripts could replace it.
    let mut data = fixture.snapshot()?;
    for function in &mut data.symbols.functions {
        function.dispatch = Dispatch::Scripts;
    }
    fixture.authoring = Authoring::restore(&data).map_err(|_| "it did not open")?;
    assert_eq!(fixture.reopened()?, data);
    let dispatch = |fixture: &Fixture| {
        let held = fixture.authoring.symbols().function(id);
        held.map(|held| held.dispatch)
    };
    assert_eq!(dispatch(&fixture), Some(Dispatch::Scripts));
    fixture.plan_commit(&set(Dispatch::Project))?;
    assert_eq!(dispatch(&fixture), Some(Dispatch::Project));
    fixture.undo()?;
    assert_eq!(dispatch(&fixture), Some(Dispatch::Scripts));
    Ok(())
}

/// The same script, moved and given another base: a new identity, lineage and
/// engine class under the name it had.
fn moved() -> Made<Catalog> {
    let strike = method(
        Vec::from([pin("amount", plain(DataType::Integer))]),
        Some(plain(DataType::Integer)),
    );
    let members = Vec::from([entry("strike", strike)]);
    let script = Owner {
        sort: NativeSort::Script {
            uid: "uid://again".into(),
            path: "res://foes/enemy.gd".into(),
            engine: "Node".into(),
        },
        ..engine::class("Enemy", &["Node", "Object"], members)
    };
    let own = Catalog::new("4.8", Vec::from([script]), Vec::new());
    let own = own.ok_or("the script is not well formed")?;
    let engine = catalog().ok_or("the engine is not well formed")?;
    Ok(engine.joined(&own))
}

#[test]
fn a_class_stated_otherwise_is_taken_again_under_its_identity() -> Outcome {
    let mut fixture = Fixture::new()?;
    let strike = take(&mut fixture, "Enemy", "strike")?;
    let held = fixture.authoring.symbols().native_named("Enemy");
    let before = held.ok_or("no script")?.id;
    assert!(fixture.authoring.restated(&known()?).is_empty());

    let offers = fixture.authoring.restated(&moved()?);
    assert_eq!(offers.len(), 1);
    fixture.plan_commit(&Refactor::UpdateNatives(offers))?;

    let symbols = fixture.authoring.symbols();
    assert_eq!(symbols.natives.len(), 1, "no second class of the name");
    let enemy = symbols.native_named("Enemy").ok_or("no script")?;
    assert_eq!(enemy.id, before);
    let NativeSort::Script { uid, engine, .. } = &enemy.sort else {
        return Err("it is not held as a script".into());
    };
    assert_eq!((&**uid, &**engine), ("uid://again", "Node"));
    assert!(
        symbols.native_member(strike).is_some(),
        "members keep theirs"
    );
    assert!(fixture.authoring.restated(&moved()?).is_empty());
    assert!(fixture.authoring.drifted(&moved()?).is_empty());
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}
