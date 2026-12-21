//! What a class makes for itself, in a running game: before it is ready, once
//! however often it is done, and never over what others made.

use crate::support::{Fixture, Function, Made, Outcome};
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, Origin, compile};
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::catalog::{Catalog, Form, GLOBAL};
use visual::graph::{Kind, Literal, NodeId, Pin, Refer, Service, SymbolId, ValueType};

const PLAY: &str = r#"extends SceneTree
func told(held):
	return held.get_children().map(func(one): return one.get_class() + ":" + one.name)
func _initialize():
	for kind in [Maker, Heir]:
		var held = kind.new()
		var mine = Node.new()
		mine.name = "Mine"
		held.add_child(mine)
		print("BEFORE ", told(held))
		held.Construction()
		print("ONCE ", told(held))
		held.Construction()
		print("AGAIN ", told(held), " ", held.size)
		root.add_child(held)
		print("ADDED ", held.is_node_ready())
		await process_frame
		print("READY ", told(held), " ", held.size)
		held.free()
	print("LEFT ", Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT))
	quit()
"#;

/// A node that a construction may not have, and whether it works on an object.
type Reaching<'c> = &'c dyn Fn(&mut Maker<'_>) -> Made<(Kind, Option<SymbolId>)>;

struct Maker<'f> {
    fixture: &'f mut Fixture,
    engine: &'f Catalog,
}

impl Maker<'_> {
    fn taken(&mut self, name: &str) -> Made<SymbolId> {
        let offer = self.engine.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    fn method(&mut self, class: &str, name: &str) -> Made<SymbolId> {
        let found = self
            .engine
            .member(class, name, |form| matches!(form, Form::Method { .. }));
        let (owner, member) = found.ok_or("no method")?;
        let offer = self.engine.offer(owner, member).ok_or("no offer")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    /// The first value a node takes besides the object it works on.
    fn given(&self, body: &Function, node: NodeId) -> Made<Pin> {
        let held = self.fixture.authoring.session(body.graph);
        let node = held.and_then(|held| held.graph().node(node));
        let mut pins = node.ok_or("no node")?.inputs().iter();
        let found =
            pins.find(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok(found.ok_or("it takes nothing")?.pin)
    }

    /// The function that makes the objects of `class`, as the editor adds it.
    fn construction(&mut self, class: SymbolId) -> Made<Function> {
        let made = self.fixture.commit(&Refactor::Construct(class))?;
        let graph = made.graph.ok_or("no graph")?;
        let id = made.symbol.ok_or("no function")?;
        let held = self.fixture.authoring.session(graph).ok_or("no body")?;
        let entry = held.graph().nodes().next().ok_or("no entry")?.id();
        Ok(Function {
            id,
            graph,
            entry,
            ret: None,
        })
    }

    /// Put `kind` after `last`.
    fn then(&mut self, body: &Function, last: NodeId, kind: Kind) -> Made<NodeId> {
        let node = self.fixture.place_in(body.graph, kind)?;
        self.fixture
            .connect_in(body.graph, (last, Pin::Next), (node, Pin::Enter))?;
        Ok(node)
    }
}

/// Declare `Body`, a physics body whose construction gives itself a shape:
/// neither draws anything, and the preview still has to show them.
fn bodied(make: &mut Maker<'_>, add: SymbolId) -> Made<()> {
    let base = make.taken("CharacterBody3D")?;
    let shape = make.taken("CollisionShape3D")?;
    let class = make.fixture.class("Body")?;
    make.fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let mut body = make.construction(class)?;
    let made = make.then(
        &body,
        body.entry,
        Kind::Service(Service::Create, Some(shape)),
    )?;
    let added = make.then(&body, made, Kind::Call(add))?;
    let this = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(class)))?;
    let call = make.given(&body, added)?;
    make.fixture
        .connect_in(body.graph, (this, Pin::Value), (added, Pin::Target))?;
    make.fixture
        .connect_in(body.graph, (made, Pin::Slot(0)), (added, call))?;
    let ret = make.fixture.returns(&mut body)?;
    make.fixture
        .connect_in(body.graph, (added, Pin::Next), (ret, Pin::Enter))?;
    Ok(())
}

/// Declare `Broken`, a class whose construction divides by zero.
fn broken(make: &mut Maker<'_>, base: SymbolId) -> Made<()> {
    let class = make.fixture.class("Broken")?;
    make.fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let none = make.fixture.member(
        class,
        "none",
        visual::graph::DataType::Integer,
        Literal::Integer(0),
    )?;
    let mut body = make.construction(class)?;
    let set = make.then(&body, body.entry, Kind::Set(none))?;
    let get = make.fixture.place_in(body.graph, Kind::Get(none))?;
    let divide = make.fixture.place_in(body.graph, Kind::DivideInteger)?;
    let one = make.fixture.literal_in(body.graph, Literal::Integer(1))?;
    let own = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(class)))?;
    let wires = [
        ((own, Pin::Value), (get, Pin::Target)),
        ((own, Pin::Value), (set, Pin::Target)),
        ((one, Pin::Value), (divide, Pin::Left)),
        ((get, Pin::Value), (divide, Pin::Right)),
        ((divide, Pin::Result), (set, Pin::Value)),
    ];
    for (from, to) in wires {
        make.fixture.connect_in(body.graph, from, to)?;
    }
    let ret = make.fixture.returns(&mut body)?;
    make.fixture
        .connect_in(body.graph, (set, Pin::Next), (ret, Pin::Enter))?;
    Ok(())
}

/// The preview of `class` in `project`: whether it ended well, and what it
/// printed.
fn shown(project: &std::path::Path, class: &str) -> Made<(bool, String, String)> {
    builder::add_development(project, &[])?;
    let scene = "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n";
    std::fs::write(project.join("preview.tscn"), scene)?;
    let shown = std::process::Command::new(launch::godot()?)
        .args(["--headless", "--quit-after", "5", "--path"])
        .arg(project)
        .args(["res://preview.tscn", "--", class])
        .output()?;
    let text = |held: &[u8]| String::from_utf8_lossy(held).into_owned();
    Ok((
        shown.status.success(),
        text(&shown.stdout),
        text(&shown.stderr),
    ))
}

#[test]
fn a_class_makes_itself_before_it_is_ready_and_again_without_leftovers() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0xc05)?;
    let maker = fixture.class("Maker")?;
    let mut make = Maker {
        fixture: &mut fixture,
        engine: &engine,
    };
    let node = make.taken("Node2D")?;
    make.fixture.commit(&Refactor::Reparent {
        class: maker,
        base: Some(node),
    })?;
    let add = make.method("Node", "add_child")?;
    let size = make.fixture.member(
        maker,
        "size",
        visual::graph::DataType::Integer,
        Literal::Integer(0),
    )?;
    let export = Some(Box::new(visual::semantic::Exported::named("size")));
    make.fixture
        .commit(&Refactor::SetExport { id: size, export })?;
    let mut body = make.construction(maker)?;
    let made = make.then(
        &body,
        body.entry,
        Kind::Service(Service::Create, Some(node)),
    )?;
    let added = make.then(&body, made, Kind::Call(add))?;
    let this = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(maker)))?;
    let call = make.given(&body, added)?;
    make.fixture
        .connect_in(body.graph, (this, Pin::Value), (added, Pin::Target))?;
    make.fixture
        .connect_in(body.graph, (made, Pin::Slot(0)), (added, call))?;
    let set = make.then(&body, added, Kind::Set(size))?;
    let get = make.fixture.place_in(body.graph, Kind::Get(size))?;
    let sum = make.fixture.place_in(body.graph, Kind::AddInteger)?;
    let one = make.fixture.literal_in(body.graph, Literal::Integer(1))?;
    let own = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(maker)))?;
    make.fixture
        .connect_in(body.graph, (own, Pin::Value), (get, Pin::Target))?;
    make.fixture
        .connect_in(body.graph, (own, Pin::Value), (set, Pin::Target))?;
    make.fixture
        .connect_in(body.graph, (get, Pin::Value), (sum, Pin::Left))?;
    make.fixture
        .connect_in(body.graph, (one, Pin::Value), (sum, Pin::Right))?;
    make.fixture
        .connect_in(body.graph, (sum, Pin::Result), (set, Pin::Value))?;
    let ret = make.fixture.returns(&mut body)?;
    make.fixture
        .connect_in(body.graph, (set, Pin::Next), (ret, Pin::Enter))?;
    // One whose construction faults: it divides by the member it starts with.
    broken(&mut make, node)?;
    bodied(&mut make, add)?;
    let heir = make.fixture.class("Heir")?;
    make.fixture.commit(&Refactor::Reparent {
        class: heir,
        base: Some(maker),
    })?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = compile(&input.against(None))?;
    let project = repository().join("target/game-project-construct");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    let printed = run(&project, PLAY)?;
    let once = "[\"Node:Mine\", \"Node2D:@Node2D@";
    for line in printed.lines() {
        if let Some(said) = line
            .strip_prefix("ONCE ")
            .or_else(|| line.strip_prefix("AGAIN "))
            .or_else(|| line.strip_prefix("READY "))
        {
            assert!(said.starts_with(once), "{printed}");
            assert_eq!(said.matches("Node2D:").count(), 1, "{printed}");
        }
    }
    assert_eq!(printed.matches("READY ").count(), 2, "{printed}");
    // What the editor runs to show it, with the script outside the project.
    let (ended, told, errors) = shown(&project, "Maker")?;
    assert!(ended, "{told}{errors}");
    assert!(
        told.contains("Construction of Maker made 1 nodes"),
        "{told}{errors}"
    );
    assert!(!errors.contains("ERROR"), "{errors}");
    let (ended, told, errors) = shown(&project, "Body")?;
    assert!(ended, "{told}{errors}");
    assert!(
        told.contains("Construction of Body made 1 nodes"),
        "{told}{errors}"
    );
    assert!(told.contains("(CollisionShape3D)"), "{told}{errors}");
    assert!(!errors.contains("ERROR"), "{errors}");
    // A construction that faults is not shown as one that made nothing.
    let (ended, told, errors) = shown(&project, "Broken")?;
    assert!(!ended, "{told}{errors}");
    assert!(errors.contains("it faulted"), "{told}{errors}");
    assert!(!told.contains("Construction of Broken made"), "{told}");
    expect(&printed, &["BEFORE [\"Node:Mine\"]", "LEFT 0"]);
    Ok(())
}

#[test]
fn a_construction_that_reaches_the_game_is_refused_where_it_does() -> Outcome {
    let engine = catalog::catalog()?;
    let refused_on = |base: &str, kind: Reaching<'_>| -> Outcome {
        let mut fixture = Fixture::new(0xc06)?;
        let maker = fixture.class("Maker")?;
        let mut make = Maker {
            fixture: &mut fixture,
            engine: &engine,
        };
        let node = make.taken(base)?;
        make.fixture.commit(&Refactor::Reparent {
            class: maker,
            base: Some(node),
        })?;
        let (kind, target) = kind(&mut make)?;
        let body = make.construction(maker)?;
        let used = make.then(&body, body.entry, kind)?;
        if target.is_some() {
            let this = make
                .fixture
                .place_in(body.graph, Kind::Refer(Refer::Itself(maker)))?;
            make.fixture
                .connect_in(body.graph, (this, Pin::Value), (used, Pin::Target))?;
        }
        let input = Input::capture(&make.fixture.authoring, |_| None)?;
        let Err(told) = compile(&input.against(None)) else {
            return Err("it was accepted".into());
        };
        let refusal = told.all().first().ok_or("nothing was said")?;
        assert_eq!(refusal.reason.id(), "FC0025");
        let expected = Origin::node(make.fixture.authoring.id(), body.graph, used, &[]);
        assert_eq!(refusal.origin, Some(expected));
        Ok(())
    };
    let refused = |kind: Reaching<'_>| refused_on("Node2D", kind);
    refused(&|_| Ok((Kind::Service(Service::Measure, None), None)))?;
    refused(&|make| {
        let curve = make.taken("Curve")?;
        Ok((Kind::Service(Service::Load, Some(curve)), None))
    })?;
    refused(&|make| {
        let free = make.method("Node", "print_tree")?;
        Ok((Kind::Call(free), Some(free)))
    })?;
    // What makes an object from data, and what starts to sound by itself.
    refused(&|make| {
        let read = make.method(GLOBAL, "str_to_var")?;
        Ok((Kind::Call(read), None))
    })?;
    // The generator of random numbers is the whole game's, and a video that
    // plays is seen and heard.
    for name in ["seed", "randomize"] {
        refused(&|make| {
            let shared = make.method(GLOBAL, name)?;
            Ok((Kind::Call(shared), None))
        })?;
    }
    refused_on("VideoStreamPlayer", &|make| {
        let play = make.method("VideoStreamPlayer", "play")?;
        Ok((Kind::Call(play), Some(play)))
    })?;
    refused_on("AudioStreamPlayer", &|make| {
        let play = make.method("AudioStreamPlayer", "play")?;
        Ok((Kind::Call(play), Some(play)))
    })
}
