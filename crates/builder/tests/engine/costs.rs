//! What generated classes cost in a running game against the same classes
//! written by hand in the same library: each tick, a list, calls to the
//! engine, and what is left after a scene is made and freed many times.

use crate::desk::Desk;
use crate::support::{Made, Outcome, port};
use crate::{player, projectile, repository};
use builder::Profile;
use compiler::{Generated, SourceFile};
use std::fs;
use visual::authoring::Usage;
use visual::graph::{Builtin, DataType, Element, Flow, Kind, Literal, NodeId, Operation, Pin};

const PLAY: &str = include_str!("costs.gd");
const HAND: &str = include_str!("costs_hand.rs");

/// A loop of `body` with as many turns as the first parameter says, then
/// `after`.
fn turns(
    desk: &mut Desk,
    body: &crate::support::Function,
    (first, after): (NodeId, NodeId),
) -> Made<NodeId> {
    let graph = body.graph;
    let turn = desk.put(graph, Kind::Flow(Flow::For))?;
    let zero = desk.value(graph, Literal::Integer(0))?;
    desk.wire(graph, zero, (turn, Pin::First))?;
    let last = desk.fixture.port_of(body.id, true, 0)?;
    desk.wire(graph, (body.entry, last), (turn, Pin::Last))?;
    desk.wire(graph, (turn, Pin::Body), (first, Pin::Enter))?;
    desk.wire(graph, (turn, Pin::Completed), (after, Pin::Enter))?;
    Ok(turn)
}

/// Adds one to each of a hundred numbers in turn, and adds up what they were.
fn mix(desk: &mut Desk, class: visual::graph::SymbolId) -> Outcome {
    let given = vec![port("times", Literal::Integer(0))];
    let gives = vec![port("total", Literal::Integer(0))];
    let mut body = desk.fixture.method(class, "mix", given, gives)?;
    let ty = DataType::List(Element::Integer);
    let items = desk.fixture.variable(body.id, "items", ty)?;
    let sum = desk.fixture.variable(body.id, "sum", DataType::Integer)?;
    let graph = body.graph;
    let ret = desk.fixture.returns(&mut body)?;
    let [keep, write, total] = [items, items, sum].map(|id| desk.put(graph, Kind::Set(id)));
    let (keep, write, total) = (keep?, write?, total?);
    let turn = turns(desk, &body, (total, ret))?;

    let fill = desk.put(graph, Kind::Flow(Flow::For))?;
    for (value, pin) in [(0, Pin::First), (100, Pin::Last)] {
        let value = desk.value(graph, Literal::Integer(value))?;
        desk.wire(graph, value, (fill, pin))?;
    }
    desk.wire(graph, (body.entry, Pin::Next), (fill, Pin::Enter))?;
    desk.wire(graph, (fill, Pin::Body), (keep, Pin::Enter))?;
    desk.wire(graph, (fill, Pin::Completed), (turn, Pin::Enter))?;
    let append = desk.put(graph, Kind::Collection(Operation::Append, ty))?;
    let held = desk.put(graph, Kind::Get(items))?;
    desk.give(graph, (held, Pin::Value), append, 0)?;
    desk.give(graph, (fill, Pin::Index), append, 1)?;
    let more = desk.pin(graph, append, true, 0)?;
    desk.wire(graph, more, (keep, Pin::Value))?;

    let at = desk.put(graph, Kind::RemainderInteger)?;
    desk.wire(graph, (turn, Pin::Index), (at, Pin::Left))?;
    let hundred = desk.value(graph, Literal::Integer(100))?;
    desk.wire(graph, hundred, (at, Pin::Right))?;
    let held = desk.put(graph, Kind::Get(items))?;
    let get = desk.put(graph, Kind::Collection(Operation::Get, ty))?;
    desk.give(graph, (held, Pin::Value), get, 0)?;
    desk.give(graph, (at, Pin::Result), get, 1)?;
    let item = desk.pin(graph, get, true, 0)?;
    let add = desk.put(graph, Kind::AddInteger)?;
    let so_far = desk.put(graph, Kind::Get(sum))?;
    desk.wire(graph, (so_far, Pin::Value), (add, Pin::Left))?;
    desk.wire(graph, item, (add, Pin::Right))?;
    desk.wire(graph, (add, Pin::Result), (total, Pin::Value))?;
    let one = desk.value(graph, Literal::Integer(1))?;
    let up = desk.put(graph, Kind::AddInteger)?;
    desk.wire(graph, item, (up, Pin::Left))?;
    desk.wire(graph, one, (up, Pin::Right))?;
    let held = desk.put(graph, Kind::Get(items))?;
    let replace = desk.put(graph, Kind::Collection(Operation::Replace, ty))?;
    desk.give(graph, (held, Pin::Value), replace, 0)?;
    desk.give(graph, (at, Pin::Result), replace, 1)?;
    desk.give(graph, (up, Pin::Result), replace, 2)?;
    let after = desk.pin(graph, replace, true, 0)?;
    desk.wire(graph, after, (write, Pin::Value))?;
    desk.chain(graph, &[total, write])?;

    let out = desk.fixture.port_of(body.id, false, 0)?;
    let end = desk.put(graph, Kind::Get(sum))?;
    desk.wire(graph, (end, Pin::Value), (ret, out))
}

/// Moves the node a little and reads where it is, again and again.
fn walk(desk: &mut Desk, class: visual::graph::SymbolId) -> Outcome {
    let given = vec![port("times", Literal::Integer(0))];
    let gives = vec![port("reached", Literal::default_of(DataType::Float))];
    let mut body = desk.fixture.method(class, "walk", given, gives)?;
    let graph = body.graph;
    let ret = desk.fixture.returns(&mut body)?;
    let step = desk.uses(graph, ("Node2D", "translate"), Usage::Call)?;
    let offset = desk.put(graph, Kind::Compose(Builtin::Vector2))?;
    desk.fixed(graph, crate::desk::number(0.5)?, offset, 0)?;
    let offset = desk.pin(graph, offset, true, 0)?;
    desk.give(graph, offset, step, 0)?;
    let turn = turns(desk, &body, (step, ret))?;
    desk.wire(graph, (body.entry, Pin::Next), (turn, Pin::Enter))?;
    let read = desk.uses(graph, ("Node2D", "position"), Usage::Get)?;
    let read = desk.pin(graph, read, true, 0)?;
    let apart = desk.put(graph, Kind::Decompose(Builtin::Vector2))?;
    desk.wire(graph, read, (apart, Pin::Value))?;
    let along = desk.pin(graph, apart, true, 0)?;
    let out = desk.fixture.port_of(body.id, false, 0)?;
    desk.wire(graph, along, (ret, out))
}

/// Gives the engine the same text again and again.
fn label(desk: &mut Desk, class: visual::graph::SymbolId) -> Outcome {
    let given = vec![port("times", Literal::Integer(0))];
    let gives = vec![port("total", Literal::Integer(0))];
    let mut body = desk.fixture.method(class, "label", given, gives)?;
    let graph = body.graph;
    let ret = desk.fixture.returns(&mut body)?;
    let say = desk.uses(graph, ("Node", "editor_description"), Usage::Set)?;
    let text = Literal::Text("a label that stays the same".into());
    desk.fixed(graph, text, say, 0)?;
    let turn = turns(desk, &body, (say, ret))?;
    desk.wire(graph, (body.entry, Pin::Next), (turn, Pin::Enter))?;
    desk.fixed(graph, Literal::Integer(1), ret, 0)
}

fn with_hand(mut made: Generated) -> Made<Generated> {
    made.files.push(SourceFile {
        path: String::from("src/hand.rs"),
        text: String::from(HAND),
    });
    let mut files = made.files.iter_mut();
    let lib = files.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    let with = "mod functions;\n#[allow(unsafe_code)]\nmod hand;\n";
    lib.text = lib.text.replace("mod functions;\n", with);
    Ok(made)
}

#[test]
#[ignore = "measures a running game; run by hand with nothing else running"]
fn generated_classes_are_measured_in_the_engine() -> Outcome {
    let mut desk = Desk::new(0xc057)?;
    let engine = crate::catalog::catalog()?;
    player::hero(&mut desk.fixture, &engine)?;
    projectile::shot(&mut desk)?;
    let class = desk.class("Worker", "Node2D")?;
    mix(&mut desk, class)?;
    walk(&mut desk, class)?;
    label(&mut desk, class)?;
    let made = with_hand(desk.made()?)?;
    let printed = desk.run_of(&made, "game-project-costs", PLAY, &[], Profile::Release)?;
    assert!(printed.contains("END"), "{printed}");
    assert!(!printed.contains("fault"), "{printed}");
    let place = repository().join("artifacts/retest/language");
    fs::create_dir_all(&place)?;
    let rows = printed
        .lines()
        .filter_map(|line| line.strip_prefix("COST\t"));
    let rows: Vec<&str> = rows.collect();
    Ok(fs::write(place.join("engine-costs.tsv"), rows.join("\n"))?)
}
