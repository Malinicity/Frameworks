//! The nodes that do a frequent job of a game, in a running game.

use crate::ops::{ask, get, int, new_node, put, real, text, v2};
use crate::plan::Plan;
use crate::{Done, Scenario, say};
use godot::classes::{
    BoxShape3D, CircleShape2D, CollisionShape2D, CollisionShape3D, INode, Node, Performance,
    RectangleShape2D, SphereShape3D, StaticBody2D, StaticBody3D, performance::Monitor,
};
use godot::prelude::*;
use std::rc::Rc;

/// A node of the scene the test lays beside the game: it says what its parent is worth.
#[derive(GodotClass)]
#[class(base = Node, init)]
struct Eye {
    base: Base<Node>,
}

#[godot_api]
impl INode for Eye {
    fn enter_tree(&mut self) {
        let power = self
            .base()
            .get_parent()
            .map_or_else(Variant::nil, |parent| get(&parent, "power"));
        say(&[text("ENTERED "), power]);
    }
}

fn missing(name: &str) -> Box<dyn Scenario> {
    say(&[text("MISSING "), text(name)]);
    Box::new(Done)
}

fn pair(first: Variant, second: Variant) -> Variant {
    let mut held = VarArray::new();
    held.push(&first);
    held.push(&second);
    held.to_variant()
}

fn zero() -> Variant {
    Vector2::ZERO.to_variant()
}

pub(super) fn services(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let (Some(walker), Some(kid), Some(plain), Some(flyer)) = (
        new_node("Walker"),
        new_node("Foe"),
        new_node("Node"),
        new_node("Flyer"),
    ) else {
        return missing("Walker, Foe or Flyer");
    };
    kid.clone().set_name("Kid");
    walker.clone().add_child(&kid);
    plain.clone().set_name("Plain");
    walker.clone().add_child(&plain);
    let solid = |host: &mut Gd<Node>, body: Gd<Node>, shape: Gd<Node>, at: Variant| -> Gd<Node> {
        body.clone().add_child(&shape);
        put(&body, "position", at);
        host.add_child(&body);
        body
    };
    let mut round = CircleShape2D::new_gd();
    round.set_radius(10.0);
    let mut shape = CollisionShape2D::new_alloc();
    shape.set_shape(&round);
    solid(host, walker.clone(), shape.upcast(), zero());
    let mut boxed = RectangleShape2D::new_gd();
    boxed.set_size(v2(20.0, 200.0));
    let mut shape = CollisionShape2D::new_alloc();
    shape.set_shape(&boxed);
    let wall = solid(
        host,
        StaticBody2D::new_alloc().upcast(),
        shape.upcast(),
        v2(100.0, 0.0).to_variant(),
    );
    let mut shape = CollisionShape3D::new_alloc();
    shape.set_shape(&SphereShape3D::new_gd());
    solid(
        host,
        flyer.clone(),
        shape.upcast(),
        Vector3::ZERO.to_variant(),
    );
    let mut shape = CollisionShape3D::new_alloc();
    shape.set_shape(&BoxShape3D::new_gd());
    solid(
        host,
        StaticBody3D::new_alloc().upcast(),
        shape.upcast(),
        Vector3::new(5.0, 0.0, 0.0).to_variant(),
    );
    let seek = |path: &str| ask(&walker, "seek", &[NodePath::from(path).to_variant()]);
    say(&[
        text("FIND "),
        (seek("Kid") == pair(true.to_variant(), kid.to_variant())).to_variant(),
        seek("Plain"),
        seek("Nobody"),
        seek(""),
    ]);
    let held = ask(&walker, "hold", &[]);
    say(&[
        text("LOAD "),
        held.call("get", &[int(0)]),
        text(" "),
        held.call("get", &[int(1)])
            .call("get", &[text("resource_name")]),
        text(" "),
        ask(&walker, "miss", &[]),
    ]);
    let before = walker.get_child_count();
    let path = |held: &str| NodePath::from(held).to_variant();
    let made = ask(&walker, "spawn", &[path(""), false.to_variant()]);
    let node = made.call("get", &[int(1)]);
    let parent = node.call("get_parent", &[]);
    say(&[
        text("SPAWN "),
        made.call("get", &[int(0)]),
        text(" "),
        node.call("get", &[text("power")]),
        text(" "),
        (parent == walker.to_variant()).to_variant(),
        text(" "),
        int(i64::from(walker.get_child_count() - before)),
    ]);
    let beside = ask(&walker, "spawn", &[path(".."), false.to_variant()]).call("get", &[int(1)]);
    let host_variant = host.to_variant();
    say(&[
        text("BESIDE "),
        (beside.call("get_parent", &[]) == host_variant).to_variant(),
    ]);
    let late = ask(&walker, "spawn", &[path("Kid"), true.to_variant()]);
    say(&[
        text("LATE "),
        late.call("get", &[int(0)]),
        text(" "),
        late.call("get", &[int(1)]).call("get_parent", &[]),
    ]);
    say(&[
        text("LOST "),
        ask(&walker, "spawn", &[path("Nobody"), false.to_variant()]),
        text(" "),
        ask(&walker, "other", &[path(""), false.to_variant()]),
    ]);
    ask(&walker, "launch", &[]);
    say(&[
        text("UNSET "),
        get(&walker, "bullet"),
        text("|"),
        int(i64::from(walker.get_child_count() - before)),
    ]);
    put(&walker, "bullet", text("uid://foe1"));
    ask(&walker, "launch", &[]);
    let listed = walker.clone().upcast::<Object>().get_property_list();
    let shown = listed.iter_shared().find(|held| {
        held.get("name")
            .is_some_and(|name| name.stringify() == "bullet")
    });
    let field = |key: &str| {
        shown
            .as_ref()
            .and_then(|held| held.get(key))
            .map_or_else(Variant::nil, |held| held)
    };
    say(&[
        text("SET "),
        get(&walker, "bullet"),
        text(" "),
        int(i64::from(walker.get_child_count() - before)),
        text(" "),
        field("type"),
        text(" "),
        field("hint"),
        text(" "),
        field("hint_string"),
    ]);
    ask(&walker, "timed", &[]);
    ask(&walker, "heed", &[text("careful")]);
    ask(&walker, "fail", &[text("broken")]);
    let cast = |from: Variant, to: Variant, mask: i64, own: bool| {
        ask(
            &walker,
            "cast",
            &[from, to, int(mask), false.to_variant(), own.to_variant()],
        )
    };
    let ahead = || v2(500.0, 0.0).to_variant();
    cast(zero(), ahead(), 1, true);
    let orphans = Rc::new(std::cell::Cell::new(0.0_f64));
    let lines = {
        let host_lines = host.clone();
        move || {
            let count = host_lines
                .get_children()
                .iter_shared()
                .filter(|held| held.is_class("Line2D") || held.is_class("MeshInstance3D"))
                .count();
            say(&[
                text("LINES "),
                int(i64::try_from(count).map_or(-1, |held| held)),
            ]);
        }
    };
    Plan::new()
        .frames(2)
        .run({
            let (walker, flyer, orphans) = (walker.clone(), flyer.clone(), Rc::clone(&orphans));
            move |_| {
                let monitor =
                    || Performance::singleton().get_monitor(Monitor::OBJECT_ORPHAN_NODE_COUNT);
                orphans.set(monitor());
                ask(
                    &walker,
                    "spawn",
                    &[NodePath::from("Nobody").to_variant(), false.to_variant()],
                );
                ask(
                    &walker,
                    "other",
                    &[NodePath::from("").to_variant(), false.to_variant()],
                );
                say(&[text("ORPHANS "), real(monitor() - orphans.get())]);
                let (a, b) = (zero(), v2(5.0, 5.0).to_variant());
                ask(
                    &walker,
                    "mark",
                    &[a, b, Color::RED.to_variant(), real(2.0), real(0.2)],
                );
                let (a, b) = (
                    Vector3::ZERO.to_variant(),
                    Vector3::new(5.0, 5.0, 0.0).to_variant(),
                );
                ask(&flyer, "mark3", &[a, b, Color::RED.to_variant(), real(0.2)]);
            }
        })
        .frames(2)
        .run({
            let (walker, flyer, wall) = (walker.clone(), flyer, wall.clone());
            move |_| {
                let cast = |from: Variant, to: Variant, mask: i64, own: bool| {
                    ask(
                        &walker,
                        "cast",
                        &[from, to, int(mask), false.to_variant(), own.to_variant()],
                    )
                };
                let ahead = || v2(500.0, 0.0).to_variant();
                say(&[text("RAY "), cast(zero(), ahead(), 1, true)]);
                say(&[
                    text("OWN "),
                    cast(v2(-50.0, 0.0).to_variant(), ahead(), 1, false),
                ]);
                say(&[text("MASK "), cast(zero(), ahead(), 2, true)]);
                say(&[
                    text("MISS "),
                    cast(zero(), v2(0.0, 500.0).to_variant(), 1, true),
                ]);
                let near = |at: Vector2| {
                    let arguments = [
                        at.to_variant(),
                        real(5.0),
                        int(1),
                        false.to_variant(),
                        true.to_variant(),
                    ];
                    ask(&walker, "near", &arguments)
                };
                let mut found = VarArray::new();
                found.push(&wall.to_variant());
                let mut expected = VarArray::new();
                for held in [true.to_variant(), int(1), found.to_variant()] {
                    expected.push(&held);
                }
                say(&[
                    text("NEAR "),
                    (near(v2(100.0, 0.0)) == expected.to_variant()).to_variant(),
                    near(v2(100.0, 900.0)),
                ]);
                let ray3 = [
                    Vector3::ZERO.to_variant(),
                    Vector3::new(50.0, 0.0, 0.0).to_variant(),
                    int(1),
                    false.to_variant(),
                    true.to_variant(),
                ];
                say(&[text("RAY3 "), ask(&flyer, "cast3", &ray3)]);
                let near3 = [
                    Vector3::new(5.0, 0.0, 0.0).to_variant(),
                    real(1.0),
                    int(1),
                    false.to_variant(),
                    true.to_variant(),
                ];
                say(&[text("NEAR3 "), ask(&flyer, "near3", &near3)]);
                say(&[
                    text("FREE "),
                    ask(&walker, "slide", &[v2(0.0, 60.0).to_variant()]),
                    text(" "),
                    get(&walker, "position"),
                ]);
                say(&[
                    text("FREE3 "),
                    ask(
                        &flyer,
                        "slide3",
                        &[Vector3::new(0.0, 60.0, 0.0).to_variant(), real(0.0)],
                    ),
                    text(" "),
                    get(&flyer, "position"),
                ]);
                put(&walker, "position", v2(79.0, 0.0).to_variant());
                let hit = ask(&walker, "slide", &[v2(600.0, 0.0).to_variant()]);
                let at = |index: i64| hit.call("get", &[int(index)]);
                say(&[
                    text("BUMP "),
                    at(0)
                        .try_to::<Vector2>()
                        .map_or_else(|_| Variant::nil(), |held| held.x.to_variant()),
                    text(" "),
                    at(1),
                    text(" "),
                    at(2),
                ]);
                wall.clone().free();
            }
        })
        .frames(2)
        .run({
            let (walker, lines) = (walker.clone(), lines.clone());
            move |_| {
                lines();
                let gone = ask(
                    &walker,
                    "cast",
                    &[
                        zero(),
                        v2(500.0, 0.0).to_variant(),
                        int(1),
                        false.to_variant(),
                        true.to_variant(),
                    ],
                );
                say(&[text("GONE "), gone]);
                let known = Performance::singleton().has_custom_monitor("Frameworks/loop");
                say(&[text("MONITOR "), known.to_variant()]);
            }
        })
        .frames(34)
        .run(move |_| {
            lines();
            let count = walker.get_node_as::<Node>("Kid").get_child_count();
            say(&[text("KID "), int(i64::from(count))]);
        })
        .over()
        .begin_physics(host)
}
