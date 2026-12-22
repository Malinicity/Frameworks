//! An interface: a bar that follows a signal, choices taken by keyboard and
//! controller, a change of size, and what is left when a control goes.

use crate::desk::{Desk, number};
use crate::expect;
use crate::support::{Made, Outcome, port};
use visual::authoring::Usage;
use visual::graph::{Builtin, DataType, Kind, Listen, Literal, Parts, Pin, SymbolId, Tie};

/// What has health, and says how much is left.
fn health(desk: &mut Desk) -> Made<(SymbolId, SymbolId)> {
    let class = desk.class("Health", "Node")?;
    let left = desk
        .fixture
        .member(class, "left", DataType::Float, number(100.0)?)?;
    let given = Vec::from([port("left", number(0.0)?)]);
    let changed = desk.fixture.signal(class, "changed", given)?;
    let takes = Vec::from([port("amount", number(0.0)?)]);
    let body = desk.fixture.method(class, "hurt", takes, Vec::new())?;
    let graph = body.graph;
    let amount = desk.pin(graph, body.entry, true, 0)?;
    let held = desk.put(graph, Kind::Get(left))?;
    let less = desk.put(graph, Kind::Subtract)?;
    let set = desk.put(graph, Kind::Set(left))?;
    let says = desk.put(graph, Kind::Emit(changed))?;
    desk.give(graph, (held, Pin::Value), less, 0)?;
    desk.give(graph, amount, less, 1)?;
    desk.give(graph, (less, Pin::Result), set, 0)?;
    let now = desk.put(graph, Kind::Get(left))?;
    desk.give(graph, (now, Pin::Value), says, 0)?;
    desk.chain(graph, &[body.entry, set, says])?;
    Ok((class, changed))
}

/// A bar that shows the health it is told to follow.
fn bar(desk: &mut Desk, (health, changed): (SymbolId, SymbolId)) -> Outcome {
    let class = desk.class("Bar", "ProgressBar")?;
    let takes = Vec::from([port("left", number(0.0)?)]);
    let show = desk.fixture.method(class, "show_left", takes, Vec::new())?;
    let graph = show.graph;
    let set = desk.uses(graph, ("Range", "value"), Usage::Set)?;
    let left = desk.pin(graph, show.entry, true, 0)?;
    desk.give(graph, left, set, 0)?;
    desk.chain(graph, &[show.entry, set])?;

    let takes = Vec::from([port("of", Literal::Null(health))]);
    let body = desk.fixture.method(class, "follow", takes, Vec::new())?;
    let tie = Tie::Connect {
        deferred: false,
        once: false,
    };
    let link = Listen {
        tie,
        signal: changed,
        method: Some(show.id),
    };
    let joins = desk.put(body.graph, Kind::Listen(link))?;
    let of = desk.pin(body.graph, body.entry, true, 0)?;
    desk.wire(body.graph, of, (joins, Pin::Target))?;
    desk.chain(body.graph, &[body.entry, joins])?;

    let wide = desk.exported(class, "wide", number(0.0)?)?;
    let graph = body.graph;
    let heard = desk.uses(graph, ("Control", "resized"), Usage::Handler)?;
    let size = desk.uses(graph, ("Control", "size"), Usage::Get)?;
    let parts = desk.put(graph, Kind::Decompose(Builtin::Vector2))?;
    let set = desk.put(graph, Kind::Set(wide))?;
    let size = desk.pin(graph, size, true, 0)?;
    desk.give(graph, size, parts, 0)?;
    let across = desk.pin(graph, parts, true, 0)?;
    desk.give(graph, across, set, 0)?;
    desk.chain(graph, &[heard, set])
}

/// A button that says what it is when it is taken. The first one starts
/// with the focus.
fn choice(desk: &mut Desk) -> Outcome {
    let class = desk.class("Choice", "Button")?;
    let first = desk.exported(class, "first", Literal::Boolean(false))?;
    let given = Vec::from([port("what", Literal::Text("".into()))]);
    let chosen = desk.fixture.signal(class, "chosen", given)?;
    let (graph, ready) = desk.hook(class, "Node", "_ready")?;
    let asks = desk.put(graph, Kind::Branch)?;
    let is = desk.put(graph, Kind::Get(first))?;
    let focus = desk.uses(graph, ("Control", "grab_focus"), Usage::Call)?;
    desk.wire(graph, (is, Pin::Value), (asks, Pin::Condition))?;
    desk.wire(graph, (ready, Pin::Next), (asks, Pin::Enter))?;
    desk.wire(graph, (asks, Pin::True), (focus, Pin::Enter))?;

    let heard = desk.uses(graph, ("BaseButton", "pressed"), Usage::Handler)?;
    let text = desk.uses(graph, ("Button", "text"), Usage::Get)?;
    let says = desk.put(graph, Kind::Emit(chosen))?;
    let text = desk.pin(graph, text, true, 0)?;
    desk.give(graph, text, says, 0)?;
    desk.chain(graph, &[heard, says])
}

#[test]
fn an_interface_follows_takes_choices_and_survives_what_goes() -> Outcome {
    let mut desk = Desk::new(0x1f)?;
    let held = health(&mut desk)?;
    bar(&mut desk, held)?;
    choice(&mut desk)?;
    let printed = desk.play("game-project-interface", "interface", &[])?;
    expect(
        &printed,
        &[
            "BARS 70.0 70.0",
            "LEFT 50.0 1",
            "FLOOR 0.0",
            "FOCUS Play",
            "TAKEN [\"Play\", \"Options\", \"Quit\", \"Options\"]",
            "WIDER 640.0",
            "CLOSED [\"Play\"] false <null>",
        ],
    );
    assert!(!printed.contains("fault"), "{printed}");
    Ok(())
}

#[test]
fn a_text_is_shown_in_the_language_of_the_player() -> Outcome {
    let mut desk = Desk::new(0x20)?;
    let class = desk.class("Sign", "Label")?;
    let body = desk.fixture.method(class, "show_words", vec![], vec![])?;
    let graph = body.graph;
    let words = desk.uses(graph, ("Object", "tr"), Usage::Call)?;
    let play = Literal::Builtin(Builtin::StringName, Parts::Text("Play".into()));
    desk.fixed(graph, play, words, 0)?;
    let shows = desk.uses(graph, ("Label", "text"), Usage::Set)?;
    let said = desk.pin(graph, words, true, 0)?;
    desk.give(graph, said, shows, 0)?;
    desk.chain(graph, &[body.entry, shows])?;
    let printed = desk.play("game-project-spoken", "spoken", &[])?;
    expect(&printed, &["SIGN Jugar", "SIGN Play"]);
    Ok(())
}
