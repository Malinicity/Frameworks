//! Documents whose literals read like names the generated code imports.

use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::Authoring;
use visual::graph::{DataType, Key, Kind, Literal, Operation, Pin};

/// Texts that mention what a module may import, and one with quotes, a new
/// line and characters outside ASCII.
pub const TERMS: [&str; 7] = [
    "OrderedMap",
    "OrderedSet",
    "Node",
    "GString",
    "Ref",
    "support",
    "functions::say \"quoted\"\nñ ☃",
];

/// A function `name` that returns `text`.
fn say(fixture: &mut Fixture, name: &str, text: &str) -> Outcome {
    let out = port("out", Literal::Text(Box::default()));
    let mut function = fixture.function(name, vec![], vec![out])?;
    let ret = fixture.returns(&mut function)?;
    let pin = fixture.port_of(function.id, false, 0)?;
    let held = fixture.literal_in(function.graph, Literal::Text(text.into()))?;
    fixture.connect_in(function.graph, (held, Pin::Value), (ret, pin))?;
    fixture.connect_in(
        function.graph,
        (function.entry, Pin::Next),
        (ret, Pin::Enter),
    )
}

/// A function `sized` that uses a set as a type: two, after inserting one
/// item into a set of one.
fn sized(fixture: &mut Fixture) -> Outcome {
    let out = port("out", Literal::Integer(0));
    let mut function = fixture.function("sized", vec![], vec![out])?;
    let ret = fixture.returns(&mut function)?;
    let pin = fixture.port_of(function.id, false, 0)?;
    let graph = function.graph;
    let ty = DataType::Set(Key::Integer);
    let start = Literal::Set {
        of: Key::Integer,
        items: Box::from([Literal::Integer(1)]),
    };
    let start = fixture.literal_in(graph, start)?;
    let item = fixture.literal_in(graph, Literal::Integer(2))?;
    let insert = fixture.place_in(graph, Kind::Collection(Operation::Insert, ty))?;
    let length = fixture.place_in(graph, Kind::Collection(Operation::Length, ty))?;
    fixture.connect_in(graph, (start, Pin::Value), (insert, Pin::Value))?;
    fixture.connect_in(graph, (item, Pin::Value), (insert, Pin::Item))?;
    fixture.connect_in(graph, (insert, Pin::Result), (length, Pin::Value))?;
    fixture.connect_in(graph, (length, Pin::Result), (ret, pin))?;
    fixture.connect_in(graph, (function.entry, Pin::Next), (ret, Pin::Enter))
}

/// A document with one function, returning `term`, and no class.
pub fn returning(term: &str) -> Made<Authoring> {
    let mut fixture = Fixture::new(13)?;
    say(&mut fixture, "say", term)?;
    Ok(fixture.authoring)
}

/// Every term returned by its own function, `say_0` onwards, and `sized`.
pub fn every() -> Made<Authoring> {
    let mut fixture = Fixture::new(13)?;
    for (at, term) in TERMS.iter().enumerate() {
        say(&mut fixture, &["say_", &at.to_string()].concat(), term)?;
    }
    sized(&mut fixture)?;
    Ok(fixture.authoring)
}
