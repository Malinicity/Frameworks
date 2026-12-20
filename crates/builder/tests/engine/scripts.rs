//! Classes written in GDScript used from a graph: their signatures as the
//! engine states them, what the author states when nobody does, and calls in
//! both directions.

use crate::support::{Fixture, Made, Outcome, port};
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{Profile, install, refresh_scripts, stored_scripts};
use compiler::{Input, Reason, compile};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Refactor, Usage, Use};
use visual::catalog::{Availability, Catalog, Form, Owner};
use visual::document::GraphId;
use visual::graph::{
    DataType, Kind, Listen, Literal, NodeId, Pin, Position, Refer, SymbolId, Tie, ValueType,
};
use visual::semantic::{Dispatch, NativeSort};

const ENEMY: &str = r#"class_name Enemy
extends Node2D

signal hurt(amount: int)
enum Mood { CALM, ANGRY }
const LIMIT = 12
var health: int = 30
var mood: Mood = Mood.CALM
var secret = "imp"

func strike(amount: int, times: int = 2) -> int:
	health -= amount * times
	hurt.emit(amount)
	return health

func turn(list: Array[String]) -> Array[String]:
	list.reverse()
	return list

func mix(a, b = "x"):
	return str(a, b)

func lies():
	return Vector2.ZERO

func friend(other: Enemy) -> Enemy:
	return other

static func twice(value: int) -> int:
	return value * 2

func increment(value: int) -> int:
	return value + 1

func _ready():
	pass
"#;

const BOSS: &str =
    "extends Enemy\nfunc yell(times: int) -> String:\n\treturn \"ha\".repeat(times)\n";
const BROKEN: &str = "extends Nothing\nfunc a(:\n";

const PLAY: &str = r#"extends SceneTree

func words(items) -> Array[String]:
	var all: Array[String] = []
	all.assign(items)
	return all

func _initialize():
	var enemy = load("res://enemy.gd").new()
	var boss = load("res://foes/boss.gd").new()
	var plain = Node2D.new()
	var hunter = load("res://hunter.gd").new()
	print("STATIC ", hunter.doubles(21), " ", hunter.bumps(21, enemy))
	print("STRIKE ", hunter.hunt(enemy, 3), " ", hunter.hunt(boss, 4), " ", hunter.hunt(plain, 4), " ", hunter.hunt(null, 4))
	print("IS ", hunter.knows(enemy), hunter.knows(boss), hunter.knows(plain))
	hunter.heal(99, boss)
	print("HEALTH ", hunter.look(boss), " ", boss.health)
	print("TURN ", hunter.turns(words(["a", "b", "c"]), enemy))
	print("MIX ", hunter.mixes(7, "!", enemy))
	print("LIES [", hunter.lied(enemy), "]")
	print("FRIEND ", hunter.friends(boss, enemy) == boss)
	print("YELL ", hunter.yells(3, boss), "[", hunter.yells(3, plain), "]")
	hunter.join(enemy, hunter)
	enemy.strike(5)
	print("HEARD ", hunter.heard)
	var bare = Hunter.new()
	print("GUESS ", hunter.asks(4), " ", hunter.guess(5), " ", bare.asks(4), " ", bare.guess(5))
	enemy.free()
	quit()
"#;

/// The script extends the class of the document, and replaces a function.
const HUNTER: &str = r#"extends Hunter
var heard = []
func _hear(amount: int) -> void:
	heard.append(amount)
func _guess(amount: int) -> int:
	return amount * 10
"#;

fn write(project: &Path) -> Outcome {
    fs::create_dir_all(project.join("foes"))?;
    fs::write(project.join("enemy.gd"), ENEMY)?;
    fs::write(project.join("foes/boss.gd"), BOSS)?;
    Ok(())
}

/// What the engine says of the scripts of a project made for it.
fn scripts(known: &Catalog) -> Made<Catalog> {
    let project = catalog::root().join("project");
    fs::create_dir_all(&project)?;
    launch::clear(&project)?;
    launch::prepare(&project, "extends SceneTree\n")?;
    write(&project)?;
    fs::write(project.join("broken.gd"), BROKEN)?;
    let mut scan = Command::new(launch::godot()?);
    scan.arg("--headless")
        .arg("--path")
        .arg(&project)
        .arg("--import");
    scan.output()?;
    let cancel = AtomicBool::new(false);
    let root = catalog::root();
    let found = refresh_scripts(&root, None, (&project, &[]), known, &cancel)?;
    assert_eq!(found.broken, ["res://broken.gd"]);
    let kept = stored_scripts(&root, &project).ok_or("nothing was kept")?;
    assert!(kept == found.catalog, "what was kept is not what was found");
    Ok(kept)
}

struct Work {
    fixture: Fixture,
    catalog: Catalog,
    hunter: SymbolId,
}

impl Work {
    fn values(&self, kind: Kind, gives: bool) -> Made<Vec<(Pin, DataType)>> {
        let name = |graph| self.fixture.authoring.name(graph);
        let contract = self.fixture.authoring.symbols().contract(kind, name);
        let contract = contract.ok_or("no contract")?;
        let pins = if gives {
            contract.outputs()
        } else {
            contract.inputs()
        };
        let data = pins.iter().filter_map(|spec| match spec.ty {
            ValueType::Data(ty) => Some((spec.pin, ty)),
            _ => None,
        });
        Ok(data.collect())
    }

    /// A method that does what `kind` does with what it is given.
    fn wrap(&mut self, name: &str, kind: Kind) -> Outcome {
        let (takes, gives) = (self.values(kind, false)?, self.values(kind, true)?);
        let mut at = 0;
        let mut ports = |list: &[(Pin, DataType)]| -> Vec<_> {
            let each = list.iter().map(|(_, ty)| {
                at += 1;
                let name = ["a", &at.to_string()].concat();
                port(&name, Literal::default_of(*ty))
            });
            each.collect()
        };
        let (inputs, outputs) = (ports(&takes), ports(&gives));
        let work = &mut self.fixture;
        let mut body = work.method(self.hunter, name, inputs, outputs)?;
        let graph = body.graph;
        let node = work.place_in(graph, kind)?;
        for (at, (pin, _)) in takes.iter().enumerate() {
            let given = work.port_of(body.id, true, at)?;
            work.connect_in(graph, (body.entry, given), (node, *pin))?;
        }
        let ret = work.returns(&mut body)?;
        for (at, (pin, _)) in gives.iter().enumerate() {
            let out = work.port_of(body.id, false, at)?;
            work.connect_in(graph, (node, *pin), (ret, out))?;
        }
        let steps = work.authoring.session(graph).and_then(|held| {
            let node = held.graph().node(node)?;
            node.input_type(Pin::Enter)
        });
        let from = if steps.is_some() {
            work.connect_in(graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
            node
        } else {
            body.entry
        };
        work.connect_in(graph, (from, Pin::Next), (ret, Pin::Enter))
    }

    /// Take `name` of `owner` as a node of a body of its own would.
    fn uses(&mut self, (owner, name): (&str, &str), usage: Usage) -> Made<Kind> {
        let signal = matches!(usage, Usage::Listen(_));
        let wanted = |form: &Form| matches!(form, Form::Signal { .. }) == signal;
        let found = self.catalog.member(owner, name, wanted);
        let (owner, entry) = found.ok_or_else(|| ["no ", name].concat())?;
        assert_eq!(entry.availability, Availability::Available, "{name}");
        let offer = self.catalog.offer(owner, entry).ok_or("not offered")?;
        let scratch = self
            .fixture
            .method(self.hunter, &["use_", name].concat(), vec![], vec![])?;
        let graph: GraphId = scratch.graph;
        let position = Position::new(0, 900);
        let made = self.fixture.commit(&Refactor::Use(Box::new(Use {
            offer,
            usage,
            graph,
            position,
            wire: None,
        })))?;
        let id = made.symbol.ok_or("no member")?;
        let session = self.fixture.authoring.session(graph).ok_or("no body")?;
        let mut kinds = session.graph().nodes().map(|node| node.kind());
        let kind = kinds.find(|kind| kind.mentions().any(|held| held == id));
        let kind = kind.ok_or("no node")?;
        drop(kinds);
        self.fixture.commit(&Refactor::DeleteFunction(scratch.id))?;
        Ok(kind)
    }
}

/// Strikes what it is given when it turns out to be an enemy.
fn hunts(work: &mut Work, (node, enemy): (SymbolId, SymbolId), strike: Kind) -> Outcome {
    let takes = vec![
        port("what", Literal::Null(node)),
        port("amount", Literal::Integer(0)),
    ];
    let gives = vec![port("left", Literal::Integer(0))];
    let held = &mut work.fixture;
    let mut body = held.method(work.hunter, "hunt", takes, gives)?;
    let graph = body.graph;
    let cast = held.place_in(graph, Kind::Refer(Refer::Cast(node, enemy)))?;
    let call = held.place_in(graph, strike)?;
    let (what, amount) = (
        held.port_of(body.id, true, 0)?,
        held.port_of(body.id, true, 1)?,
    );
    held.connect_in(graph, (body.entry, what), (cast, Pin::Value))?;
    held.connect_in(graph, (cast, Pin::Result), (call, Pin::Target))?;
    let (first, left) = member_ports(held, strike)?;
    held.connect_in(graph, (body.entry, amount), (call, first))?;
    held.connect_in(graph, (body.entry, Pin::Next), (cast, Pin::Enter))?;
    held.connect_in(graph, (cast, Pin::Next), (call, Pin::Enter))?;
    let out = held.port_of(body.id, false, 0)?;
    let ret = held.returns(&mut body)?;
    held.connect_in(graph, (call, left), (ret, out))?;
    held.connect_in(graph, (call, Pin::Next), (ret, Pin::Enter))?;
    let missed: NodeId = held.literal_in(graph, Literal::Integer(-1))?;
    let ret = held.returns(&mut body)?;
    held.connect_in(graph, (missed, Pin::Value), (ret, out))?;
    held.connect_in(graph, (cast, Pin::False), (ret, Pin::Enter))
}

/// A function that gives back what it takes unless a script has a better one,
/// and another that asks it.
fn guesses(work: &mut Work) -> Outcome {
    let number = |name| vec![port(name, Literal::Integer(0))];
    let hunter = work.hunter;
    let held = &mut work.fixture;
    let mut guess = held.method(hunter, "guess", number("amount"), number("said"))?;
    let ret = held.returns(&mut guess)?;
    let (takes, gives) = (
        held.port_of(guess.id, true, 0)?,
        held.port_of(guess.id, false, 0)?,
    );
    held.connect_in(guess.graph, (guess.entry, takes), (ret, gives))?;
    held.connect_in(guess.graph, (guess.entry, Pin::Next), (ret, Pin::Enter))?;
    held.commit(&Refactor::SetDispatch {
        id: guess.id,
        dispatch: Dispatch::Scripts,
    })?;
    let mut asks = held.method(hunter, "asks", number("amount"), number("said"))?;
    let call = held.place_in(asks.graph, Kind::Call(guess.id))?;
    let ret = held.returns(&mut asks)?;
    let (given, said) = (
        held.port_of(asks.id, true, 0)?,
        held.port_of(asks.id, false, 0)?,
    );
    held.connect_in(asks.graph, (asks.entry, given), (call, takes))?;
    held.connect_in(asks.graph, (call, gives), (ret, said))?;
    held.connect_in(asks.graph, (asks.entry, Pin::Next), (call, Pin::Enter))?;
    held.connect_in(asks.graph, (call, Pin::Next), (ret, Pin::Enter))
}

/// The first port a member takes and the one it gives.
fn member_ports(fixture: &Fixture, kind: Kind) -> Made<(Pin, Pin)> {
    let Kind::Call(id) = kind else {
        return Err("not a call".into());
    };
    let found = fixture.authoring.symbols().native_member(id);
    let (_, member) = found.ok_or("no member")?;
    let visual::semantic::Shape::Function {
        inputs, outputs, ..
    } = &member.shape
    else {
        return Err("not a function".into());
    };
    let first = inputs.first().ok_or("no input")?;
    let given = outputs.first().ok_or("no result")?;
    Ok((Pin::Port(first.port.id), Pin::Port(given.port.id)))
}

/// The same signature with `open` where nobody says a type.
fn retype(fixture: &mut Fixture, kind: Kind, types: (&[DataType], Option<DataType>)) -> Outcome {
    let Kind::Call(id) = kind else {
        return Err("not a call".into());
    };
    let found = fixture.authoring.symbols().native_member(id);
    let (_, member) = found.ok_or("no member")?;
    let visual::semantic::Shape::Function {
        inputs, outputs, ..
    } = &member.shape
    else {
        return Err("not a function".into());
    };
    let stated = |held: &visual::semantic::TakenPort, ty: DataType| visual::authoring::PortDraft {
        id: Some(held.port.id),
        name: String::from(&*held.port.name),
        default: Literal::default_of(ty),
    };
    let inputs = inputs.iter().zip(types.0);
    let inputs = inputs.map(|(held, ty)| stated(held, *ty)).collect();
    let outputs = outputs.iter().zip(types.1);
    let outputs = outputs.map(|(held, ty)| stated(held, ty)).collect();
    fixture.commit(&Refactor::SetSignature {
        id,
        inputs,
        outputs,
    })?;
    Ok(())
}

/// `catalog` with the class `name` changed by `change`, or without it.
fn with_class(catalog: &Catalog, name: &str, change: Option<&dyn Fn(&mut Owner)>) -> Made<Catalog> {
    let mut owners = catalog.owners().to_vec();
    let at = owners.iter().position(|held| &*held.name == name);
    let at = at.ok_or("no such class")?;
    match (change, owners.get_mut(at)) {
        (Some(change), Some(owner)) => change(owner),
        _ => drop(owners.remove(at)),
    }
    let domains = catalog.domains().to_vec();
    let changed = Catalog::new(catalog.engine(), owners, domains);
    Ok(changed.ok_or("not a catalog")?)
}

/// What a graph relies on of a script is compared with what the project says
/// when it is built.
fn checked_against_the_project(work: &Work) -> Outcome {
    let capture = || Input::capture(&work.fixture.authoring, |_| None);
    let refused = |catalog: &Catalog| {
        let input = capture().map_err(|told| told.all().first().map(|held| held.reason))?;
        input
            .agreeing_project(catalog)
            .map(drop)
            .map_err(|told| told.all().first().map(|held| held.reason))
    };
    assert!(capture()?.needs_project_catalog());
    assert_eq!(refused(&work.catalog), Ok(()));
    let moved = with_class(
        &work.catalog,
        "Enemy",
        Some(&|owner| {
            if let NativeSort::Script { path, .. } = &mut owner.sort {
                *path = "res://other.gd".into();
            }
        }),
    )?;
    assert_eq!(refused(&moved), Err(Some(Reason::NativeChanged)));
    let without: &dyn Fn(&mut Owner) =
        &|owner| owner.members.retain(|held| &*held.name != "strike");
    let lost = with_class(&work.catalog, "Enemy", Some(without))?;
    assert_eq!(refused(&lost), Err(Some(Reason::NativeGone)));
    let gone = with_class(&work.catalog, "Enemy", None)?;
    assert_eq!(refused(&gone), Err(Some(Reason::NativeGone)));
    typed_only(&work.catalog, &gone)
}

/// One that only asks what something is relies on the class too.
fn typed_only(catalog: &Catalog, gone: &Catalog) -> Outcome {
    let mut fixture = Fixture::new(0x9a3)?;
    let mut taken = |name| -> Made<SymbolId> {
        let offer = catalog.offer_class(name).ok_or("no class")?;
        fixture.declare(&Refactor::Take(Box::new(offer)))
    };
    let (node, enemy) = (taken("Node2D")?, taken("Enemy")?);
    let hunter = fixture.class("Guard")?;
    let mut work = Work {
        fixture,
        catalog: catalog.clone(),
        hunter,
    };
    work.wrap("knows", Kind::Refer(Refer::Is(node, enemy)))?;
    let capture = || Input::capture(&work.fixture.authoring, |_| None);
    assert!(capture()?.needs_project_catalog());
    assert!(capture()?.agreeing_project(catalog).is_ok());
    let refused = capture()?.agreeing_project(gone);
    let refused = refused
        .map(drop)
        .map_err(|told| told.all().first().map(|held| held.reason));
    assert_eq!(refused, Err(Some(Reason::NativeGone)));
    Ok(())
}

#[test]
fn a_graph_and_a_script_use_each_other() -> Outcome {
    let engine = catalog::catalog()?;
    let own = scripts(&engine)?;
    let enemy = own.owner("Enemy").ok_or("the script was not read")?;
    let said: Vec<&str> = enemy.members.iter().map(|held| &*held.name).collect();
    for name in [
        "hurt", "LIMIT", "health", "mood", "secret", "strike", "turn", "mix", "_ready",
    ] {
        assert!(said.contains(&name), "`{name}` is not in {said:?}");
    }
    let boss = own.owner("foes/boss.gd").ok_or("no second script")?;
    assert_eq!(boss.members.len(), 1, "it states only what is its own");

    let mut fixture = Fixture::new(0x9a1)?;
    let catalog = engine.joined(&own);
    for above in ["Enemy", "Node2D"] {
        assert!(catalog.inherits("foes/boss.gd", above), "{above}");
    }
    let offer = catalog.offer_class("Node2D").ok_or("no class")?;
    let node = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let hunter = fixture.class("Hunter")?;
    let mut work = Work {
        fixture,
        catalog,
        hunter,
    };
    let strike = work.uses(("Enemy", "strike"), Usage::Call)?;
    let enemy = work.fixture.authoring.symbols().native_named("Enemy");
    let enemy = enemy.ok_or("the script was not taken")?.id;
    hunts(&mut work, (node, enemy), strike)?;
    work.wrap("knows", Kind::Refer(Refer::Is(node, enemy)))?;
    for (name, member, usage) in [
        ("look", "health", Usage::Get),
        ("heal", "health", Usage::Set),
        ("turns", "turn", Usage::Call),
        ("friends", "friend", Usage::Call),
        ("lied", "lies", Usage::Call),
        // Called on the script, and on an instance of it.
        ("doubles", "twice", Usage::Call),
        ("bumps", "increment", Usage::Call),
    ] {
        let kind = work.uses(("Enemy", member), usage)?;
        work.wrap(name, kind)?;
    }
    let mix = work.uses(("Enemy", "mix"), Usage::Call)?;
    let types = [DataType::Integer, DataType::Text];
    retype(&mut work.fixture, mix, (&types, Some(DataType::Text)))?;
    work.wrap("mixes", mix)?;

    // Nobody says that a node yells: the author does.
    let yell = work.fixture.declare(&Refactor::Declare(node))?;
    let name = String::from("yell");
    work.fixture.commit(&Refactor::Rename { id: yell, name })?;
    work.fixture.commit(&Refactor::SetSignature {
        id: yell,
        inputs: vec![port("times", Literal::Integer(1))],
        outputs: vec![port("said", Literal::default_of(DataType::Text))],
    })?;
    work.wrap("yells", Kind::Call(yell))?;

    let takes = vec![port("amount", Literal::Integer(0))];
    let hear = work.fixture.method(hunter, "hear", takes, vec![])?;
    work.fixture.commit(&Refactor::SetDispatch {
        id: hear.id,
        dispatch: Dispatch::Scripts,
    })?;
    guesses(&mut work)?;
    let connect = Tie::Connect {
        deferred: false,
        once: false,
    };
    let Kind::Listen(link) = work.uses(("Enemy", "hurt"), Usage::Listen(connect))? else {
        return Err("no connection".into());
    };
    let method = Some(hear.id);
    work.wrap("join", Kind::Listen(Listen { method, ..link }))?;

    checked_against_the_project(&work)?;
    let input = Input::capture(&work.fixture.authoring, |_| None)?;
    let made = compile(&input.against(None))?;
    let project = repository().join("target/game-project-scripts");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    write(&project)?;
    fs::write(project.join("hunter.gd"), HUNTER)?;
    launch::prepare(&project, PLAY)?;
    let mut scan = Command::new(launch::godot()?);
    scan.arg("--headless")
        .arg("--path")
        .arg(&project)
        .arg("--import");
    scan.output()?;
    let printed = run(&project, PLAY)?;
    expect(
        &printed,
        &[
            "STATIC 42 22",
            "STRIKE 24 22 -1 -1",
            "IS truetruefalse",
            "HEALTH 99 99",
            "TURN [\"c\", \"b\", \"a\"]",
            "MIX 7!",
            "Frameworks fault WrongType",
            "LIES []",
            "FRIEND true",
            "YELL hahaha[]",
            "Frameworks fault MissingMethod",
            "HEARD [5]",
            "GUESS 40 50 4 5",
        ],
    );
    Ok(())
}
