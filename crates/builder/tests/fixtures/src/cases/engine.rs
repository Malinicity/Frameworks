//! Cases of what the engine does with what the generated classes build: constructions that run
//! once, values the engine computes and a body that moves.

use crate::ops::{ask, get, hear, listen, new_node, new_object, put, real, text, v2};
use crate::plan::Plan;
use crate::{Done, Scenario, say};
use godot::builtin::VariantOperator;
use godot::builtin::math::ApproxEq;
use godot::builtin::{Aabb, Basis, EulerOrder, Plane, Projection, Quaternion, Rect2, Rect2i};
use godot::builtin::{Transform2D, Transform3D, Vector2i, Vector3i, Vector4, Vector4i};
use godot::classes::{Engine, Input, InputMap, Node, Performance, performance::Monitor};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

fn told(held: &Gd<Node>) -> Variant {
    let names: Array<GString> = held
        .get_children()
        .iter_shared()
        .map(|one| {
            let class = ask(&one, "get_class", &[]).stringify();
            GString::from(&[class.to_string(), ":".into(), one.get_name().to_string()].concat())
        })
        .collect();
    names.to_variant()
}

pub(super) fn construct(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let mut plan = Plan::new();
    for kind in ["Maker", "Heir"] {
        plan = plan
            .run(move |host| {
                let Some(mut held) = new_node(kind) else {
                    say(&[text("MISSING "), text(kind)]);
                    return;
                };
                let mut mine = Node::new_alloc();
                mine.set_name("Mine");
                held.add_child(&mine);
                say(&[text("BEFORE "), told(&held)]);
                ask(&held, "Construction", &[]);
                say(&[text("ONCE "), told(&held)]);
                ask(&held, "Construction", &[]);
                say(&[text("AGAIN "), told(&held), text(" "), get(&held, "size")]);
                host.add_child(&held);
                say(&[text("ADDED "), held.is_node_ready().to_variant()]);
                host.set_meta("held", &held.to_variant());
            })
            .frames(1)
            .run(|host| {
                let held = host.get_meta("held").try_to::<Gd<Node>>();
                if let Ok(held) = held {
                    say(&[text("READY "), told(&held), text(" "), get(&held, "size")]);
                    held.free();
                }
            });
    }
    plan.run(|_| {
        let orphans = Performance::singleton().get_monitor(Monitor::OBJECT_ORPHAN_NODE_COUNT);
        say(&[text("LEFT "), real(orphans)]);
    })
    .over()
    .begin(host)
}

fn calc(left: &Variant, operator: VariantOperator, right: &Variant) -> Variant {
    left.evaluate(right, operator)
        .map_or_else(Variant::nil, |held| held)
}

fn same(left: &Variant, right: &Variant) -> Variant {
    (left == right).to_variant()
}

pub(super) fn player(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    const ADD: VariantOperator = VariantOperator::ADD;
    const SUBTRACT: VariantOperator = VariantOperator::SUBTRACT;
    const MULTIPLY: VariantOperator = VariantOperator::MULTIPLY;
    const DIVIDE: VariantOperator = VariantOperator::DIVIDE;
    for action in ["left", "right", "up", "down"] {
        InputMap::singleton().add_action(action);
    }
    let Some(sums) = new_object("Sums") else {
        say(&[text("MISSING Sums")]);
        return Box::new(Done);
    };
    let call = |name: &str, arguments: &[Variant]| ask(&sums, name, arguments);
    let v = Vector3::new(1.5, -2.0, 4.0).to_variant();
    let w = Vector3::new(0.5, 8.0, -2.0).to_variant();
    let scale = real(2.5);
    let line = |label: &str, parts: Vec<Variant>| {
        let mut said = vec![text(label)];
        said.extend(parts);
        say(&said);
    };
    line(
        "REALS ",
        vec![
            same(
                &call("add_vector3", &[v.clone(), w.clone()]),
                &calc(&v, ADD, &w),
            ),
            same(
                &call("subtract_vector3", &[v.clone(), w.clone()]),
                &calc(&v, SUBTRACT, &w),
            ),
            same(
                &call("multiply_vector3", &[v.clone(), w.clone()]),
                &calc(&v, MULTIPLY, &w),
            ),
            same(
                &call("divide_vector3", &[v.clone(), w.clone()]),
                &calc(&v, DIVIDE, &w),
            ),
            same(
                &call("scale_vector3", &[v.clone(), scale.clone()]),
                &calc(&v, MULTIPLY, &scale),
            ),
            same(
                &call("reduce_vector3", &[v.clone(), scale.clone()]),
                &calc(&v, DIVIDE, &scale),
            ),
            same(
                &call("negate_vector3", std::slice::from_ref(&v)),
                &calc(&v, VariantOperator::NEGATE, &Variant::nil()),
            ),
        ],
    );
    let i = Vector2i::new(7, -9).to_variant();
    let j = Vector2i::new(2, 3).to_variant();
    let four = int4();
    line(
        "WHOLES ",
        vec![
            same(
                &call("add_vector2i", &[i.clone(), j.clone()]),
                &calc(&i, ADD, &j),
            ),
            same(
                &call("subtract_vector2i", &[i.clone(), j.clone()]),
                &calc(&i, SUBTRACT, &j),
            ),
            same(
                &call("multiply_vector2i", &[i.clone(), j.clone()]),
                &calc(&i, MULTIPLY, &j),
            ),
            same(
                &call("divide_vector2i", &[i.clone(), j.clone()]),
                &calc(&i, DIVIDE, &j),
            ),
            same(
                &call("scale_vector2i", &[i.clone(), four.clone()]),
                &calc(&i, MULTIPLY, &four),
            ),
            same(
                &call("reduce_vector2i", &[i.clone(), four.clone()]),
                &calc(&i, DIVIDE, &four),
            ),
            same(
                &call("negate_vector2i", std::slice::from_ref(&i)),
                &calc(&i, VariantOperator::NEGATE, &Variant::nil()),
            ),
        ],
    );
    let basis = Basis::from_euler(EulerOrder::YXZ, Vector3::new(0.1, 0.7, -0.3));
    let (b, t) = (
        basis.to_variant(),
        Transform3D::new(basis, w.to::<Vector3>()).to_variant(),
    );
    let f = Transform2D::from_angle_origin(0.4, v2(3.0, 5.0)).to_variant();
    let q = Quaternion::from_euler(Vector3::new(0.1, 0.7, -0.3)).to_variant();
    let plain = v2(1.0, 2.0).to_variant();
    let approx = {
        let held = call("apply_quaternion", &[q.clone(), v.clone()]);
        let want = calc(&q, MULTIPLY, &v);
        match (held.try_to::<Vector3>(), want.try_to::<Vector3>()) {
            (Ok(held), Ok(want)) => held.approx_eq(&want).to_variant(),
            _ => false.to_variant(),
        }
    };
    line(
        "TURNS ",
        vec![
            same(
                &call("apply_basis", &[b.clone(), v.clone()]),
                &calc(&b, MULTIPLY, &v),
            ),
            same(
                &call("apply_transform3d", &[t.clone(), v.clone()]),
                &calc(&t, MULTIPLY, &v),
            ),
            same(
                &call("apply_transform2d", &[f.clone(), plain.clone()]),
                &calc(&f, MULTIPLY, &plain),
            ),
            approx,
            same(
                &call("multiply_transform3d", &[t.clone(), t.clone()]),
                &calc(&t, MULTIPLY, &t),
            ),
            same(
                &call("multiply_basis", &[b.clone(), b.clone()]),
                &calc(&b, MULTIPLY, &b),
            ),
        ],
    );
    let color = Color::from_rgba(0.1, 0.2, 0.3, 0.4).to_variant();
    let two = real(2.0);
    line(
        "COLORS ",
        vec![same(
            &call("scale_color", &[color.clone(), two.clone()]),
            &calc(&color, MULTIPLY, &two),
        )],
    );
    let plane = Plane::new(Vector3::new(0.0, 0.6, 0.8), 3.0);
    let rows = [
        Vector4::new(1.0, 2.0, 3.0, 4.0),
        Vector4::new(5.0, 6.0, 7.0, 8.0),
        Vector4::new(9.0, 10.0, 11.0, 12.0),
        Vector4::new(13.0, 14.0, 15.0, 16.0),
    ];
    let values: Vec<(&str, Variant)> = vec![
        ("vector2", plain.clone()),
        ("vector3", v.clone()),
        ("vector4", Vector4::new(1.0, 2.0, 3.0, 4.0).to_variant()),
        ("vector2i", i.clone()),
        ("vector3i", Vector3i::new(1, 2, 3).to_variant()),
        ("vector4i", Vector4i::new(1, 2, 3, 4).to_variant()),
        (
            "rect2",
            Rect2::from_components(1.0, 2.0, 3.0, 4.0).to_variant(),
        ),
        ("rect2i", Rect2i::from_components(1, 2, 3, 4).to_variant()),
        ("transform2d", f.clone()),
        ("transform3d", t.clone()),
        ("basis", b.clone()),
        ("quaternion", q.clone()),
        (
            "aabb",
            Aabb::new(v.to::<Vector3>(), w.to::<Vector3>()).to_variant(),
        ),
        ("plane", plane.to_variant()),
        ("projection", Projection::new(rows).to_variant()),
        ("color", color.clone()),
    ];
    let mut kept = true;
    for (name, value) in &values {
        let function = ["again_", name].concat();
        let back = call(&function, std::slice::from_ref(value));
        if &back != value {
            kept = false;
            say(&[
                text("CHANGED "),
                text(name),
                text(" "),
                call(&function, std::slice::from_ref(value)),
            ]);
        }
    }
    let size = i64::try_from(values.len()).map_or(-1, |held| held);
    say(&[
        text("AGAIN "),
        crate::ops::int(size),
        text(" "),
        kept.to_variant(),
    ]);
    let (one, other) = (v2(1.0, 2.0).to_variant(), v2(2.0, 1.0).to_variant());
    say(&[
        text("SAME "),
        call("same", &[one.clone(), one.clone()]),
        call("same", &[one, other]),
    ]);
    call("reduce_vector2i", &[i.clone(), crate::ops::int(0)]);
    call("scale_vector2i", &[i, crate::ops::int(1 << 31)]);
    call("reduce_vector3", &[v, real(0.0)]);
    sums.free();

    let Some(hero) = new_node("Hero") else {
        say(&[text("MISSING Hero")]);
        return Box::new(Done);
    };
    put(&hero, "speed", real(320.0));
    host.add_child(&hero);
    let heard: Rc<RefCell<Vec<Variant>>> = Rc::new(RefCell::new(Vec::new()));
    let into = Rc::clone(&heard);
    listen(
        &hero,
        "moved",
        &hear("moved", move |arguments| {
            if let Some(speed) = arguments.first() {
                into.borrow_mut().push((*speed).clone());
            }
        }),
    );
    let position = |hero: &Gd<Node>| get(hero, "position").to::<Vector2>();
    let start = Rc::new(RefCell::new(Vector2::ZERO));
    let along = Rc::new(RefCell::new(0.0_f32));
    Plan::new()
        .run(|_| Input::singleton().action_press("right"))
        .frames(2)
        .run({
            let (hero, start) = (hero.clone(), Rc::clone(&start));
            move |_| *start.borrow_mut() = position(&hero)
        })
        .frames(1)
        .run({
            let (hero, start, along) = (hero.clone(), Rc::clone(&start), Rc::clone(&along));
            move |_| {
                *along.borrow_mut() = position(&hero).distance_to(*start.borrow());
                Input::singleton().action_press("down");
            }
        })
        .frames(1)
        .run({
            let (hero, start) = (hero.clone(), Rc::clone(&start));
            move |_| *start.borrow_mut() = position(&hero)
        })
        .frames(1)
        .run({
            let (hero, start, along, heard) = (hero.clone(), start, along, heard);
            move |_| {
                let across = position(&hero) - *start.borrow();
                #[expect(clippy::cast_precision_loss, reason = "a rate of ticks")]
                let step = 320.0 / Engine::singleton().get_physics_ticks_per_second() as f32;
                let first = heard
                    .borrow()
                    .first()
                    .map_or_else(Variant::nil, |held| held.clone());
                say(&[
                    text("MOVES "),
                    ((*along.borrow() - step).abs() < 0.01).to_variant(),
                    text(" "),
                    ((across.length() - step).abs() < 0.01).to_variant(),
                    text(" "),
                    ((across.x - across.y).abs() < 0.001).to_variant(),
                    text(" "),
                    (heard.borrow().len() > 3).to_variant(),
                    text(" "),
                    first,
                ]);
                hero.clone().queue_free();
            }
        })
        .frames(1)
        .over()
        .begin_physics(host)
}

fn int4() -> Variant {
    crate::ops::int(4)
}
