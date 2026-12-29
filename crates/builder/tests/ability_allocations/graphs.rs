//! The graphs the meter drives: `Drill` names a row at every node that can,
//! `Backwards` repeats a negative number of times and `Keeping` holds a text and
//! a list of its own across its repetitions.

use crate::slash::{self, Body, Value};
use crate::support::{Fixture, Made, Outcome};
use crate::tables::{seconds, text};
use visual::authoring::Authoring;
use visual::graph::{
    AbilityEvent, AbilityNode, DataType, Element, Kind, Literal, NodeId, Operation, Pin, SymbolId,
};

fn no() -> Literal {
    Literal::Boolean(false)
}

/// A node that acts or waits, entered from `from`, and where it goes on.
fn step(body: &mut Body<'_>, from: Value, node: AbilityNode, values: &[Literal]) -> Made<Value> {
    let placed = body.with(node, values)?;
    body.wire(from, (placed, Pin::Enter))?;
    let out = match node {
        AbilityNode::Commit
        | AbilityNode::Apply
        | AbilityNode::Cue
        | AbilityNode::AddCue
        | AbilityNode::RemoveCue
        | AbilityNode::Send => Pin::Next,
        _ => Pin::Completed,
    };
    Ok((placed, out))
}

fn activated(body: &mut Body<'_>) -> Made<Value> {
    let node = body.node(AbilityNode::On(AbilityEvent::Activated))?;
    Ok((node, Pin::Next))
}

fn repeat(body: &mut Body<'_>, from: Value, times: i64) -> Made<NodeId> {
    let every = [seconds(0.1), Literal::Integer(times)];
    let node = body.with(AbilityNode::Repeat, &every)?;
    body.wire(from, (node, Pin::Enter))?;
    Ok(node)
}

fn drill(fixture: &mut Fixture) -> Outcome {
    let (_, function) = slash::class(fixture, "Drill")?;
    let mut body = Body {
        fixture,
        graph: function.graph,
    };
    let from = activated(&mut body)?;
    let at = step(&mut body, from, AbilityNode::AddCue, &[text("Cue.Guard")])?;
    let at = step(&mut body, at, AbilityNode::Cue, &[text("Cue.Guard"), no()])?;
    let at = step(&mut body, at, AbilityNode::RemoveCue, &[text("Cue.Guard")])?;
    let sent = [text("Event.Strike"), seconds(1.0), no()];
    let at = step(&mut body, at, AbilityNode::Send, &sent)?;
    // Two values that `Hurt` does not read: applying with them asks for no
    // more than the twin, which brings none.
    let valued = [
        text("Hurt"),
        no(),
        text("State.Braced"),
        seconds(1.0),
        text("Event.Strike"),
        seconds(2.0),
    ];
    let at = step(&mut body, at, AbilityNode::Apply, &valued)?;
    let has = body.with(AbilityNode::HasTag, &[text("State.Braced"), no()])?;
    let branch = body.fixture.place_in(body.graph, Kind::Branch)?;
    body.wire((has, Pin::Slot(0)), (branch, Pin::Condition))?;
    body.wire(at, (branch, Pin::Enter))?;
    let repeated = repeat(&mut body, (branch, Pin::False), 2)?;
    step(
        &mut body,
        (repeated, Pin::Body),
        AbilityNode::Apply,
        &valued,
    )?;
    let asked = [text("Event.Strike"), no(), text("Cooldown.Slash")];
    let at = step(
        &mut body,
        (repeated, Pin::Completed),
        AbilityNode::WaitEvent,
        &asked,
    )?;
    let at = step(
        &mut body,
        at,
        AbilityNode::TagAdded,
        &[text("State.Braced")],
    )?;
    let at = step(
        &mut body,
        at,
        AbilityNode::TagRemoved,
        &[text("State.Braced")],
    )?;
    let at = step(
        &mut body,
        at,
        AbilityNode::AttributeChanged,
        &[text("Health")],
    )?;
    let low = [text("Health"), no(), seconds(100_000.0)];
    let at = step(&mut body, at, AbilityNode::Threshold, &low)?;
    let at = step(
        &mut body,
        at,
        AbilityNode::EffectApplied,
        &[text("State.Braced")],
    )?;
    let at = step(&mut body, at, AbilityNode::EffectRemoved, &[text("")])?;
    let end = body.with(AbilityNode::End, &[no()])?;
    body.wire(at, (end, Pin::Enter))?;
    Ok(())
}

fn backwards(fixture: &mut Fixture) -> Outcome {
    let (_, function) = slash::class(fixture, "Backwards")?;
    let mut body = Body {
        fixture,
        graph: function.graph,
    };
    let from = activated(&mut body)?;
    let repeated = repeat(&mut body, from, -2)?;
    step(
        &mut body,
        (repeated, Pin::Body),
        AbilityNode::Apply,
        &[text("Hurt"), no()],
    )?;
    step(
        &mut body,
        (repeated, Pin::Completed),
        AbilityNode::Apply,
        &[text("Hurt"), no()],
    )?;
    Ok(())
}

/// Give the local of the function the value of the member of the class.
fn copied(body: &mut Body<'_>, from: Value, of: SymbolId, into: SymbolId) -> Made<Value> {
    let get = body.fixture.place_in(body.graph, Kind::Get(of))?;
    let set = body.fixture.place_in(body.graph, Kind::Set(into))?;
    body.wire((get, Pin::Value), (set, Pin::Value))?;
    body.wire(from, (set, Pin::Enter))?;
    Ok((set, Pin::Next))
}

fn keeping(fixture: &mut Fixture) -> Outcome {
    let (class, function) = slash::class(fixture, "Keeping")?;
    let words = DataType::List(Element::Integer);
    let name = fixture.member(class, "name", DataType::Text, text("kept"))?;
    let marks = fixture.member(class, "marks", words, Literal::default_of(words))?;
    let own_name = fixture.variable(function.id, "own_name", DataType::Text)?;
    let own_marks = fixture.variable(function.id, "own_marks", words)?;
    let mut body = Body {
        fixture,
        graph: function.graph,
    };
    let from = activated(&mut body)?;
    let at = copied(&mut body, from, name, own_name)?;
    let at = copied(&mut body, at, marks, own_marks)?;
    let repeated = repeat(&mut body, at, 3)?;
    let at = copied(&mut body, (repeated, Pin::Body), own_name, name)?;
    copied(&mut body, at, own_marks, marks)?;
    Ok(())
}

/// Uses a kept text and list in every way the generated code takes them: read,
/// compared, measured, grown, and kept again by a wait that repeats and by one
/// that does not.
fn handing(fixture: &mut Fixture) -> Outcome {
    let (class, function) = slash::class(fixture, "Handing")?;
    let words = DataType::List(Element::Integer);
    let name = fixture.member(class, "name", DataType::Text, text("kept"))?;
    let marks = fixture.member(class, "marks", words, Literal::default_of(words))?;
    let held = fixture.member(class, "held", DataType::Integer, Literal::Integer(0))?;
    let own_name = fixture.variable(function.id, "own_name", DataType::Text)?;
    let own_marks = fixture.variable(function.id, "own_marks", words)?;
    let grown = fixture.variable(function.id, "grown", words)?;
    let graph = function.graph;
    let mut body = Body { fixture, graph };
    let from = activated(&mut body)?;
    let at = copied(&mut body, from, name, own_name)?;
    let at = copied(&mut body, at, marks, own_marks)?;
    let at = copied(&mut body, at, marks, grown)?;
    let repeated = repeat(&mut body, at, 2)?;

    let said = body.fixture.place_in(graph, Kind::Print)?;
    let read = body.fixture.place_in(graph, Kind::Get(own_name))?;
    body.wire((read, Pin::Value), (said, Pin::Message))?;
    body.wire((repeated, Pin::Body), (said, Pin::Enter))?;

    let length = Kind::Collection(Operation::Length, words);
    let length = body.fixture.place_in(graph, length)?;
    let listed = body.fixture.place_in(graph, Kind::Get(own_marks))?;
    let count = body.fixture.place_in(graph, Kind::Set(held))?;
    body.wire((listed, Pin::Value), (length, Pin::Value))?;
    body.wire((length, Pin::Result), (count, Pin::Value))?;
    body.wire((said, Pin::Next), (count, Pin::Enter))?;

    let append = Kind::Collection(Operation::Append, words);
    let append = body.fixture.place_in(graph, append)?;
    let before = body.fixture.place_in(graph, Kind::Get(grown))?;
    let after = body.fixture.place_in(graph, Kind::Set(grown))?;
    let one = body.literal(Literal::Integer(1))?;
    body.wire((before, Pin::Value), (append, Pin::Value))?;
    body.wire(one, (append, Pin::Item))?;
    body.wire((append, Pin::Result), (after, Pin::Value))?;
    body.wire((count, Pin::Next), (after, Pin::Enter))?;
    let at = copied(&mut body, (after, Pin::Next), grown, marks)?;

    let again = repeat(&mut body, at, 1)?;
    copied(&mut body, (again, Pin::Body), own_name, name)?;
    let pause = body.fixture.place_in(graph, Kind::Delay)?;
    let tenth = body.literal(seconds(0.1))?;
    body.wire(tenth, (pause, Pin::Seconds))?;
    body.wire((again, Pin::Completed), (pause, Pin::Enter))?;
    copied(&mut body, (pause, Pin::Completed), own_marks, marks)?;
    Ok(())
}

pub fn game() -> Made<Authoring> {
    let mut fixture = Fixture::new(0x2AC)?;
    slash::tap(&mut fixture)?;
    drill(&mut fixture)?;
    backwards(&mut fixture)?;
    keeping(&mut fixture)?;
    handing(&mut fixture)?;
    slash::tables(
        &fixture.authoring,
        "Tap",
        &["Drill", "Backwards", "Keeping", "Handing"],
    )
}
