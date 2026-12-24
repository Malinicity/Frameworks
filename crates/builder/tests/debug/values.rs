//! What a running Debug build says of the values its frames cannot give, one
//! of every type a graph can hold, and of the instances it ran.

use crate::fixture::{SAY, installed_of, lines_with, session, within};
use crate::support::{Fixture, Made, Outcome, port};
use compiler::{Generated, Input, Label, compile};
use debugger::{Local, Session, Shown, Stop};
use std::time::Duration;
use visual::authoring::Refactor;
use visual::catalog::{Availability, Catalog, Owner};
use visual::graph::{
    Builtin, DataType, Element, Float, Key, Kind, Literal, Operation, Parts, Pin, Service, SymbolId,
};
use visual::semantic::{Holding, NativeSort};

/// The engine class whose objects go with the last that holds them.
fn counted() -> Option<Catalog> {
    let class = |name: &str, lineage: &[&str]| Owner {
        name: name.into(),
        sort: NativeSort::Class,
        holding: Holding::Counted,
        lineage: lineage.iter().map(|held| Box::from(*held)).collect(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    };
    let owners = Vec::from([class("Object", &[]), class("RefCounted", &["Object"])]);
    Catalog::new("4.8", owners, Vec::new())
}

fn reals(held: &[f64]) -> Parts {
    Parts::Reals(held.iter().filter_map(|held| Float::new(*held)).collect())
}

/// `say` shows one value of each type in `probe`, then `spawn` makes an object
/// that is gone when it returns, then `say` prints.
fn program() -> Made<Generated> {
    let mut fixture = Fixture::new(5)?;
    let (kind, cases) = fixture.enumeration("Kind", &["Small", "Large"])?;
    let large = *cases.get(1).ok_or("no case")?;
    let stats = fixture.declare(&Refactor::CreateStructure)?;
    fixture.commit(&Refactor::Rename {
        id: stats,
        name: "Stats".into(),
    })?;
    let fields = vec![
        port("label", Literal::Text("orc".into())),
        port("level", Literal::Integer(3)),
    ];
    fixture.commit(&Refactor::SetFields { id: stats, fields })?;
    let class = fixture.class("Shell")?;
    let catalog = counted().ok_or("the catalog is not well formed")?;
    let base = catalog.offer_class("RefCounted").ok_or("no RefCounted")?;
    let base = Box::new(base);
    fixture.commit(&Refactor::Extend { class, base })?;
    let greet = fixture.method(class, "greet", vec![], vec![])?;
    print_in(&mut fixture, (greet.graph, greet.entry), "greet")?;

    let inputs = vec![
        port("said", Literal::Text("".into())),
        port(
            "tag",
            Literal::Builtin(Builtin::StringName, Parts::Text("tag".into())),
        ),
        port(
            "at",
            Literal::Builtin(Builtin::Vector3, reals(&[1.0, 2.5, 3.0])),
        ),
        port(
            "tint",
            Literal::Builtin(Builtin::Color, reals(&[1.0, 0.0, 0.5, 1.0])),
        ),
        port(
            "items",
            Literal::List {
                of: Element::Integer,
                items: [1, 2, 3].map(Literal::Integer).into(),
            },
        ),
        port(
            "odds",
            Literal::Map {
                key: Key::Text,
                of: Element::Integer,
                entries: [(Literal::Text("a".into()), Literal::Integer(1))].into(),
            },
        ),
        port(
            "bag",
            Literal::Set {
                of: Key::Integer,
                items: [Literal::Integer(4)].into(),
            },
        ),
        port(
            "size",
            Literal::Case {
                of: kind,
                case: large,
            },
        ),
        port("who", Literal::default_of(DataType::Struct(stats))),
        port("nobody", Literal::Null(class)),
    ];
    let count = port("count", Literal::Integer(0));
    let mut probe = fixture.function("probe", inputs, vec![count])?;
    let said = fixture.port_of(probe.id, true, 0)?;
    // What a statement gives a local is written as well as what a call was
    // given: a variable that is set, and a list grown where it lives.
    let kept = fixture.variable(probe.id, "kept", DataType::Text)?;
    let list = DataType::List(Element::Integer);
    let grown = fixture.variable(probe.id, "grown", list)?;
    let graph = probe.graph;
    let keep = fixture.place_in(graph, Kind::Set(kept))?;
    let get = fixture.place_in(graph, Kind::Get(grown))?;
    let append = fixture.place_in(graph, Kind::Collection(Operation::Append, list))?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let set = fixture.place_in(graph, Kind::Set(grown))?;
    let print = fixture.place_in(graph, Kind::Print)?;
    let message = fixture.place_in(graph, Kind::Get(kept))?;
    let after = fixture.place_in(graph, Kind::Get(grown))?;
    let length = fixture.place_in(graph, Kind::Collection(Operation::Length, list))?;
    let returns = fixture.returns(&mut probe)?;
    let out = fixture.port_of(probe.id, false, 0)?;
    for (from, to) in [
        ((probe.entry, said), (keep, Pin::Value)),
        ((get, Pin::Value), (append, Pin::Value)),
        ((one, Pin::Value), (append, Pin::Item)),
        ((append, Pin::Result), (set, Pin::Value)),
        ((message, Pin::Value), (print, Pin::Message)),
        ((after, Pin::Value), (length, Pin::Value)),
        ((length, Pin::Result), (returns, out)),
        ((probe.entry, Pin::Next), (keep, Pin::Enter)),
        ((keep, Pin::Next), (set, Pin::Enter)),
        ((set, Pin::Next), (print, Pin::Enter)),
        ((print, Pin::Next), (returns, Pin::Enter)),
    ] {
        fixture.connect_in(graph, from, to)?;
    }

    let spawn = spawning(&mut fixture, class, greet.id)?;
    let text = port("text", Literal::Text("".into()));
    let say = fixture.function("say", vec![text], vec![])?;
    let text = fixture.port_of(say.id, true, 0)?;
    let called = fixture.place_in(say.graph, Kind::Call(probe.id))?;
    fixture.connect_in(say.graph, (say.entry, text), (called, said))?;
    fixture.connect_in(say.graph, (say.entry, Pin::Next), (called, Pin::Enter))?;
    let spawned = fixture.place_in(say.graph, Kind::Call(spawn))?;
    fixture.connect_in(say.graph, (called, Pin::Next), (spawned, Pin::Enter))?;
    let done = fixture.place_in(say.graph, Kind::Print)?;
    let word = fixture.literal_in(say.graph, Literal::Text("done".into()))?;
    fixture.connect_in(say.graph, (word, Pin::Value), (done, Pin::Message))?;
    fixture.connect_in(say.graph, (spawned, Pin::Next), (done, Pin::Enter))?;

    Ok(compile(&Input::capture(&fixture.authoring, |_| None)?)?)
}

fn print_in(
    fixture: &mut Fixture,
    (graph, entry): (visual::document::GraphId, visual::graph::NodeId),
    word: &str,
) -> Outcome {
    let print = fixture.place_in(graph, Kind::Print)?;
    let word = fixture.literal_in(graph, Literal::Text(word.into()))?;
    fixture.connect_in(graph, (word, Pin::Value), (print, Pin::Message))?;
    fixture.connect_in(graph, (entry, Pin::Next), (print, Pin::Enter))?;
    Ok(())
}

fn spawning(fixture: &mut Fixture, class: SymbolId, greet: SymbolId) -> Made<SymbolId> {
    let spawn = fixture.function("spawn", vec![], vec![])?;
    let made = fixture.place_in(spawn.graph, Kind::Service(Service::Create, Some(class)))?;
    let called = fixture.place_in(spawn.graph, Kind::Call(greet))?;
    fixture.connect_in(spawn.graph, (spawn.entry, Pin::Next), (made, Pin::Enter))?;
    fixture.connect_in(spawn.graph, (made, Pin::Next), (called, Pin::Enter))?;
    fixture.connect_in(spawn.graph, (made, Pin::Slot(0)), (called, Pin::Target))?;
    Ok(spawn.id)
}

fn reach(debug: &mut Session) -> Made<Shown> {
    let stop = debug.run(Duration::from_secs(90))?;
    if !matches!(stop, Stop::Breakpoint { .. }) {
        return Err("expected a breakpoint".into());
    }
    Ok(debug.shown().ok_or("the game wrote nothing")?)
}

#[test]
fn every_type_is_written_as_text_and_a_freed_instance_is_told() -> Outcome {
    let held = installed_of(program()?, "values", SAY)?;
    let mut debug = session(&held, None)?;
    debug.follow_values(compiler::VALUES_SYMBOL, compiler::PASSED_SYMBOL);
    let prints = lines_with(&held, "support::print(");
    let probed = within(&held, prints.clone(), "pub fn probe_")?;
    let done = within(&held, prints, "pub fn say_")?;
    for point in probed.into_iter().chain(done) {
        debug.add_breakpoint(point)?;
    }

    let shown = reach(&mut debug)?;
    debug.stack()?;
    let Local::Known(frame) = debug.local_of(0, "_shown_frame", 8) else {
        return Err("the activation has no number".into());
    };
    let readable = held.generated.map.readable.iter();
    let probe = readable
        .into_iter()
        .find(|held| held.values.iter().any(|value| value.ty == "Stats"))
        .ok_or("nothing of probe is offered")?;
    let written: Vec<(&str, &str)> = (0..)
        .zip(&probe.values)
        .filter(|(_, value)| value.scalar.is_none())
        .filter_map(|(at, value)| {
            let found = shown.value(frame, at)?;
            Some((value.ty.as_str(), found.text.as_str()))
        })
        .collect();
    let expected = [
        ("String", "\"hello from the graph\""),
        ("StringName", "&\"tag\""),
        ("Vector3", "(1, 2.5, 3)"),
        ("Color", "(1, 0, 0.5, 1)"),
        ("Array[int]", "[1, 2, 3]"),
        ("Dictionary[String, int]", "{\"a\": 1}"),
        ("Set[int]", "{4}"),
        ("Kind", "Kind.Large"),
        ("Stats", "Stats { label: \"orc\", level: 3 }"),
        ("Shell", "null"),
    ];
    for wanted in expected {
        assert!(written.contains(&wanted), "{wanted:?} in {written:?}");
    }
    assert!(shown.steps > 0);
    let variables: Vec<&str> = (0..)
        .zip(&probe.values)
        .filter(|(_, value)| matches!(value.label, Label::Variable(_)))
        .filter_map(|(at, _)| Some(shown.value(frame, at)?.text.as_str()))
        .collect();
    for wanted in ["\"hello from the graph\"", "[1]"] {
        assert!(variables.contains(&wanted), "{wanted} in {variables:?}");
    }

    let shown = reach(&mut debug)?;
    let lived: Vec<(&str, bool)> = shown
        .instances
        .iter()
        .filter_map(|held_one| {
            let class = usize::try_from(held_one.class).ok()?;
            let class = held.generated.map.classes.get(class)?;
            Some((class.name.as_str(), held_one.alive))
        })
        .collect();
    assert_eq!(lived, [("Shell", false)]);
    Ok(())
}
