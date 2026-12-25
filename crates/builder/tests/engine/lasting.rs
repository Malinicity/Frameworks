//! The jobs that take a while: each starts, ends, is stopped and loses what
//! does it; and the controls that show a value.

use crate::desk::Desk;
use crate::expect;
use crate::support::{Made, Outcome};
use crate::wrap::Wrap;
use visual::graph::{
    Builtin, Kind, Literal, Moved, NodeId, Parts, Pin, Service, Space, SymbolId, Until,
};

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
    let printed = desk.play("game-project-lasting", "lasting", &[])?;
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
            "RETAKEN",
            "go_walk failed",
            "go_wave failed",
        ],
    );
    // The far place is off the floor: the walk there fails by itself, not
    // because its agent is taken for another walk later.
    let failed = printed.find("go_far failed");
    let retaken = printed.find("RETAKEN");
    assert!(failed < retaken, "{printed}");
    assert!(!printed.contains("fault"), "{printed}");
    Ok(())
}

fn desk_agent(wrap: &Wrap<'_>) -> Made<SymbolId> {
    let held = wrap.fixture.authoring.symbols();
    let found = held.native_named("NavigationAgent2D");
    Ok(found.ok_or("no agent")?.id)
}
