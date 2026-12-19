//! The nodes that do a frequent job of a game, in a running game: finding
//! nodes, putting scenes in it, loading, moving bodies, rays and measures.

use crate::support::{Fixture, Made, Outcome};
use crate::wrap::Wrap;
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::graph::{DataType, Kind, Literal, Pin, Service, Space, SymbolId};
use visual::semantic::Exported;

const PLAY: &str = r#"extends SceneTree
var walker
var flyer
var wall
var steps = 0
func solid(body, shape, at):
	var held = CollisionShape2D.new() if body is Node2D else CollisionShape3D.new()
	held.shape = shape
	body.add_child(held)
	body.position = at
	root.add_child(body)
	return body
func _initialize():
	walker = Walker.new()
	var kid = Foe.new()
	kid.name = "Kid"
	walker.add_child(kid)
	var plain = Node.new()
	plain.name = "Plain"
	walker.add_child(plain)
	var round = CircleShape2D.new()
	round.radius = 10.0
	solid(walker, round, Vector2.ZERO)
	var box = RectangleShape2D.new()
	box.size = Vector2(20, 200)
	wall = solid(StaticBody2D.new(), box, Vector2(100, 0))
	flyer = Flyer.new()
	solid(flyer, SphereShape3D.new(), Vector3.ZERO)
	var cube = BoxShape3D.new()
	solid(StaticBody3D.new(), cube, Vector3(5, 0, 0))
	print("FIND ", walker.seek(^"Kid") == [true, kid], walker.seek(^"Plain"), walker.seek(^"Nobody"), walker.seek(^""))
	print("LOAD ", walker.hold()[0], " ", walker.hold()[1].resource_name, " ", walker.miss())
	var before = walker.get_child_count()
	var made = walker.spawn(^"", false)
	print("SPAWN ", made[0], " ", made[1].power, " ", made[1].get_parent() == walker, " ", walker.get_child_count() - before)
	var beside = walker.spawn(^"..", false)
	print("BESIDE ", beside[1].get_parent() == root)
	var late = walker.spawn(^"Kid", true)
	print("LATE ", late[0], " ", late[1].get_parent())
	print("LOST ", walker.spawn(^"Nobody", false), " ", walker.other(^"", false))
	walker.launch()
	print("UNSET ", walker.bullet, "|", walker.get_child_count() - before)
	walker.bullet = "uid://foe1"
	walker.launch()
	var shown = walker.get_property_list().filter(func(held): return held.name == "bullet")[0]
	print("SET ", walker.bullet, " ", walker.get_child_count() - before, " ", shown.type, " ", shown.hint, " ", shown.hint_string)
	walker.timed()
	walker.heed("careful")
	walker.fail("broken")
	walker.cast(Vector2.ZERO, Vector2(500, 0), 1, false, true)
	physics_frame.connect(_step)
func _lines():
	print("LINES ", root.get_children().filter(func(held): return held is Line2D or held is MeshInstance3D).size())
func _step():
	steps += 1
	if steps == 2:
		var orphans = Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT)
		walker.spawn(^"Nobody", false)
		walker.other(^"", false)
		print("ORPHANS ", Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT) - orphans)
		walker.mark(Vector2.ZERO, Vector2(5, 5), Color.RED, 2.0, 0.2)
		flyer.mark3(Vector3.ZERO, Vector3(5, 5, 0), Color.RED, 0.2)
	if steps == 4:
		print("RAY ", walker.cast(Vector2.ZERO, Vector2(500, 0), 1, false, true))
		print("OWN ", walker.cast(Vector2(-50, 0), Vector2(500, 0), 1, false, false))
		print("MASK ", walker.cast(Vector2.ZERO, Vector2(500, 0), 2, false, true))
		print("MISS ", walker.cast(Vector2.ZERO, Vector2(0, 500), 1, false, true))
		print("NEAR ", walker.near(Vector2(100, 0), 5.0, 1, false, true) == [true, 1, [wall]], walker.near(Vector2(100, 900), 5.0, 1, false, true))
		print("RAY3 ", flyer.cast3(Vector3.ZERO, Vector3(50, 0, 0), 1, false, true))
		print("NEAR3 ", flyer.near3(Vector3(5, 0, 0), 1.0, 1, false, true))
		print("FREE ", walker.slide(Vector2(0, 60)), " ", walker.position)
		print("FREE3 ", flyer.slide3(Vector3(0, 60, 0)), " ", flyer.position)
		walker.position = Vector2(79, 0)
		var hit = walker.slide(Vector2(600, 0))
		print("BUMP ", hit[0].x, " ", hit[1], " ", hit[2])
		wall.free()
	if steps == 6:
		_lines()
		print("GONE ", walker.cast(Vector2.ZERO, Vector2(500, 0), 1, false, true))
		print("MONITOR ", Performance.has_custom_monitor("Frameworks/loop"))
	if steps == 40:
		_lines()
		print("KID ", walker.get_node("Kid").get_child_count())
		quit()
"#;

const FOE: &str = "[gd_scene load_steps=2 format=3 uid=\"uid://foe1\"]\n\n[ext_resource type=\"Script\" path=\"res://eye.gd\" id=\"1\"]\n\n[node name=\"Foe\" type=\"Foe\"]\n\n[node name=\"Eye\" type=\"Node\" parent=\".\"]\nscript = ExtResource(\"1\")\n";
const EYE: &str = "extends Node\nfunc _enter_tree():\n\tprint(\"ENTERED \", get_parent().power)\n";
const OTHER: &str = "[gd_scene format=3]\n\n[node name=\"Other\" type=\"Node2D\"]\n";
const CURVE: &str =
    "[gd_resource type=\"Curve\" format=3]\n\n[resource]\nresource_name = \"ease\"\n";

fn stored(of: SymbolId, uid: &str, path: &str) -> Literal {
    Literal::Stored {
        of,
        uid: uid.into(),
        path: path.into(),
    }
}

#[test]
fn the_frequent_jobs_of_a_game_work_in_the_engine() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x5e1)?;
    let taken = |fixture: &mut Fixture, name: &str| -> Made<SymbolId> {
        let offer = engine.offer_class(name).ok_or("no class")?;
        fixture.declare(&Refactor::Take(Box::new(offer)))
    };
    let body2 = taken(&mut fixture, "CharacterBody2D")?;
    let body3 = taken(&mut fixture, "CharacterBody3D")?;
    let node2 = taken(&mut fixture, "Node2D")?;
    let wall2 = taken(&mut fixture, "StaticBody2D")?;
    let wall3 = taken(&mut fixture, "StaticBody3D")?;
    let curve = taken(&mut fixture, "Curve")?;
    let class = |fixture: &mut Fixture, name: &str, base: SymbolId| -> Made<SymbolId> {
        let class = fixture.class(name)?;
        fixture.commit(&Refactor::Reparent {
            class,
            base: Some(base),
        })?;
        Ok(class)
    };
    let walker = class(&mut fixture, "Walker", body2)?;
    let flyer = class(&mut fixture, "Flyer", body3)?;
    let foe = class(&mut fixture, "Foe", node2)?;
    let power = fixture.member(foe, "power", DataType::Integer, Literal::Integer(1))?;
    let export = Some(Box::new(Exported::named("power")));
    fixture.commit(&Refactor::SetExport { id: power, export })?;

    let mut wrap = Wrap {
        fixture: &mut fixture,
        of: walker,
    };
    let scene = Pin::Slot(0);
    wrap.add("seek", Kind::Service(Service::Find, Some(foe)), &[])?;
    let load = Kind::Service(Service::Load, Some(curve));
    wrap.add(
        "hold",
        load,
        &[(scene, stored(curve, "", "res://ease.tres"))],
    )?;
    wrap.add(
        "miss",
        load,
        &[(scene, stored(curve, "", "res://other.tscn"))],
    )?;
    let spawn = Kind::Service(Service::Spawn, Some(foe));
    let given = stored(foe, "uid://foe1", "res://moved/away.tscn");
    let (body, node) = wrap.add("spawn", spawn, &[(scene, given)])?;
    let set = wrap.fixture.place_in(body.graph, Kind::Set(power))?;
    let seven = wrap.fixture.literal_in(body.graph, Literal::Integer(7))?;
    let held = &mut wrap.fixture;
    held.connect_in(body.graph, (node, Pin::Body), (set, Pin::Enter))?;
    held.connect_in(body.graph, (node, Pin::Slot(0)), (set, Pin::Target))?;
    held.connect_in(body.graph, (seven, Pin::Value), (set, Pin::Value))?;
    let empty = stored(foe, "", "");
    let bullet = wrap
        .fixture
        .member(walker, "bullet", DataType::Stored(foe), empty)?;
    let export = Some(Box::new(Exported::named("bullet")));
    wrap.fixture
        .commit(&Refactor::SetExport { id: bullet, export })?;
    let mut launches = wrap.fixture.method(walker, "launch", vec![], vec![])?;
    let held = &mut wrap.fixture;
    let graph = launches.graph;
    let node = held.place_in(graph, Kind::Service(Service::Spawn, Some(node2)))?;
    let get = held.place_in(graph, Kind::Get(bullet))?;
    let ret = held.returns(&mut launches)?;
    held.connect_in(graph, (get, Pin::Value), (node, scene))?;
    held.connect_in(graph, (launches.entry, Pin::Next), (node, Pin::Enter))?;
    held.connect_in(graph, (node, Pin::Next), (ret, Pin::Enter))?;
    wrap.add(
        "other",
        spawn,
        &[(scene, stored(foe, "", "res://other.tscn"))],
    )?;
    wrap.add(
        "slide",
        Kind::Service(Service::Slide(Space::Plane), None),
        &[],
    )?;
    let ray = |space, of| Kind::Service(Service::Ray(space), of);
    wrap.add("cast", ray(Space::Plane, None), &[])?;
    let near = |space, of| Kind::Service(Service::Overlap(space), Some(of));
    wrap.add("near", near(Space::Plane, wall2), &[])?;
    wrap.add(
        "mark",
        Kind::Service(Service::Line(Space::Plane), None),
        &[],
    )?;
    wrap.add("heed", Kind::Service(Service::Warn, None), &[])?;
    wrap.add("fail", Kind::Service(Service::Complain, None), &[])?;
    let name = Literal::Text("loop".into());
    wrap.add(
        "timed",
        Kind::Service(Service::Measure, None),
        &[(scene, name)],
    )?;
    wrap.of = flyer;
    wrap.add(
        "slide3",
        Kind::Service(Service::Slide(Space::Solid), None),
        &[],
    )?;
    wrap.add("cast3", ray(Space::Solid, Some(wall3)), &[])?;
    wrap.add("near3", near(Space::Solid, body3), &[])?;
    wrap.add(
        "mark3",
        Kind::Service(Service::Line(Space::Solid), None),
        &[],
    )?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = compile(&input.against(None))?;
    let project = repository().join("target/game-project-services");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    for (file, text) in [
        ("foe.tscn", FOE),
        ("eye.gd", EYE),
        ("other.tscn", OTHER),
        ("ease.tres", CURVE),
    ] {
        fs::write(project.join(file), text)?;
    }
    launch::prepare(&project, "extends SceneTree\n")?;
    std::process::Command::new(launch::godot()?)
        .args(["--headless", "--path"])
        .arg(&project)
        .arg("--import")
        .output()?;
    let printed = run(&project, PLAY)?;
    expect(
        &printed,
        &[
            "FIND true[false, <null>][false, <null>][false, <null>]",
            "LOAD true ease [false, <null>]",
            "SPAWN true 7 true 1",
            "BESIDE true",
            "LATE true <Object#null>",
            "LOST [false, <null>] [false, <null>]",
            "UNSET |1",
            "SET uid://foe1 2 4 13 *.tscn,*.scn",
            "ORPHANS 0.0",
            "WARNING: careful (site ",
            "ERROR: broken (site ",
            "Frameworks fault OutsidePhysics",
            "ENTERED 7\nENTERED 1\nENTERED 7\nENTERED 7",
            "RAY [true, (90.0, 0.0), (-1.0, 0.0)]",
            "OWN [true, (-9.99",
            "MASK [false, (0.0, 0.0), (0.0, 0.0)]",
            "MISS [false, (0.0, 0.0), (0.0, 0.0)]",
            "NEAR true[false, 0, []]",
            "RAY3 [true, (4.5, 0.0, 0.0), (-1.0, 0.0, 0.0), @StaticBody3D",
            "NEAR3 [true, 1, []]",
            "FREE [(0.0, 60.0), false, 0] (0.0, 1.0)",
            "FREE3 [(0.0, 60.0, 0.0), false, 0] (0.0, 1.0, 0.0)",
            "BUMP 0.0 true 1",
            "GONE [false, (0.0, 0.0), (0.0, 0.0)]",
            "MONITOR true",
            "LINES 2",
            "LINES 0",
            "KID 1",
        ],
    );
    Ok(())
}
