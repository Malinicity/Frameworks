//! Timelines: what they pass and show at each step, whatever they are told.

use crate::desk::Desk;
use crate::expect;
use crate::support::{Made, Outcome, port};
use visual::authoring::Refactor;
use visual::graph::{Builtin, DataType, Element, Float, Kind, Literal, NodeId, Pin, SymbolId};
use visual::semantic::{
    Clock, Command, FINISHED, FOUND, Held, Lanes, Row, Table, Timeline, TrackSort, UPDATED,
};

fn real(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("no number")?)
}

/// A timeline of a second with a track that goes from 0 to 10, and two of
/// events, with one at the same time in both.
fn timeline(desk: &mut Desk, class: SymbolId, name: &str, repeats: bool) -> Made<SymbolId> {
    let id = desk.fixture.declare(&Refactor::CreateTimeline(class))?;
    let name = name.into();
    desk.fixture.commit(&Refactor::Rename { id, name })?;
    let mut held = Timeline::new(class);
    (held.length, held.repeats) = (Float::ONE, repeats);
    held.clock = Clock::Physics;
    for (sort, name, times) in [
        (TrackSort::Float, "fade", &[0.0, 1.0][..]),
        (TrackSort::Event, "b", &[0.5, 0.75]),
        (TrackSort::Event, "a", &[0.0, 0.5, 1.0]),
    ] {
        let track = held.add_track(sort, name).map_err(|e| e.message())?;
        for time in times {
            let mut value = Lanes::default();
            if let (TrackSort::Float, Some(lane)) = (sort, value.first_mut()) {
                *lane = real(time * 10.0)?;
            }
            let added = held.add_key(track, real(*time)?, value);
            added.map_err(|e| e.message())?;
        }
    }
    let what = Box::new(Held::Timeline(held));
    desk.fixture.commit(&Refactor::SetContent { id, what })?;
    Ok(id)
}

fn emit(desk: &mut Desk, graph: visual::document::GraphId, signal: SymbolId) -> Made<NodeId> {
    desk.put(graph, Kind::Emit(signal))
}

/// Signals that tell the timeline each order, and one for each thing it says.
fn heard(desk: &mut Desk, class: SymbolId, name: &str, repeats: bool) -> Outcome {
    let id = timeline(desk, class, &["line_", name].concat(), repeats)?;
    let named = |rest: &str| [name, "_", rest].concat();
    let body = desk.fixture.method(class, &named("runs"), vec![], vec![])?;
    let graph = body.graph;
    let node = desk.put(graph, Kind::Timeline(id))?;
    let number = || port("value", Literal::Float(Float::ZERO));
    for (command, word) in [
        (Command::Play, "play"),
        (Command::PlayFromStart, "play_from_start"),
        (Command::Reverse, "reverse"),
        (Command::ReverseFromEnd, "reverse_from_end"),
        (Command::Stop, "stop"),
        (Command::SetTime, "set_time"),
        (Command::SetRate, "set_rate"),
    ] {
        let takes = command.takes();
        let ports = takes.iter().map(|_| number()).collect();
        let signal = desk.fixture.signal(class, &named(word), ports)?;
        let heard = desk.put(graph, Kind::Handler(signal))?;
        desk.wire(graph, (heard, Pin::Next), (node, command.pin()))?;
        if let Some(pin) = takes {
            let given = desk.pin(graph, heard, true, 0)?;
            desk.wire(graph, given, (node, pin))?;
        }
    }
    let text = port("what", Literal::Text("".into()));
    let passed = desk.fixture.signal(class, &named("passed"), vec![text])?;
    let numbers = vec![
        port("at", Literal::Float(Float::ZERO)),
        port("fade", Literal::Float(Float::ZERO)),
    ];
    let moved = desk.fixture.signal(class, &named("moved"), numbers)?;
    let done = desk.fixture.signal(class, &named("done"), vec![])?;
    let held = desk.fixture.authoring.symbols().content(id);
    let tracks = held.and_then(|held| held.timeline()).ok_or("no timeline")?;
    let tracks: Vec<_> = tracks
        .tracks
        .iter()
        .map(|t| (t.pin(), t.name.clone()))
        .collect();
    let says = emit(desk, graph, moved)?;
    desk.give(graph, (node, Pin::Value), says, 0)?;
    desk.wire(graph, (node, UPDATED), (says, Pin::Enter))?;
    for (pin, track) in tracks {
        if &*track == "fade" {
            desk.give(graph, (node, pin), says, 1)?;
            continue;
        }
        let event = emit(desk, graph, passed)?;
        desk.fixed(graph, Literal::Text(track), event, 0)?;
        desk.wire(graph, (node, pin), (event, Pin::Enter))?;
    }
    let ends = emit(desk, graph, done)?;
    desk.wire(graph, (node, FINISHED), (ends, Pin::Enter))
}

#[test]
fn a_timeline_passes_each_moment_once_and_in_order() -> Outcome {
    let mut desk = Desk::new(0x71e)?;
    let class = desk.class("Show", "Node")?;
    heard(&mut desk, class, "once", false)?;
    heard(&mut desk, class, "turning", true)?;
    let printed = desk.play("game-project-moving", "moving", &[])?;
    expect(
        &printed,
        &[
            "untold: ",
            "play: a 0.25=2.5",
            "on: b a 0.5=5.0",
            "on: b 0.75=7.5",
            "on: a 1.0=10.0 end",
            "over: ",
            // It was at its end and is told to go on: there it ends again.
            "play again: 1.0=10.0 end",
            "back: b 0.75=7.5",
            "on: b a 0.5=5.0",
            "turn: b 0.75=7.5",
            "jump: b 0.75=7.5",
            "stop: ",
            "whole: a b a b a 1.0=10.0 end",
            "whole back: a b b a a 0.0=0.0 end",
            "wrong: ",
            "none: ",
            "loop: a b a b 0.75=7.5",
            "loop: a a b a 0.5=5.0",
            "two turns: b a a b a b a a b a b 0.75=7.5",
            "loop back: b a a a b 0.75=7.5",
            "freed: b a a a b 0.75=7.5",
            "gone: ",
        ],
    );
    Ok(())
}

/// A table of more rows than one function makes, read by its names.
fn table(desk: &mut Desk, class: SymbolId) -> Outcome {
    let item = desk.fixture.declare(&Refactor::CreateStructure)?;
    let fields = vec![
        port("price", Literal::Integer(5)),
        port("label", Literal::Text("plain".into())),
    ];
    let set = Refactor::SetFields { id: item, fields };
    desk.fixture.commit(&set)?;
    let held = desk.fixture.authoring.symbols().structure(item);
    let ids: Vec<_> = held
        .ok_or("no structure")?
        .fields
        .iter()
        .map(|f| f.id)
        .collect();
    let [price, label] = ids.as_slice() else {
        return Err("two fields".into());
    };
    let table = desk.fixture.declare(&Refactor::CreateTable(item))?;
    let row = |name: &str, fields: Vec<(SymbolId, Literal)>| Row {
        name: name.into(),
        value: Literal::Record {
            of: item,
            fields: fields.into(),
        },
    };
    let text = |value: &str| Literal::Text(value.into());
    let mut rows = vec![
        row(
            "sword",
            vec![(*price, Literal::Integer(90)), (*label, text("Sw\"ord"))],
        ),
        row("Ñandú", vec![(*label, text("a\tb"))]),
    ];
    for at in 0..100 {
        let name = ["row ", &at.to_string()].concat();
        rows.push(row(&name, vec![(*price, Literal::Integer(at))]));
    }
    let what = Box::new(Held::Table(Table {
        of: item,
        rows,
        source: Default::default(),
    }));
    desk.fixture
        .commit(&Refactor::SetContent { id: table, what })?;
    let outputs = vec![
        port("found", Literal::Boolean(false)),
        port("price", Literal::Integer(0)),
        port("label", text("")),
    ];
    let mut body = desk
        .fixture
        .method(class, "find", vec![port("name", text(""))], outputs)?;
    let graph = body.graph;
    let read = desk.put(graph, Kind::Row(table))?;
    let name = desk.pin(graph, body.entry, true, 0)?;
    desk.give(graph, name, read, 0)?;
    let parts = desk.put(graph, Kind::Break(item))?;
    desk.give(graph, (read, Pin::Result), parts, 0)?;
    let ret = desk.fixture.returns(&mut body)?;
    desk.give(graph, (read, FOUND), ret, 0)?;
    for at in 0..2 {
        let part = desk.pin(graph, parts, true, at)?;
        desk.give(graph, part, ret, at + 1)?;
    }
    desk.chain(graph, &[body.entry, ret])?;
    let list = Literal::default_of(DataType::List(Element::Text));
    let mut body = desk
        .fixture
        .method(class, "all", vec![], vec![port("names", list)])?;
    let graph = body.graph;
    let ret = desk.fixture.returns(&mut body)?;
    let names = desk.put(graph, Kind::Rows(table))?;
    desk.give(graph, (names, Pin::Result), ret, 0)?;
    desk.chain(graph, &[body.entry, ret])
}

/// A timeline without length that starts by itself, with a place and a color.
fn instant(desk: &mut Desk, class: SymbolId) -> Outcome {
    let id = desk.fixture.declare(&Refactor::CreateTimeline(class))?;
    let mut held = Timeline::new(class);
    (held.length, held.starts) = (Float::ZERO, true);
    let half = real(0.5)?;
    for sort in [TrackSort::Plane, TrackSort::Color] {
        let track = held
            .add_track(sort, sort.label())
            .map_err(|e| e.message())?;
        let mut value = Lanes::default();
        for lane in value.iter_mut().take(sort.lanes()) {
            *lane = half;
        }
        let added = held.add_key(track, Float::ZERO, value);
        added.map_err(|e| e.message())?;
    }
    let pins: Vec<_> = held
        .tracks
        .iter()
        .map(visual::semantic::Track::pin)
        .collect();
    let what = Box::new(Held::Timeline(held));
    desk.fixture.commit(&Refactor::SetContent { id, what })?;
    let told = vec![
        port("at", Literal::Float(Float::ZERO)),
        port(
            "where",
            Literal::default_of(DataType::Builtin(Builtin::Vector2)),
        ),
        port(
            "tint",
            Literal::default_of(DataType::Builtin(Builtin::Color)),
        ),
    ];
    let told = desk.fixture.signal(class, "told", told)?;
    let over = desk.fixture.signal(class, "over", vec![])?;
    let body = desk.fixture.method(class, "events", vec![], vec![])?;
    let graph = body.graph;
    let node = desk.put(graph, Kind::Timeline(id))?;
    let (says, ends) = (emit(desk, graph, told)?, emit(desk, graph, over)?);
    desk.give(graph, (node, Pin::Value), says, 0)?;
    for (at, pin) in (1..).zip(pins) {
        desk.give(graph, (node, pin), says, at)?;
    }
    desk.wire(graph, (node, UPDATED), (says, Pin::Enter))?;
    desk.wire(graph, (node, FINISHED), (ends, Pin::Enter))
}

#[test]
fn a_table_gives_its_rows_and_an_heir_has_the_timelines_of_its_base() -> Outcome {
    let mut desk = Desk::new(0x7ab1e)?;
    let base = desk.class("Show", "Node")?;
    table(&mut desk, base)?;
    instant(&mut desk, base)?;
    let heir = desk.fixture.class("Child")?;
    let of = Refactor::Reparent {
        class: heir,
        base: Some(base),
    };
    desk.fixture.commit(&of)?;
    let printed = desk.play("game-project-tables", "held", &[])?;
    expect(
        &printed,
        &[
            "sword: [true, 90, \"Sw\\\"ord\"]",
            "Ñandú: [true, 5, \"a\\tb\"]",
            "row 70: [true, 70, \"plain\"]",
            "other: [false, 5, \"plain\"]",
            ": [false, 5, \"plain\"]",
            "102 sword Ñandú",
            "AT 0.0 (0.5, 0.5) (0.5, 0.5, 0.5, 0.5)",
            "OVER",
        ],
    );
    assert_eq!(printed.matches("OVER").count(), 1);
    Ok(())
}
