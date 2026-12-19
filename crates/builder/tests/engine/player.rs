//! A character that a person moves, written only with nodes, and the operators
//! of the values it moves with.

use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::sync::atomic::AtomicBool;
use visual::authoring::{Inherited, Refactor, Usage, Use};
use visual::catalog::{Catalog, Form};
use visual::graph::{
    Builtin, DataType, Endpoint, Float, Kind, Literal, NodeId, Operator, Pin, Position, SymbolId,
};
use visual::semantic::Exported;

const PLAY: &str = r#"extends SceneTree

var steps = 0

func _initialize():
	for action in ["left", "right", "up", "down"]:
		InputMap.add_action(action)
	var sums = Sums.new()
	var v = Vector3(1.5, -2.0, 4.0)
	var w = Vector3(0.5, 8.0, -2.0)
	print("REALS ", sums.add_vector3(v, w) == v + w, sums.subtract_vector3(v, w) == v - w,
		sums.multiply_vector3(v, w) == v * w, sums.divide_vector3(v, w) == v / w,
		sums.scale_vector3(v, 2.5) == v * 2.5, sums.reduce_vector3(v, 2.5) == v / 2.5,
		sums.negate_vector3(v) == -v)
	var i = Vector2i(7, -9)
	var j = Vector2i(2, 3)
	print("WHOLES ", sums.add_vector2i(i, j) == i + j, sums.subtract_vector2i(i, j) == i - j,
		sums.multiply_vector2i(i, j) == i * j, sums.divide_vector2i(i, j) == i / j,
		sums.scale_vector2i(i, 4) == i * 4, sums.reduce_vector2i(i, 4) == i / 4,
		sums.negate_vector2i(i) == -i)
	var b = Basis.from_euler(Vector3(0.1, 0.7, -0.3))
	var t = Transform3D(b, w)
	var f = Transform2D(0.4, Vector2(3, 5))
	var q = Quaternion(b)
	print("TURNS ", sums.apply_basis(b, v) == b * v, sums.apply_transform3d(t, v) == t * v,
		sums.apply_transform2d(f, Vector2(1, 2)) == f * Vector2(1, 2),
		sums.apply_quaternion(q, v).is_equal_approx(q * v),
		sums.multiply_transform3d(t, t) == t * t, sums.multiply_basis(b, b) == b * b)
	print("COLORS ", sums.scale_color(Color(0.1, 0.2, 0.3, 0.4), 2.0) == Color(0.1, 0.2, 0.3, 0.4) * 2.0)
	var values = {
		"vector2": Vector2(1, 2), "vector3": v, "vector4": Vector4(1, 2, 3, 4),
		"vector2i": i, "vector3i": Vector3i(1, 2, 3), "vector4i": Vector4i(1, 2, 3, 4),
		"rect2": Rect2(1, 2, 3, 4), "rect2i": Rect2i(1, 2, 3, 4), "transform2d": f, "transform3d": t,
		"basis": b, "quaternion": q, "aabb": AABB(v, w), "plane": Plane(Vector3(0, 0.6, 0.8), 3),
		"projection": Projection(Vector4(1, 2, 3, 4), Vector4(5, 6, 7, 8), Vector4(9, 10, 11, 12), Vector4(13, 14, 15, 16)),
		"color": Color(0.1, 0.2, 0.3, 0.4)}
	var kept = true
	for name in values:
		if sums.call("again_" + name, values[name]) != values[name]:
			kept = false
			print("CHANGED ", name, " ", sums.call("again_" + name, values[name]))
	print("AGAIN ", values.size(), " ", kept)
	print("SAME ", sums.same(Vector2(1, 2), Vector2(1, 2)), sums.same(Vector2(1, 2), Vector2(2, 1)))
	sums.reduce_vector2i(i, 0)
	sums.scale_vector2i(i, 1 << 31)
	sums.reduce_vector3(v, 0.0)
	sums.free()

	var hero = Hero.new()
	hero.speed = 320.0
	root.add_child(hero)
	var heard = []
	hero.moved.connect(func(speed): heard.append(speed))
	Input.action_press("right")
	await physics_frame
	await physics_frame
	var start = hero.position
	await physics_frame
	var along = hero.position.distance_to(start)
	Input.action_press("down")
	await physics_frame
	start = hero.position
	await physics_frame
	var across = hero.position - start
	var step = 320.0 / Engine.physics_ticks_per_second
	print("MOVES ", absf(along - step) < 0.01, " ", absf(across.length() - step) < 0.01,
		" ", absf(across.x - across.y) < 0.001, " ", heard.size() > 3, " ", heard[0])
	hero.queue_free()
	await process_frame
	quit()
"#;

/// Answer with what `last` gives and finish.
fn answers(fixture: &mut Fixture, function: &mut Function, last: (NodeId, Pin)) -> Outcome {
    let ret = fixture.returns(function)?;
    let out = fixture.port_of(function.id, false, 0)?;
    fixture.connect_in(function.graph, last, (ret, out))?;
    fixture.connect_in(
        function.graph,
        (function.entry, Pin::Next),
        (ret, Pin::Enter),
    )
}

/// A method called `name` that gives what `kind` makes of its parameters.
fn works(
    fixture: &mut Fixture,
    class: SymbolId,
    name: &str,
    (kind, inputs, result): (Kind, &[(Pin, DataType)], DataType),
) -> Outcome {
    let ports = inputs.iter().zip(["a", "b"]);
    let ports = ports.map(|((_, ty), name)| port(name, Literal::default_of(*ty)));
    let given = vec![port("result", Literal::default_of(result))];
    let mut body = fixture.method(class, name, ports.collect(), given)?;
    let node = fixture.place_in(body.graph, kind)?;
    for (at, (pin, _)) in inputs.iter().enumerate() {
        let from = fixture.port_of(body.id, true, at)?;
        fixture.connect_in(body.graph, (body.entry, from), (node, *pin))?;
    }
    answers(fixture, &mut body, (node, Pin::Result))
}

fn sums(fixture: &mut Fixture) -> Outcome {
    let class = fixture.class("Sums")?;
    for of in Builtin::ALL {
        let ty = DataType::Builtin(of);
        // One vector of each number stands for the others: a document holds
        // only so many functions.
        let alike = matches!(
            of,
            Builtin::Vector2 | Builtin::Vector4 | Builtin::Vector3i | Builtin::Vector4i
        );
        let operators = Operator::ALL.into_iter();
        for operator in operators.filter(|held| held.admits(of) && !alike) {
            let name = [operator.word(), "_", of.word()].concat();
            let mut inputs = vec![(Pin::Left, ty)];
            inputs.extend(operator.operand(of).map(|ty| (Pin::Right, ty)));
            let result = DataType::Builtin(operator.result(of));
            let kind = Kind::Operate(operator, of);
            works(fixture, class, &name, (kind, &inputs, result))?;
        }
        if of.components().is_empty() {
            continue;
        }
        let value = |name| vec![port(name, Literal::default_of(ty))];
        let name = ["again_", of.word()].concat();
        let mut body = fixture.method(class, &name, value("value"), value("again"))?;
        let apart = fixture.place_in(body.graph, Kind::Decompose(of))?;
        let whole = fixture.place_in(body.graph, Kind::Compose(of))?;
        let given = fixture.port_of(body.id, true, 0)?;
        fixture.connect_in(body.graph, (body.entry, given), (apart, Pin::Value))?;
        for (at, _) in (0..).zip(of.components()) {
            let part = Pin::Slot(at);
            fixture.connect_in(body.graph, (apart, part), (whole, part))?;
        }
        answers(fixture, &mut body, (whole, Pin::Value))?;
    }
    let ty = DataType::Builtin(Builtin::Vector2);
    let inputs = [(Pin::Left, ty), (Pin::Right, ty)];
    let same = (Kind::Same(ty), &inputs[..], DataType::Boolean);
    works(fixture, class, "same", same)
}

/// Use a member of the engine after `last`, or as a value when there is none.
fn member(
    fixture: &mut Fixture,
    catalog: &Catalog,
    (owner, name): (&str, &str),
    (usage, graph, last): (Usage, visual::document::GraphId, Option<NodeId>),
) -> Made<NodeId> {
    let known = |form: &Form| !matches!(form, Form::Signal { .. });
    let (owner, entry) = catalog.member(owner, name, known).ok_or("no member")?;
    let offer = catalog.offer(owner, entry).ok_or("not offered")?;
    let wire = last.map(|node| {
        let pin = Pin::Next;
        (Endpoint { node, pin }, true)
    });
    let position = Position::new(0, 0);
    fixture.commit(&Refactor::Use(Box::new(Use {
        offer,
        usage,
        graph,
        position,
        wire,
    })))?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let nodes = session.graph().nodes();
    Ok(nodes.map(|node| node.id()).max().ok_or("no node")?)
}

/// The port of `node` at `index` among those its signature gives it.
fn port_at(
    fixture: &Fixture,
    graph: visual::document::GraphId,
    (node, input, index): (NodeId, bool, usize),
) -> Made<Pin> {
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let node = session.graph().node(node).ok_or("no node")?;
    let pins = if input { node.inputs() } else { node.outputs() };
    let mut ports = pins.iter().filter(|spec| matches!(spec.pin, Pin::Port(_)));
    Ok(ports.nth(index).ok_or("no port")?.pin)
}

pub fn hero(fixture: &mut Fixture, catalog: &Catalog) -> Outcome {
    let class = fixture.class("Hero")?;
    let base = catalog.offer_class("CharacterBody2D").ok_or("no class")?;
    let base = Some(fixture.declare(&Refactor::Take(Box::new(base)))?);
    fixture.commit(&Refactor::Reparent { class, base })?;
    let pace = Literal::Float(Float::new(200.0).ok_or("no number")?);
    let speed = fixture.member(class, "speed", DataType::Float, pace)?;
    let export = Some(Box::new(Exported::named("speed")));
    fixture.commit(&Refactor::SetExport { id: speed, export })?;
    let given = vec![port("speed", Literal::default_of(DataType::Float))];
    let moved = fixture.signal(class, "moved", given)?;

    let known = |form: &Form| matches!(form, Form::Method { .. });
    let asked = catalog.member("CharacterBody2D", "_physics_process", known);
    let (owner, entry) = asked.ok_or("no method")?;
    let offer = catalog.offer(owner, entry).ok_or("not offered")?;
    let inherited = Inherited::Offered(Box::new(offer));
    let made = fixture.commit(&Refactor::Override { class, inherited })?;
    let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let entry = session
        .graph()
        .nodes()
        .find(|node| node.kind() == Kind::Entry(id))
        .map(|node| node.id())
        .ok_or("no entry")?;

    let body = "CharacterBody2D";
    let read = (Usage::Call, graph, None);
    let axis = member(fixture, catalog, ("Input", "get_vector"), read)?;
    for (at, action) in ["left", "right", "up", "down"].into_iter().enumerate() {
        let of = Builtin::StringName;
        let parts = visual::graph::Parts::Text(action.into());
        let name = fixture.literal_in(graph, Literal::Builtin(of, parts))?;
        let pin = port_at(fixture, graph, (axis, true, at))?;
        fixture.connect_in(graph, (name, Pin::Value), (axis, pin))?;
    }
    let scale = Kind::Operate(Operator::Scale, Builtin::Vector2);
    let scale = fixture.place_in(graph, scale)?;
    let get = fixture.place_in(graph, Kind::Get(speed))?;
    let direction = port_at(fixture, graph, (axis, false, 0))?;
    fixture.connect_in(graph, (axis, direction), (scale, Pin::Left))?;
    fixture.connect_in(graph, (get, Pin::Value), (scale, Pin::Right))?;
    let write = (Usage::Set, graph, Some(entry));
    let velocity = member(fixture, catalog, (body, "velocity"), write)?;
    fixture.connect_in(graph, (scale, Pin::Result), (velocity, Pin::Value))?;
    let call = (Usage::Call, graph, Some(velocity));
    let slide = member(fixture, catalog, (body, "move_and_slide"), call)?;
    let emit = fixture.place_in(graph, Kind::Emit(moved))?;
    let pin = fixture.port_of_signal(moved, 0)?;
    fixture.connect_in(graph, (get, Pin::Value), (emit, pin))?;
    fixture.connect_in(graph, (slide, Pin::Next), (emit, Pin::Enter))
}

#[test]
fn a_character_moves_as_it_is_asked_and_values_compute_as_in_the_engine() -> Outcome {
    let catalog = catalog::catalog()?;
    let mut fixture = Fixture::new(0x5c3)?;
    sums(&mut fixture)?;
    hero(&mut fixture, &catalog)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input.against(Some(&catalog)))?;
    let project = repository().join("target/game-project-player");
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
            "REALS truetruetruetruetruetruetrue",
            "WHOLES truetruetruetruetruetruetrue",
            "TURNS truetruetruetruetruetrue",
            "COLORS true",
            "AGAIN 16 true",
            "SAME truefalse",
            "MOVES true true true true 320.0",
            "DivideByZero",
            "OutOfRange",
            "NotFinite",
        ],
    );
    Ok(())
}
