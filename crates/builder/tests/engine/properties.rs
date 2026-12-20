//! Members that Godot shows in its Inspector and keeps in scenes.

use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::sync::atomic::AtomicBool;
use visual::authoring::{CaseDraft, Refactor};
use visual::catalog::Catalog;
use visual::graph::{Builtin, DataType, Element, Float, Kind, Literal, Pin, SymbolId};
use visual::semantic::{Accessors, Exported, Hint, Layers, Purity, Range};

const PLAY: &str = r#"extends SceneTree

func told(of, name):
	for item in of.get_property_list():
		if item["name"] == name:
			return "%d|%d|%s|%d" % [item["type"], item["hint"], item["hint_string"], item["usage"] & 6]
	return "missing"

func _initialize():
	var hero = Hero.new()
	for name in ["speed", "title", "icon", "mask", "stance", "target", "hits", "stances", "offset", "level"]:
		print("SHOWN ", name, " ", told(hero, name))
	var order = []
	for item in hero.get_property_list():
		if item["name"] in ["Movement", "speed", "offset", "title"]:
			order.append(item["name"])
	print("ORDER ", order)
	print("STARTS ", hero.speed, " ", hero.title, " ", hero.stance, " ", hero.hits, " ", hero.target)
	hero.speed = 320.0
	hero.speed = NAN
	hero.stance = 1
	hero.stance = 7
	hero.hits = [1, 2] as Array[int]
	hero.target = hero
	hero.offset = Vector2(3, 4)
	print("HELD ", hero.speed, " ", hero.stance, " ", hero.hits, " ", hero.target == hero, " ", hero.offset)
	var other = Hero.new()
	print("APART ", other.hits, " ", other.speed)
	hero.level = 4
	print("LEVEL ", hero.level)
	other.target = null
	other.speed = 320.0
	var scene = PackedScene.new()
	scene.pack(other)
	ResourceSaver.save(scene, "res://hero.tscn")
	var kept = FileAccess.get_file_as_string("res://hero.tscn")
	print("KEPT ", kept.contains("speed = 320.0"), " ", kept.contains("title"), " ", kept.contains("stance"))
	var again = load("res://hero.tscn").instantiate()
	print("AGAIN ", again.speed, " ", again.title)
	var sharp = Sharp.new()
	print("PERK ", sharp.power, " ", sharp is Resource)
	sharp.power = 21
	hero.perk = sharp
	print("SAVED ", ResourceSaver.save(sharp, "res://sharp.tres"))
	scene = PackedScene.new()
	scene.pack(hero)
	ResourceSaver.save(scene, "res://armed.tscn")
	var mode = ResourceLoader.CACHE_MODE_IGNORE_DEEP
	var loaded = ResourceLoader.load("res://sharp.tres", "", mode)
	print("LOADED ", loaded is Sharp, " ", loaded.power, " ", loaded != sharp)
	var armed = ResourceLoader.load("res://armed.tscn", "", mode).instantiate()
	print("ARMED ", armed.perk.power, " ", armed.perk.resource_path)
	# A cinematic drives an exported property as any other of the engine.
	var player = AnimationPlayer.new()
	var library = AnimationLibrary.new()
	var clip = Animation.new()
	var track = clip.add_track(Animation.TYPE_VALUE)
	clip.track_set_path(track, ".:speed")
	clip.track_insert_key(track, 0.0, 100.0)
	clip.track_insert_key(track, 1.0, 300.0)
	library.add_animation("run", clip)
	player.add_animation_library("", library)
	hero.add_child(player)
	root.add_child(hero)
	player.play("run")
	player.advance(0.5)
	print("ANIMATED ", hero.speed)
	armed.free()
	hero.free()
	other.free()
	again.free()
	quit()
"#;

fn show(fixture: &mut Fixture, id: SymbolId, export: Exported) -> Outcome {
    let export = Some(Box::new(export));
    fixture.commit(&Refactor::SetExport { id, export })?;
    Ok(())
}

fn hinted(name: &str, hint: Hint) -> Exported {
    Exported {
        hint,
        ..Exported::named(name)
    }
}

fn speed() -> Made<Exported> {
    let number = |value| Float::new(value).ok_or("not a number");
    let range = Range {
        min: number(0.0)?,
        max: number(600.0)?,
        step: number(0.5)?,
        suffix: "px/s".into(),
        below: false,
        above: true,
    };
    Ok(Exported {
        group: Some("Movement".into()),
        help: "How fast it walks.".into(),
        ..hinted("speed", Hint::Range(range))
    })
}

/// Finish `function` at a return that runs after `last`.
fn ends(
    fixture: &mut Fixture,
    function: &mut Function,
    last: (visual::graph::NodeId, Pin),
) -> Made<visual::graph::NodeId> {
    let ret = fixture.returns(function)?;
    fixture.connect_in(function.graph, last, (ret, Pin::Enter))?;
    Ok(ret)
}

/// `level` is read as it is and written one higher.
fn served(fixture: &mut Fixture, class: SymbolId, level: SymbolId) -> Made<Accessors> {
    let value = || vec![port("value", Literal::Integer(0))];
    let mut reads = fixture.method(class, "shown_level", Vec::new(), value())?;
    let start = (reads.entry, Pin::Next);
    let ret = ends(fixture, &mut reads, start)?;
    let get = fixture.place_in(reads.graph, Kind::Get(level))?;
    let out = fixture.port_of(reads.id, false, 0)?;
    fixture.connect_in(reads.graph, (get, Pin::Value), (ret, out))?;

    let (id, purity) = (reads.id, Purity::Pure);
    fixture.commit(&Refactor::SetPurity { id, purity })?;

    let writes = fixture.method(class, "take_level", value(), Vec::new())?;
    let graph = writes.graph;
    let given = fixture.port_of(writes.id, true, 0)?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let add = fixture.place_in(graph, Kind::AddInteger)?;
    let set = fixture.place_in(graph, Kind::Set(level))?;
    fixture.connect_in(graph, (writes.entry, given), (add, Pin::Left))?;
    fixture.connect_in(graph, (one, Pin::Value), (add, Pin::Right))?;
    fixture.connect_in(graph, (add, Pin::Result), (set, Pin::Value))?;
    fixture.connect_in(graph, (writes.entry, Pin::Next), (set, Pin::Enter))?;
    Ok(Accessors {
        get: Some(reads.id),
        set: Some(writes.id),
    })
}

fn stance(fixture: &mut Fixture) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateEnumeration)?;
    let name = "Posture".into();
    fixture.commit(&Refactor::Rename { id, name })?;
    let cases = ["Standing", "Crouched"].map(|name| CaseDraft {
        id: None,
        name: name.into(),
    });
    let cases = Vec::from(cases);
    fixture.commit(&Refactor::SetCases { id, cases })?;
    Ok(id)
}

/// A resource of the game and one that inherits it and starts otherwise.
fn perks(fixture: &mut Fixture, catalog: &Catalog) -> Made<SymbolId> {
    let resource = catalog.offer_class("Resource").ok_or("no class")?;
    let resource = fixture.declare(&Refactor::Take(Box::new(resource)))?;
    let mut extends = |name, base| -> Made<SymbolId> {
        let class = fixture.class(name)?;
        let base = Some(base);
        fixture.commit(&Refactor::Reparent { class, base })?;
        Ok(class)
    };
    let perk = extends("Perk", resource)?;
    let sharp = extends("Sharp", perk)?;
    let power = fixture.member(perk, "power", DataType::Integer, Literal::Integer(3))?;
    show(fixture, power, Exported::named("power"))?;
    fixture.commit(&Refactor::SetStart {
        class: sharp,
        member: power,
        value: Some(Literal::Integer(9)),
    })?;
    Ok(perk)
}

#[test]
fn godot_shows_checks_and_keeps_the_members_of_a_class() -> Outcome {
    let catalog = catalog::catalog()?;
    let mut fixture = Fixture::new(0x5c2)?;
    let node = catalog.offer_class("Node2D").ok_or("no class")?;
    let node = fixture.declare(&Refactor::Take(Box::new(node)))?;
    let stance = stance(&mut fixture)?;
    let held = fixture.authoring.symbols().enumeration(stance);
    let first = held.and_then(|held| held.cases.first());
    let case = first.ok_or("no case")?.id;
    let standing = Literal::Case { of: stance, case };
    let class = fixture.class("Hero")?;
    let base = Some(node);
    fixture.commit(&Refactor::Reparent { class, base })?;

    let list = |of: DataType| Some(DataType::List(Element::of(of)?));
    let stances = list(DataType::Enum(stance)).ok_or("no list")?;
    let hits = list(DataType::Integer).ok_or("no list")?;
    let offset = DataType::Builtin(Builtin::Vector2);
    let moves = Exported {
        group: Some("Movement".into()),
        ..Exported::named("offset")
    };
    let mask = Hint::Layers(Layers::Physics2d);
    for (name, ty, default, export) in [
        (
            "pace",
            DataType::Float,
            Some(Literal::Float(Float::new(200.0).ok_or("no number")?)),
            speed()?,
        ),
        ("offset", offset, None, moves),
        (
            "title",
            DataType::Text,
            Some(Literal::Text("Hero".into())),
            hinted("title", Hint::Multiline),
        ),
        (
            "icon",
            DataType::Text,
            None,
            hinted("icon", Hint::File("*.png,*.webp".into())),
        ),
        ("mask", DataType::Integer, None, hinted("mask", mask)),
        (
            "stance",
            DataType::Enum(stance),
            Some(standing),
            Exported::named("stance"),
        ),
        (
            "target",
            DataType::Object(node),
            Some(Literal::Null(node)),
            Exported::named("target"),
        ),
        ("hits", hits, None, Exported::named("hits")),
        ("stances", stances, None, Exported::named("stances")),
    ] {
        let default = match default {
            Some(value) => value,
            None => fixture
                .authoring
                .symbols()
                .conform(&Literal::default_of(ty)),
        };
        let id = fixture.member(class, name, ty, default)?;
        show(&mut fixture, id, export)?;
    }
    let perk = perks(&mut fixture, &catalog)?;
    let of = DataType::Object(perk);
    let held = fixture.member(class, "gift", of, Literal::Null(perk))?;
    show(&mut fixture, held, Exported::named("perk"))?;
    let level = fixture.member(class, "rank", DataType::Integer, Literal::Integer(2))?;
    let accessors = served(&mut fixture, class, level)?;
    let export = Exported {
        accessors,
        ..Exported::named("level")
    };
    show(&mut fixture, level, export)?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input.against(Some(&catalog)))?;
    let project = repository().join("target/game-project-properties");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    let printed = run(&project, PLAY)?;
    expect(
        &printed,
        &[
            "SHOWN speed 3|1|0,600,0.5,or_greater,suffix:px/s|6",
            "SHOWN title 4|18||6",
            "SHOWN icon 4|13|*.png,*.webp|6",
            "SHOWN mask 2|8||6",
            "SHOWN stance 2|2|Standing:0,Crouched:1|6",
            "SHOWN target 24|34|Node2D|6",
            "SHOWN hits 28|23|2:|6",
            "SHOWN stances 28|23|2/2:Standing:0,Crouched:1|6",
            "SHOWN offset 5|0||6",
            "SHOWN level 2|0||6",
            r#"ORDER ["Movement", "speed", "offset", "title"]"#,
            "STARTS 200.0 Hero 0 [] <null>",
            "HELD 320.0 1 [1, 2] true (3.0, 4.0)",
            "APART [] 200.0",
            "LEVEL 5",
            "KEPT true false false",
            "AGAIN 320.0 Hero",
            "PERK 9 true",
            "SAVED 0",
            "LOADED true 21 true",
            "ARMED 21 res://armed.tscn::Sharp_",
            "ANIMATED 200.0",
            "Frameworks property Hero.speed refused a value: ",
            "Frameworks property Hero.stance refused a value: InvalidEnum",
        ],
    );
    Ok(())
}
