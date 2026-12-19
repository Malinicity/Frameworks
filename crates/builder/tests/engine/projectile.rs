//! A projectile from an exported scene: it flies, hits once, says so with a
//! signal, and leaves.

use crate::desk::Desk;
use crate::expect;
use crate::support::{Made, Outcome, port};
use visual::authoring::Usage;
use visual::graph::{
    Builtin, DataType, Flow, Kind, Listen, Literal, Pin, Refer, Relation, Service, SymbolId, Tie,
};

const BULLET: &str = "[gd_scene load_steps=2 format=3 uid=\"uid://bullet1\"]\n\n[sub_resource type=\"CircleShape2D\" id=\"1\"]\nradius = 4.0\n\n[node name=\"Bullet\" type=\"Bullet\"]\n\n[node name=\"Shape\" type=\"CollisionShape2D\" parent=\".\"]\nshape = SubResource(\"1\")\n";

const PLAY: &str = r#"extends SceneTree
var steps = 0
var gun
var targets = []
func target(at, health):
	var held = Target.new()
	held.health = health
	var shape = CollisionShape2D.new()
	shape.shape = RectangleShape2D.new()
	shape.shape.size = Vector2(20, 60)
	held.add_child(shape)
	held.position = at
	root.add_child(held)
	targets.append(held)
func count(): return gun.get_children().filter(func(held): return held is Bullet).size()
func _initialize():
	gun = Gun.new()
	root.add_child(gun)
	target(Vector2(60, 0), 3)
	target(Vector2(60, 400), 1)
	gun.fire()
	print("UNSET ", count())
	gun.ammo = "res://wrong.tscn"
	gun.fire()
	print("WRONG ", count())
	gun.ammo = "uid://bullet1"
	gun.fire()
	print("FIRED ", count())
	physics_frame.connect(_step)
func _step():
	steps += 1
	if steps == 60:
		print("HIT ", targets[0].health, " ", count())
		gun.position = Vector2(0, 400)
		gun.fire()
		gun.fire()
	if steps == 120:
		print("DEAD ", is_instance_valid(targets[1]), " ", count())
		gun.position = Vector2.ZERO
		gun.fire()
		targets[0].free()
	if steps == 130:
		print("GONE ", count())
		quit()
"#;

fn target(desk: &mut Desk) -> Made<(SymbolId, SymbolId)> {
    let class = desk.class("Target", "StaticBody2D")?;
    let health = desk.exported(class, "health", Literal::Integer(3))?;
    let takes = vec![port("amount", Literal::Integer(0))];
    let hurt = desk.fixture.method(class, "hurt", takes, vec![])?;
    let graph = hurt.graph;
    let [get, less, set, low, branch] = [
        Kind::Get(health),
        Kind::SubtractInteger,
        Kind::Set(health),
        Kind::Relate(Relation::Less, DataType::Integer),
        Kind::Branch,
    ]
    .map(|kind| desk.put(graph, kind));
    let (get, less, set, low, branch) = (get?, less?, set?, low?, branch?);
    let amount = desk.pin(graph, hurt.entry, true, 0)?;
    desk.wire(graph, (get, Pin::Value), (less, Pin::Left))?;
    desk.wire(graph, amount, (less, Pin::Right))?;
    desk.wire(graph, (less, Pin::Result), (set, Pin::Value))?;
    let left = desk.put(graph, Kind::Get(health))?;
    desk.give(graph, (left, Pin::Value), low, 0)?;
    desk.fixed(graph, Literal::Integer(1), low, 1)?;
    let said = desk.pin(graph, low, true, 0)?;
    desk.give(graph, said, branch, 0)?;
    desk.chain(graph, &[hurt.entry, set, branch])?;
    let gone = desk.uses(graph, ("Node", "queue_free"), Usage::Call)?;
    desk.wire(graph, (branch, Pin::True), (gone, Pin::Enter))?;
    Ok((class, hurt.id))
}

fn bullet(desk: &mut Desk, (target, hurt): (SymbolId, SymbolId)) -> Made<SymbolId> {
    let class = desk.class("Bullet", "Area2D")?;
    let given = vec![port("amount", Literal::Integer(0))];
    let struck = desk.fixture.signal(class, "struck", given)?;
    let (graph, entry) = desk.hook(class, "Node", "_physics_process")?;
    let offset = desk.put(graph, Kind::Compose(Builtin::Vector2))?;
    let way = desk.put(graph, Kind::Multiply)?;
    let step = desk.pin(graph, entry, true, 0)?;
    desk.wire(graph, step, (way, Pin::Left))?;
    let pace = desk.value(graph, crate::desk::number(200.0)?)?;
    desk.wire(graph, pace, (way, Pin::Right))?;
    desk.give(graph, (way, Pin::Result), offset, 0)?;
    let walk = desk.uses(graph, ("Node2D", "translate"), Usage::Call)?;
    let offset = desk.pin(graph, offset, true, 0)?;
    desk.give(graph, offset, walk, 0)?;
    desk.chain(graph, &[entry, walk])?;

    let hits = desk.fixture.method(class, "hits", vec![], vec![])?;
    let graph = hits.graph;
    let heard = desk.uses(graph, ("Area2D", "body_entered"), Usage::Handler)?;
    let once = desk.put(graph, Kind::Flow(Flow::Once(false)))?;
    let body = desk.pin(graph, heard, true, 0)?;
    let other = desk.taken("Node2D")?;
    let cast = desk.put(graph, Kind::Refer(Refer::Cast(other, target)))?;
    desk.give(graph, body, cast, 0)?;
    let tie = Tie::Connect {
        deferred: false,
        once: true,
    };
    let link = Kind::Listen(Listen {
        tie,
        signal: struck,
        method: Some(hurt),
    });
    let join = desk.put(graph, link)?;
    let this = desk.this(graph, class)?;
    desk.wire(graph, this, (join, Pin::Target))?;
    let found = desk.pin(graph, cast, true, 0)?;
    desk.give(graph, found, join, 0)?;
    let emit = desk.put(graph, Kind::Emit(struck))?;
    desk.fixed(graph, Literal::Integer(1), emit, 0)?;
    let gone = desk.uses(graph, ("Node", "queue_free"), Usage::Call)?;
    desk.chain(graph, &[heard, once, cast, join, emit, gone])?;
    Ok(class)
}

/// The projectile and what it hits.
pub fn shot(desk: &mut Desk) -> Made<SymbolId> {
    let hit = target(desk)?;
    bullet(desk, hit)
}

fn gun(desk: &mut Desk, bullet: SymbolId) -> Outcome {
    let class = desk.class("Gun", "Node2D")?;
    let none = Literal::Stored {
        of: bullet,
        uid: "".into(),
        path: "".into(),
    };
    let held = desk.exported(class, "ammo", none)?;
    let fire = desk.fixture.method(class, "fire", vec![], vec![])?;
    let graph = fire.graph;
    let spawn = desk.put(graph, Kind::Service(Service::Spawn, Some(bullet)))?;
    let get = desk.put(graph, Kind::Get(held))?;
    desk.give(graph, (get, Pin::Value), spawn, 0)?;
    desk.chain(graph, &[fire.entry, spawn])
}

#[test]
fn a_projectile_hits_once_hurts_by_signal_and_leaves() -> Outcome {
    let mut desk = Desk::new(0xb)?;
    let shot = shot(&mut desk)?;
    gun(&mut desk, shot)?;
    let wrong = "[gd_scene format=3]\n\n[node name=\"Other\" type=\"Node2D\"]\n";
    let files = [("bullet.tscn", BULLET), ("wrong.tscn", wrong)];
    let printed = desk.play("game-project-projectile", PLAY, &files)?;
    expect(
        &printed,
        &[
            "UNSET 0",
            "WRONG 0",
            "FIRED 1",
            "HIT 2 0",
            "DEAD false 0",
            "GONE 1",
        ],
    );
    assert!(!printed.contains("fault"), "{printed}");
    Ok(())
}
