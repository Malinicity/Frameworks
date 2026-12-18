//! Recursions that press on the native stack: many values alive across the
//! call, a structure passed by value and a signal that comes back into the
//! method emitting it.

use crate::support::{Fixture, Function, Made, Outcome, port};
use visual::authoring::Refactor;

use visual::document::GraphId;
use visual::graph::{DataType, Key, Kind, Literal, NodeId, Operation, Pin, SymbolId};

/// How many integers `spread` keeps alive across its call of itself.
const HELD: usize = 400;

fn int(name: &str) -> visual::authoring::PortDraft {
    port(name, Literal::Integer(0))
}

/// Run `to` after the `Next` of `from`.
fn then(fixture: &mut Fixture, graph: GraphId, from: NodeId, to: NodeId) -> Outcome {
    fixture.connect_in(graph, (from, Pin::Next), (to, Pin::Enter))
}

/// A branch on whether `n` of `function` is zero, placed after `from`.
fn until_zero(
    fixture: &mut Fixture,
    graph: GraphId,
    (from, n): (NodeId, (NodeId, Pin)),
) -> Made<NodeId> {
    let zero = Literal::Set {
        of: Key::Integer,
        items: Box::from([Literal::Integer(0)]),
    };
    let stop = fixture.literal_in(graph, zero)?;
    let contains = Kind::Collection(Operation::Contains, DataType::Set(Key::Integer));
    let contains = fixture.place_in(graph, contains)?;
    let branch = fixture.place_in(graph, Kind::Branch)?;
    fixture.connect_in(graph, (stop, Pin::Value), (contains, Pin::Value))?;
    fixture.connect_in(graph, n, (contains, Pin::Item))?;
    fixture.connect_in(graph, (contains, Pin::Result), (branch, Pin::Condition))?;
    then(fixture, graph, from, branch)?;
    Ok(branch)
}

/// `n - 1`.
fn less_one(fixture: &mut Fixture, graph: GraphId, n: (NodeId, Pin)) -> Made<(NodeId, Pin)> {
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let less = fixture.place_in(graph, Kind::SubtractInteger)?;
    fixture.connect_in(graph, n, (less, Pin::Left))?;
    fixture.connect_in(graph, (one, Pin::Value), (less, Pin::Right))?;
    Ok((less, Pin::Result))
}

fn add(
    fixture: &mut Fixture,
    graph: GraphId,
    left: (NodeId, Pin),
    right: (NodeId, Pin),
) -> Made<(NodeId, Pin)> {
    let sum = fixture.place_in(graph, Kind::AddInteger)?;
    fixture.connect_in(graph, left, (sum, Pin::Left))?;
    fixture.connect_in(graph, right, (sum, Pin::Right))?;
    Ok((sum, Pin::Result))
}

/// `spread(n)` holds `n` in every one of its variables, calls itself with
/// `n - 1` and only then adds them all to what came back.
fn spread(fixture: &mut Fixture) -> Outcome {
    let mut f = fixture.function("spread", vec![int("n")], vec![int("total")])?;
    let mut held = Vec::with_capacity(HELD);
    for index in 0..HELD {
        let name = ["cell", &index.to_string()].concat();
        held.push(fixture.variable(f.id, &name, DataType::Integer)?);
    }
    let ret = fixture.returns(&mut f)?;
    let n = (f.entry, fixture.port_of(f.id, true, 0)?);
    let out = (ret, fixture.port_of(f.id, false, 0)?);
    let mut last = f.entry;
    for variable in &held {
        let set = fixture.place_in(f.graph, Kind::Set(*variable))?;
        fixture.connect_in(f.graph, n, (set, Pin::Value))?;
        then(fixture, f.graph, last, set)?;
        last = set;
    }
    let branch = until_zero(fixture, f.graph, (last, n))?;
    let call = fixture.place_in(f.graph, Kind::Call(f.id))?;
    let below = less_one(fixture, f.graph, n)?;
    fixture.connect_in(f.graph, below, (call, n.1))?;
    fixture.connect_in(f.graph, (branch, Pin::False), (call, Pin::Enter))?;
    // Added two by two, so that the expression stays shallow.
    let mut terms = vec![(call, out.1)];
    for variable in &held {
        let get = fixture.place_in(f.graph, Kind::Get(*variable))?;
        terms.push((get, Pin::Value));
    }
    while terms.len() > 1 {
        let mut next = Vec::with_capacity(terms.len() / 2 + 1);
        for pair in terms.chunks(2) {
            next.push(match pair {
                [left, right] => add(fixture, f.graph, *left, *right)?,
                [only] => *only,
                _ => return Err("an empty pair".into()),
            });
        }
        terms = next;
    }
    let total = terms.pop().ok_or("nothing was added")?;
    let deep = fixture.returns(&mut f)?;
    fixture.connect_in(f.graph, total, (deep, out.1))?;
    then(fixture, f.graph, call, deep)?;
    // At zero there is nothing below: `n` itself is the zero to hand back.
    fixture.connect_in(f.graph, n, (ret, out.1))?;
    fixture.connect_in(f.graph, (branch, Pin::True), (ret, Pin::Enter))
}

/// A structure of four fields that each start as `value`.
fn block(fixture: &mut Fixture, name: &str, value: Literal) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateStructure)?;
    fixture.commit(&Refactor::Rename {
        id,
        name: name.into(),
    })?;
    let fields = ["a", "b", "c", "d"]
        .into_iter()
        .map(|field| port(field, value.clone()))
        .collect();
    fixture.commit(&Refactor::SetFields { id, fields })?;
    Ok(id)
}

fn record(of: SymbolId) -> Literal {
    Literal::Record {
        of,
        fields: Box::from([]),
    }
}

/// `carried(n)` passes a structure of 64 integers down `n` calls of `carry`
/// and back.
fn carried(fixture: &mut Fixture) -> Outcome {
    let small = block(fixture, "Block4", Literal::Integer(0))?;
    let middle = block(fixture, "Block16", record(small))?;
    let large = block(fixture, "Block64", record(middle))?;
    let value = port("value", record(large));
    let inputs = vec![int("n"), value.clone()];
    let back = port("back", record(large));
    let mut carry: Function = fixture.function("carry", inputs, vec![back])?;
    let ret = fixture.returns(&mut carry)?;
    let n = (carry.entry, fixture.port_of(carry.id, true, 0)?);
    let held = (carry.entry, fixture.port_of(carry.id, true, 1)?);
    let out = fixture.port_of(carry.id, false, 0)?;
    let branch = until_zero(fixture, carry.graph, (carry.entry, n))?;
    let call = fixture.place_in(carry.graph, Kind::Call(carry.id))?;
    let below = less_one(fixture, carry.graph, n)?;
    fixture.connect_in(carry.graph, below, (call, n.1))?;
    fixture.connect_in(carry.graph, held, (call, held.1))?;
    fixture.connect_in(carry.graph, (branch, Pin::False), (call, Pin::Enter))?;
    let deep = fixture.returns(&mut carry)?;
    fixture.connect_in(carry.graph, (call, out), (deep, out))?;
    then(fixture, carry.graph, call, deep)?;
    fixture.connect_in(carry.graph, held, (ret, out))?;
    fixture.connect_in(carry.graph, (branch, Pin::True), (ret, Pin::Enter))?;
    let mut start = fixture.function("carried", vec![int("n")], vec![int("same")])?;
    let ret = fixture.returns(&mut start)?;
    let given = (start.entry, fixture.port_of(start.id, true, 0)?);
    let same = fixture.port_of(start.id, false, 0)?;
    let first = fixture.place_in(start.graph, Kind::Literal(DataType::Struct(large)))?;
    let call = fixture.place_in(start.graph, Kind::Call(carry.id))?;
    fixture.connect_in(start.graph, given, (call, n.1))?;
    fixture.connect_in(start.graph, (first, Pin::Value), (call, held.1))?;
    then(fixture, start.graph, start.entry, call)?;
    fixture.connect_in(start.graph, given, (ret, same))?;
    then(fixture, start.graph, call, ret)
}

/// `Echo.shout(n)` counts itself and announces `again(n - 1)`, and the
/// handler of `again` shouts that: the recursion goes through the engine.
fn echo(fixture: &mut Fixture) -> Outcome {
    let class = fixture.class("Echo")?;
    let count = fixture.member(class, "count", DataType::Integer, Literal::Integer(1))?;
    let again = fixture.signal(class, "again", vec![int("n")])?;
    let mut shout = fixture.method(class, "shout", vec![int("n")], vec![])?;
    let ret = fixture.returns(&mut shout)?;
    let n = (shout.entry, fixture.port_of(shout.id, true, 0)?);
    let get = fixture.place_in(shout.graph, Kind::Get(count))?;
    let set = fixture.place_in(shout.graph, Kind::Set(count))?;
    let one = fixture.literal_in(shout.graph, Literal::Integer(1))?;
    let next = add(fixture, shout.graph, (get, Pin::Value), (one, Pin::Value))?;
    fixture.connect_in(shout.graph, next, (set, Pin::Value))?;
    then(fixture, shout.graph, shout.entry, set)?;
    let branch = until_zero(fixture, shout.graph, (set, n))?;
    let emit = fixture.place_in(shout.graph, Kind::Emit(again))?;
    let below = less_one(fixture, shout.graph, n)?;
    let argument = fixture.port_of_signal(again, 0)?;
    fixture.connect_in(shout.graph, below, (emit, argument))?;
    fixture.connect_in(shout.graph, (branch, Pin::False), (emit, Pin::Enter))?;
    let sent = fixture.returns(&mut shout)?;
    then(fixture, shout.graph, emit, sent)?;
    fixture.connect_in(shout.graph, (branch, Pin::True), (ret, Pin::Enter))?;

    let relay = fixture.method(class, "relay", vec![], vec![])?;
    let handler = fixture.place_in(relay.graph, Kind::Handler(again))?;
    let call = fixture.place_in(relay.graph, Kind::Call(shout.id))?;
    fixture.connect_in(relay.graph, (handler, argument), (call, n.1))?;
    then(fixture, relay.graph, handler, call)?;

    let mut heard = fixture.method(class, "heard", vec![], vec![int("shouts")])?;
    let ret = fixture.returns(&mut heard)?;
    let out = fixture.port_of(heard.id, false, 0)?;
    let get = fixture.place_in(heard.graph, Kind::Get(count))?;
    fixture.connect_in(heard.graph, (get, Pin::Value), (ret, out))?;
    then(fixture, heard.graph, heard.entry, ret)
}

pub(crate) fn add_to(fixture: &mut Fixture) -> Outcome {
    spread(fixture)?;
    carried(fixture)?;
    echo(fixture)
}
