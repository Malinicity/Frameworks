//! The jobs that take a while: each starts, ends, is stopped and loses what
//! does it; and the controls that show a value.

use crate::desk::Desk;
use crate::expect;
use crate::support::{Made, Outcome};
use crate::wrap::Wrap;
use visual::graph::{
    Builtin, Kind, Literal, Moved, NodeId, Parts, Pin, Service, Space, SymbolId, Until,
};

const PLAY: &str = r#"extends SceneTree
var show
var body
var agent
var time = 0.0
var at = 0
var plan = []
var walks = true
var changes = 0
func wave():
	var held = AnimationLibrary.new()
	for name in ["wave", "long"]:
		var one = Animation.new()
		one.length = 0.1 if name == "wave" else 5.0
		held.add_animation(name, one)
	var player = AnimationPlayer.new()
	player.name = "Player"
	player.add_animation_library("", held)
	return player
func tone(seconds):
	var held = AudioStreamWAV.new()
	held.format = AudioStreamWAV.FORMAT_8_BITS
	held.mix_rate = 8000
	var data = PackedByteArray()
	data.resize(int(8000 * seconds))
	held.data = data
	return held
func _initialize():
	show = Show.new()
	root.add_child(show)
	show.add_child(wave())
	var voice = AudioStreamPlayer.new()
	voice.name = "Voice"
	voice.stream = tone(0.1)
	show.add_child(voice)
	var box = Sprite2D.new()
	box.name = "Box"
	show.add_child(box)
	var region = NavigationRegion2D.new()
	var floor = NavigationPolygon.new()
	floor.vertices = PackedVector2Array([Vector2(0, 0), Vector2(400, 0), Vector2(400, 100), Vector2(0, 100)])
	floor.add_polygon(PackedInt32Array([0, 1, 2, 3]))
	region.navigation_polygon = floor
	root.add_child(region)
	body = Node2D.new()
	body.name = "Body"
	body.position = Vector2(10, 50)
	show.add_child(body)
	agent = NavigationAgent2D.new()
	agent.name = "Agent"
	agent.path_desired_distance = 4.0
	agent.target_desired_distance = 4.0
	body.add_child(agent)
	print("EARLY ", show.walk(agent, Vector2(100, 50)))
	print("NONE ", show.play(show.get_node("Player"), "other", 1.0, false), " ", show.turn(box, ^"missing", 1.0, 1.0, false), " ", show.turn(box, ^"visible", 1.0, 1.0, false))
	controls()
	plan = [
		[0.2, func(): show.go_wave.emit()],
		[0.6, func(): show.play(show.get_node("Player"), "long", 1.0, false)],
		[0.7, func(): show.go_wave.emit(); show.get_node("Player").play("long")],
		[1.0, func(): show.go_wave.emit(); show.get_node("Player").stop()],
		[1.3, func(): show.go_tone.emit()],
		[2.0, func(): voice.stream = tone(5.0); show.go_tone.emit()],
		[2.2, func(): voice.stop()],
		[2.5, func(): show.go_turn.emit()],
		[2.9, func(): print("AT ", box.position, " ", box.modulate)],
		[3.0, func(): show.go_turn.emit(); box.free()],
		[3.3, func(): show.go_walk.emit()],
		[4.5, func(): print("BODY ", body.position.distance_to(Vector2(100, 50)) < 8.0); agent.target_position = Vector2(50, 50)],
		[5.0, func(): show.go_far.emit()],
		[8.5, func(): show.go_walk.emit(); walks = false; agent.free()],
		[8.8, func(): show.go_wave.emit(); show.get_node("Player").free()],
		[9.2, func(): quit()],
	]
func controls():
	var bar = ProgressBar.new()
	var label = Label.new()
	var line = LineEdit.new()
	for held in [bar, label, line]:
		show.add_child(held)
	bar.value_changed.connect(func(_value): changes += 1)
	for value in [30.0, 30.0, 30.0, 45.0]:
		show.value(bar, value)
	show.text(label, "Lives 3")
	show.text(label, "Lives 3")
	show.words(line, "Ana")
	print("SHOWN ", bar.value, " ", changes, " ", label.text, " ", line.text)
func _process(delta):
	time += delta
	while at < plan.size() and time >= plan[at][0]:
		at += 1
		plan[at - 1][1].call()
	return false
func _physics_process(delta):
	if walks and time > 3.3:
		body.position += show.head(agent, 150.0)[0] * delta
	return false
"#;

fn text(value: &str) -> Literal {
    Literal::Text(value.into())
}

fn path(value: &str) -> Literal {
    Literal::Builtin(Builtin::NodePath, Parts::Text(value.into()))
}

/// When `signal` arrives, do `service` with the node at `place` and what
/// `fixed` says, wait for its end and say how it ended.
fn waits(
    desk: &mut Desk,
    class: SymbolId,
    (signal, place): (&str, &str),
    (service, of): (Service, &str),
    fixed: &[(usize, Literal)],
) -> Outcome {
    let of = desk.taken(of)?;
    let go = desk.fixture.signal(class, signal, vec![])?;
    let body = desk
        .fixture
        .method(class, &["does_", signal].concat(), vec![], vec![])?;
    let graph = body.graph;
    let heard = desk.put(graph, Kind::Handler(go))?;
    let find = desk.put(graph, Kind::Service(Service::Find, Some(of)))?;
    desk.fixed(graph, path(place), find, 0)?;
    let job = desk.put(graph, Kind::Service(service, Some(of)))?;
    let found = desk.pin(graph, find, true, 0)?;
    desk.give(graph, found, job, 0)?;
    for (at, value) in fixed {
        desk.fixed(graph, value.clone(), job, *at)?;
    }
    desk.chain(graph, &[heard, find, job])?;
    for (way, said) in [(Pin::Completed, " ended"), (Pin::False, " failed")] {
        let print: NodeId = desk.put(graph, Kind::Print)?;
        let words = desk.value(graph, text(&[signal, said].concat()))?;
        desk.wire(graph, words, (print, Pin::Message))?;
        desk.wire(graph, (job, way), (print, Pin::Enter))?;
    }
    Ok(())
}

fn number(value: f64) -> Made<Literal> {
    crate::desk::number(value)
}

fn point(x: f64, y: f64) -> Made<Literal> {
    let parts = [x, y].map(visual::graph::Float::new);
    let [Some(x), Some(y)] = parts else {
        return Err("no number".into());
    };
    let parts = Parts::Reals([x, y].into());
    Ok(Literal::Builtin(Builtin::Vector2, parts))
}

#[test]
fn what_takes_a_while_ends_fails_or_is_lost() -> Outcome {
    let mut desk = Desk::new(0x1a57)?;
    let class = desk.class("Show", "Node2D")?;
    let animate = Service::Animate(Until::Ended);
    let player = "AnimationPlayer";
    waits(
        &mut desk,
        class,
        ("go_wave", "Player"),
        (animate, player),
        &[(1, text("wave"))],
    )?;
    let sound = Service::Sound(Until::Ended);
    waits(
        &mut desk,
        class,
        ("go_tone", "Voice"),
        (sound, "AudioStreamPlayer"),
        &[],
    )?;
    let turn = Service::Change(Moved::Number, Until::Ended);
    let given = [
        (1, path("position:x")),
        (2, number(50.0)?),
        (3, number(0.2)?),
        (4, Literal::Boolean(true)),
    ];
    waits(
        &mut desk,
        class,
        ("go_turn", "Box"),
        (turn, "Node2D"),
        &given,
    )?;
    let walk = Service::Walk(Space::Plane, Until::Ended);
    let agent = "NavigationAgent2D";
    for (signal, target) in [("go_walk", (100.0, 50.0)), ("go_far", (390.0, 900.0))] {
        let target = [(1, point(target.0, target.1)?)];
        waits(
            &mut desk,
            class,
            (signal, "Body/Agent"),
            (walk, agent),
            &target,
        )?;
    }
    let [player, agent, node, bar, label, line] =
        [player, agent, "Node2D", "ProgressBar", "Label", "LineEdit"].map(|name| desk.taken(name));
    let started = Until::Started;
    let mut wrap = Wrap {
        fixture: &mut desk.fixture,
        of: class,
    };
    let number = Service::Change(Moved::Number, started);
    for (name, service, of) in [
        ("play", Service::Animate(started), player?),
        ("turn", number, node?),
        ("walk", Service::Walk(Space::Plane, started), agent?),
        ("head", Service::Head(Space::Plane), desk_agent(&wrap)?),
        ("value", Service::ShowValue, bar?),
        ("text", Service::ShowText, label?),
        ("words", Service::ShowText, line?),
    ] {
        wrap.add(name, Kind::Service(service, Some(of)), &[])?;
    }
    let printed = desk.play("game-project-lasting", PLAY, &[])?;
    expect(
        &printed,
        &[
            "EARLY false",
            "NONE false false false",
            "SHOWN 45.0 0 Lives 3 Ana",
            "go_wave ended",
            "go_wave failed",
            "go_wave failed",
            "go_tone ended",
            "go_tone failed",
            "go_turn ended",
            "AT (50.0, 0.0)",
            "go_turn failed",
            "go_walk ended",
            "BODY true",
            "go_far failed",
            "go_walk failed",
            "go_wave failed",
        ],
    );
    assert!(!printed.contains("fault"), "{printed}");
    Ok(())
}

fn desk_agent(wrap: &Wrap<'_>) -> Made<SymbolId> {
    let held = wrap.fixture.authoring.symbols();
    let found = held.native_named("NavigationAgent2D");
    Ok(found.ok_or("no agent")?.id)
}
