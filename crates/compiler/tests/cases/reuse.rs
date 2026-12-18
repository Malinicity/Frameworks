//! Functions where one producer is needed both on a side that may not run and
//! again later in the same arrival.

use super::super::support::{Fixture, Function, Made, Outcome, port};
use super::{Wire, int};
use visual::authoring::{Refactor, TunnelDraft};
use visual::graph::{DataType, Key, Kind, Literal, NodeId, Operation, Pin, SymbolId};
use visual::semantic::{Carries, Purity};

/// The producer every case shares, and the ports of its results.
#[derive(Clone, Copy)]
struct Traced {
    id: SymbolId,
    seed: Pin,
    low: Pin,
    high: Pin,
}

fn flag(name: &str) -> visual::authoring::PortDraft {
    port(name, Literal::Boolean(false))
}

/// `traced(seed) -> (seed + 1, seed + 2)`, pure, with two results.
fn traced(fixture: &mut Fixture) -> Made<Traced> {
    let mut f = fixture.function("traced", vec![int("seed")], vec![int("low"), int("high")])?;
    let ret = fixture.returns(&mut f)?;
    let seed = fixture.port_of(f.id, true, 0)?;
    let low = fixture.port_of(f.id, false, 0)?;
    let high = fixture.port_of(f.id, false, 1)?;
    let one = fixture.literal_in(f.graph, Literal::Integer(1))?;
    let two = fixture.literal_in(f.graph, Literal::Integer(2))?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    for (amount, result) in [(one, low), (two, high)] {
        let add = w.node(Kind::AddInteger)?;
        w.link((f.entry, seed), (add, Pin::Left))?;
        w.link((amount, Pin::Value), (add, Pin::Right))?;
        w.link((add, Pin::Result), (ret, result))?;
    }
    w.then(f.entry, ret)?;
    w.fixture.commit(&Refactor::SetPurity {
        id: f.id,
        purity: Purity::Pure,
    })?;
    Ok(Traced {
        id: f.id,
        seed,
        low,
        high,
    })
}

fn call(w: &mut Wire<'_>, of: Traced, seed: (NodeId, Pin)) -> Made<NodeId> {
    let call = w.node(Kind::Call(of.id))?;
    w.link(seed, (call, of.seed))?;
    Ok(call)
}

fn select(
    w: &mut Wire<'_>,
    condition: (NodeId, Pin),
    then: (NodeId, Pin),
    otherwise: (NodeId, Pin),
) -> Made<NodeId> {
    let select = w.node(Kind::Select(DataType::Integer))?;
    w.link(condition, (select, Pin::Condition))?;
    w.link(then, (select, Pin::True))?;
    w.link(otherwise, (select, Pin::False))?;
    Ok(select)
}

fn add(w: &mut Wire<'_>, left: (NodeId, Pin), right: (NodeId, Pin)) -> Made<NodeId> {
    let add = w.node(Kind::AddInteger)?;
    w.link(left, (add, Pin::Left))?;
    w.link(right, (add, Pin::Right))?;
    Ok(add)
}

struct Simple {
    function: Function,
    ret: NodeId,
    out: Pin,
}

fn open(fixture: &mut Fixture, name: &str, flags: &[&str]) -> Made<Simple> {
    let inputs = flags.iter().map(|name| flag(name)).collect();
    let mut function = fixture.function(name, inputs, vec![int("out")])?;
    let ret = fixture.returns(&mut function)?;
    let out = fixture.port_of(function.id, false, 0)?;
    Ok(Simple { function, ret, out })
}

/// `Select(flag, traced(1).low, 0) + traced(1).low`, the call one node.
fn shared_choice(fixture: &mut Fixture, of: Traced) -> Outcome {
    let f = open(fixture, "shared_choice", &["chosen"])?;
    let chosen = fixture.port_of(f.function.id, true, 0)?;
    let one = fixture.literal_in(f.function.graph, Literal::Integer(1))?;
    let zero = fixture.place_in(f.function.graph, Kind::Literal(DataType::Integer))?;
    let mut w = Wire {
        graph: f.function.graph,
        fixture,
    };
    let call = call(&mut w, of, (one, Pin::Value))?;
    let picked = select(
        &mut w,
        (f.function.entry, chosen),
        (call, of.low),
        (zero, Pin::Value),
    )?;
    let sum = add(&mut w, (picked, Pin::Result), (call, of.low))?;
    w.link((sum, Pin::Result), (f.ret, f.out))?;
    w.then(f.function.entry, f.ret)
}

/// `Select(outer, Select(inner, call.low, 0), 0) + call.high`.
fn nested_choice(fixture: &mut Fixture, of: Traced) -> Outcome {
    let f = open(fixture, "nested_choice", &["outer", "inner"])?;
    let outer = fixture.port_of(f.function.id, true, 0)?;
    let inner = fixture.port_of(f.function.id, true, 1)?;
    let one = fixture.literal_in(f.function.graph, Literal::Integer(1))?;
    let zero = fixture.place_in(f.function.graph, Kind::Literal(DataType::Integer))?;
    let mut w = Wire {
        graph: f.function.graph,
        fixture,
    };
    let call = call(&mut w, of, (one, Pin::Value))?;
    let low = select(
        &mut w,
        (f.function.entry, inner),
        (call, of.low),
        (zero, Pin::Value),
    )?;
    let picked = select(
        &mut w,
        (f.function.entry, outer),
        (low, Pin::Result),
        (zero, Pin::Value),
    )?;
    let sum = add(&mut w, (picked, Pin::Result), (call, of.high))?;
    w.link((sum, Pin::Result), (f.ret, f.out))?;
    w.then(f.function.entry, f.ret)
}

/// `Select(flag, traced(1).low, 0)` alone: nothing runs when not chosen.
fn side_only(fixture: &mut Fixture, of: Traced) -> Outcome {
    let f = open(fixture, "side_only", &["chosen"])?;
    let chosen = fixture.port_of(f.function.id, true, 0)?;
    let one = fixture.literal_in(f.function.graph, Literal::Integer(1))?;
    let zero = fixture.place_in(f.function.graph, Kind::Literal(DataType::Integer))?;
    let mut w = Wire {
        graph: f.function.graph,
        fixture,
    };
    let call = call(&mut w, of, (one, Pin::Value))?;
    let picked = select(
        &mut w,
        (f.function.entry, chosen),
        (call, of.low),
        (zero, Pin::Value),
    )?;
    w.link((picked, Pin::Result), (f.ret, f.out))?;
    w.then(f.function.entry, f.ret)
}

/// Three turns, each adding `Select(i == 1, call(i).low, 0) + call(i).low`:
/// what a turn kept must not be found by the next one.
fn looped_choice(fixture: &mut Fixture, of: Traced) -> Outcome {
    let mut f = fixture.function("looped_choice", vec![], vec![int("total")])?;
    let (total, counter) = (
        fixture.variable(f.id, "sum", DataType::Integer)?,
        fixture.variable(f.id, "turn", DataType::Integer)?,
    );
    let ret = fixture.returns(&mut f)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let set = |items: i64| Literal::Set {
        of: Key::Integer,
        items: Box::from([Literal::Integer(items)]),
    };
    let finish = fixture.literal_in(f.graph, set(3))?;
    let marked = fixture.literal_in(f.graph, set(1))?;
    let one = fixture.literal_in(f.graph, Literal::Integer(1))?;
    let zero = fixture.place_in(f.graph, Kind::Literal(DataType::Integer))?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let contains = Kind::Collection(Operation::Contains, DataType::Set(Key::Integer));
    let (done, odd) = (w.node(contains)?, w.node(contains)?);
    let branch = w.node(Kind::Branch)?;
    let get = w.node(Kind::Get(counter))?;
    w.link((finish, Pin::Value), (done, Pin::Value))?;
    w.link((get, Pin::Value), (done, Pin::Item))?;
    w.link((marked, Pin::Value), (odd, Pin::Value))?;
    w.link((get, Pin::Value), (odd, Pin::Item))?;
    w.link((done, Pin::Result), (branch, Pin::Condition))?;
    w.then(f.entry, branch)?;
    let call = call(&mut w, of, (get, Pin::Value))?;
    let picked = select(
        &mut w,
        (odd, Pin::Result),
        (call, of.low),
        (zero, Pin::Value),
    )?;
    let both = add(&mut w, (picked, Pin::Result), (call, of.low))?;
    let held = w.node(Kind::Get(total))?;
    let next_total = add(&mut w, (held, Pin::Value), (both, Pin::Result))?;
    let next_turn = add(&mut w, (get, Pin::Value), (one, Pin::Value))?;
    let (keep, step) = (w.node(Kind::Set(total))?, w.node(Kind::Set(counter))?);
    let result = w.node(Kind::Get(total))?;
    w.link((next_total, Pin::Result), (keep, Pin::Value))?;
    w.link((next_turn, Pin::Result), (step, Pin::Value))?;
    w.link((branch, Pin::True), (ret, Pin::Enter))?;
    w.link((branch, Pin::False), (keep, Pin::Enter))?;
    w.then(keep, step)?;
    w.link((step, Pin::Next), (branch, Pin::Enter))?;
    w.link((result, Pin::Value), (ret, out))
}

/// The shared choice inside a macro used twice: each use is its own.
fn macro_choice(fixture: &mut Fixture, of: Traced) -> Outcome {
    let made = fixture.commit(&Refactor::CreateMacro)?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("no macro")?;
    let tunnel = |name: &str, held: Literal| TunnelDraft {
        id: None,
        name: name.into(),
        carries: Carries::Data(held),
    };
    fixture.commit(&Refactor::SetTunnels {
        id,
        inputs: vec![tunnel("chosen", Literal::Boolean(false))],
        outputs: vec![tunnel("sum", Literal::Integer(0))],
    })?;
    let declared = fixture.authoring.symbols().expansion(id);
    let declared = declared.ok_or("no declaration")?;
    let chosen = Pin::Port(declared.inputs.first().ok_or("no input")?.id);
    let sum_pin = Pin::Port(declared.outputs.first().ok_or("no output")?.id);
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let find = |kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    let inputs = find(Kind::Inputs(id)).ok_or("no inputs node")?;
    let outputs = find(Kind::Outputs(id)).ok_or("no outputs node")?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let zero = fixture.place_in(graph, Kind::Literal(DataType::Integer))?;
    let mut w = Wire { graph, fixture };
    let call = call(&mut w, of, (one, Pin::Value))?;
    let picked = select(&mut w, (inputs, chosen), (call, of.low), (zero, Pin::Value))?;
    let sum = add(&mut w, (picked, Pin::Result), (call, of.low))?;
    w.link((sum, Pin::Result), (outputs, sum_pin))?;

    let f = open(fixture, "macro_choice", &["chosen"])?;
    let flag = fixture.port_of(f.function.id, true, 0)?;
    let mut w = Wire {
        graph: f.function.graph,
        fixture,
    };
    let (first, second) = (w.node(Kind::Expand(id))?, w.node(Kind::Expand(id))?);
    w.link((f.function.entry, flag), (first, chosen))?;
    w.link((f.function.entry, flag), (second, chosen))?;
    let both = add(&mut w, (first, sum_pin), (second, sum_pin))?;
    w.link((both, Pin::Result), (f.ret, f.out))?;
    w.then(f.function.entry, f.ret)
}

pub(super) fn add_to(fixture: &mut Fixture) -> Outcome {
    let of = traced(fixture)?;
    shared_choice(fixture, of)?;
    side_only(fixture, of)?;
    nested_choice(fixture, of)?;
    looped_choice(fixture, of)?;
    macro_choice(fixture, of)
}
