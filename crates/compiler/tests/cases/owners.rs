//! Who receives a call, what outlives what it called, and what the engine
//! boundary says about a failure.

use crate::support::{Fixture, Function, Made, Outcome, port};
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{DataType, Kind, Literal, NodeId, Pin, SymbolId};

fn int(name: &str) -> visual::authoring::PortDraft {
    port(name, Literal::Integer(0))
}

/// Run `nodes` one after another in `graph`, starting after `from`.
fn chain(fixture: &mut Fixture, graph: GraphId, from: NodeId, nodes: &[NodeId]) -> Outcome {
    let mut last = from;
    for node in nodes {
        fixture.connect_in(graph, (last, Pin::Next), (*node, Pin::Enter))?;
        last = *node;
    }
    Ok(())
}

fn print(fixture: &mut Fixture, graph: GraphId, text: &str) -> Made<NodeId> {
    let text = fixture.literal_in(graph, Literal::Text(text.into()))?;
    let print = fixture.place_in(graph, Kind::Print)?;
    fixture.connect_in(graph, (text, Pin::Value), (print, Pin::Message))?;
    Ok(print)
}

fn signal(fixture: &mut Fixture, class: SymbolId, name: &str) -> Made<SymbolId> {
    fixture.signal(class, name, vec![])
}

/// A method of no inputs whose body is `body`, followed by its return.
fn method(
    fixture: &mut Fixture,
    class: SymbolId,
    name: &str,
    body: &[Kind],
) -> Made<(Function, Vec<NodeId>)> {
    let function = fixture.method(class, name, vec![], vec![])?;
    let nodes = body
        .iter()
        .map(|kind| fixture.place_in(function.graph, *kind))
        .collect::<Made<Vec<_>>>()?;
    Ok((function, nodes))
}

/// `get` of `member` wired into the target of `node`.
fn on(fixture: &mut Fixture, graph: GraphId, member: SymbolId, node: NodeId) -> Outcome {
    let get = fixture.place_in(graph, Kind::Get(member))?;
    fixture.connect_in(graph, (get, Pin::Value), (node, Pin::Target))
}

/// A method that hands back the integer `member`.
fn report(fixture: &mut Fixture, class: SymbolId, name: &str, member: SymbolId) -> Outcome {
    let mut function = fixture.method(class, name, vec![], vec![int("value")])?;
    let ret = fixture.returns(&mut function)?;
    let out = fixture.port_of(function.id, false, 0)?;
    let get = fixture.place_in(function.graph, Kind::Get(member))?;
    fixture.connect_in(function.graph, (get, Pin::Value), (ret, out))?;
    fixture.connect_in(
        function.graph,
        (function.entry, Pin::Next),
        (ret, Pin::Enter),
    )
}

struct Target {
    class: SymbolId,
    poked: SymbolId,
    seventeen: Function,
    poke: Function,
}

/// `Receiver` answers 17 without reading itself, and announces `poked`.
fn target(fixture: &mut Fixture) -> Made<Target> {
    let class = fixture.class("Receiver")?;
    let poked = signal(fixture, class, "poked")?;
    let out = int("out");
    let mut seventeen = fixture.method(class, "seventeen", vec![], vec![out])?;
    let ret = fixture.returns(&mut seventeen)?;
    let pin = fixture.port_of(seventeen.id, false, 0)?;
    let value = fixture.literal_in(seventeen.graph, Literal::Integer(17))?;
    fixture.connect_in(seventeen.graph, (value, Pin::Value), (ret, pin))?;
    fixture.connect_in(
        seventeen.graph,
        (seventeen.entry, Pin::Next),
        (ret, Pin::Enter),
    )?;
    let (poke, nodes) = method(fixture, class, "poke", &[Kind::Emit(poked)])?;
    chain(fixture, poke.graph, poke.entry, &nodes)?;
    Ok(Target {
        class,
        poked,
        seventeen,
        poke,
    })
}

/// `Caller` keeps a `Receiver` and calls it, pokes it or emits on it, and says
/// so afterwards: a node that must not run once the caller is gone.
fn caller(fixture: &mut Fixture, of: &Target) -> Outcome {
    let class = fixture.class("Caller")?;
    let other = fixture.member(
        class,
        "other",
        DataType::Object(of.class),
        Literal::Null(of.class),
    )?;
    let given = port("given", Literal::Null(of.class));
    let mut remember = fixture.method(class, "remember", vec![given], vec![])?;
    let pin = fixture.port_of(remember.id, true, 0)?;
    let set = fixture.place_in(remember.graph, Kind::Set(other))?;
    fixture.connect_in(remember.graph, (remember.entry, pin), (set, Pin::Value))?;
    chain(fixture, remember.graph, remember.entry, &[set])?;
    let ret = fixture.returns(&mut remember)?;
    chain(fixture, remember.graph, set, &[ret])?;

    let mut ask = fixture.method(class, "ask", vec![], vec![int("answer")])?;
    let ret = fixture.returns(&mut ask)?;
    let call = fixture.place_in(ask.graph, Kind::Call(of.seventeen.id))?;
    on(fixture, ask.graph, other, call)?;
    let from = fixture.port_of(of.seventeen.id, false, 0)?;
    let into = fixture.port_of(ask.id, false, 0)?;
    fixture.connect_in(ask.graph, (call, from), (ret, into))?;
    chain(fixture, ask.graph, ask.entry, &[call, ret])?;

    for (name, outside, leaving, after) in [
        (
            "poke_then_say",
            "leave_by_poke",
            Kind::Call(of.poke.id),
            "after poke",
        ),
        (
            "emit_then_say",
            "leave_by_emit",
            Kind::Emit(of.poked),
            "after emit",
        ),
    ] {
        let (function, nodes) = method(fixture, class, name, &[leaving])?;
        let said = print(fixture, function.graph, after)?;
        for node in &nodes {
            on(fixture, function.graph, other, *node)?;
        }
        chain(fixture, function.graph, function.entry, &nodes)?;
        chain(fixture, function.graph, nodes[0], &[said])?;

        // The same method, entered by a function of the document.
        let given = port("given", Literal::Null(class));
        let through = fixture.function(outside, vec![given], vec![])?;
        let pin = fixture.port_of(through.id, true, 0)?;
        let call = fixture.place_in(through.graph, Kind::Call(function.id))?;
        fixture.connect_in(through.graph, (through.entry, pin), (call, Pin::Target))?;
        chain(fixture, through.graph, through.entry, &[call])?;
    }

    // Two continuations of one wait, due in one step: the first announces
    // `done`, and what listens to it may free the instance.
    let go = signal(fixture, class, "go")?;
    let done = signal(fixture, class, "done")?;
    let twice = [Kind::Emit(go), Kind::Emit(go)];
    let (function, nodes) = method(fixture, class, "twice", &twice)?;
    chain(fixture, function.graph, function.entry, &nodes)?;
    let (holding, nodes) = method(fixture, class, "carrying", &[])?;
    debug_assert!(nodes.is_empty());
    let graph = holding.graph;
    let handler = fixture.place_in(graph, Kind::Handler(go))?;
    let wait = fixture.place_in(graph, Kind::Delay)?;
    let emit = fixture.place_in(graph, Kind::Emit(done))?;
    let said = print(fixture, graph, "resumed")?;
    chain(fixture, graph, handler, &[wait])?;
    fixture.connect_in(graph, (wait, Pin::Completed), (emit, Pin::Enter))?;
    chain(fixture, graph, emit, &[said])
}

/// Two waits of one signal; the first one waits for no time again.
fn order(fixture: &mut Fixture) -> Outcome {
    let class = fixture.class("Order")?;
    let open = signal(fixture, class, "open")?;
    let begin = signal(fixture, class, "begin")?;
    for (name, body) in [("start", begin), ("opened", open)] {
        let (function, nodes) = method(fixture, class, name, &[Kind::Emit(body)])?;
        chain(fixture, function.graph, function.entry, &nodes)?;
    }
    for (name, woken, again) in [
        ("first", "A resumed", Some("A later")),
        ("second", "B resumed", None),
    ] {
        let (function, _) = method(fixture, class, name, &[])?;
        let graph = function.graph;
        let handler = fixture.place_in(graph, Kind::Handler(begin))?;
        let wait = fixture.place_in(graph, Kind::Await(open))?;
        let said = print(fixture, graph, woken)?;
        chain(fixture, graph, handler, &[wait])?;
        fixture.connect_in(graph, (wait, Pin::Completed), (said, Pin::Enter))?;
        if let Some(text) = again {
            let zero = fixture.place_in(graph, Kind::Delay)?;
            let later = print(fixture, graph, text)?;
            chain(fixture, graph, said, &[zero])?;
            fixture.connect_in(graph, (zero, Pin::Completed), (later, Pin::Enter))?;
        }
    }
    Ok(())
}

/// A failure inside a listener, one after a listener, and an enumeration the
/// engine can hand a number that names no case.
fn failures(fixture: &mut Fixture) -> Outcome {
    let class = fixture.class("Failing")?;
    let big = fixture.member(class, "big", DataType::Integer, Literal::Integer(i64::MAX))?;
    let count = fixture.member(class, "count", DataType::Integer, Literal::Integer(1))?;
    let check = signal(fixture, class, "check")?;
    let quiet = signal(fixture, class, "quiet")?;
    // `count` += 1 and then `big` + 1, which overflows.
    let overflow = |fixture: &mut Fixture, graph: GraphId, after: NodeId| -> Outcome {
        let get = fixture.place_in(graph, Kind::Get(big))?;
        let one = fixture.literal_in(graph, Literal::Integer(1))?;
        let add = fixture.place_in(graph, Kind::AddInteger)?;
        let set = fixture.place_in(graph, Kind::Set(big))?;
        fixture.connect_in(graph, (get, Pin::Value), (add, Pin::Left))?;
        fixture.connect_in(graph, (one, Pin::Value), (add, Pin::Right))?;
        fixture.connect_in(graph, (add, Pin::Result), (set, Pin::Value))?;
        chain(fixture, graph, after, &[set])
    };
    let (function, nodes) = method(fixture, class, "announce", &[Kind::Emit(check)])?;
    chain(fixture, function.graph, function.entry, &nodes)?;
    let (function, nodes) = method(fixture, class, "announce_then_fail", &[Kind::Emit(quiet)])?;
    chain(fixture, function.graph, function.entry, &nodes)?;
    overflow(fixture, function.graph, nodes[0])?;
    let (listen, _) = method(fixture, class, "overhear", &[])?;
    let handler = fixture.place_in(listen.graph, Kind::Handler(check))?;
    let get = fixture.place_in(listen.graph, Kind::Get(count))?;
    let one = fixture.literal_in(listen.graph, Literal::Integer(1))?;
    let add = fixture.place_in(listen.graph, Kind::AddInteger)?;
    let set = fixture.place_in(listen.graph, Kind::Set(count))?;
    fixture.connect_in(listen.graph, (get, Pin::Value), (add, Pin::Left))?;
    fixture.connect_in(listen.graph, (one, Pin::Value), (add, Pin::Right))?;
    fixture.connect_in(listen.graph, (add, Pin::Result), (set, Pin::Value))?;
    chain(fixture, listen.graph, handler, &[set])?;
    overflow(fixture, listen.graph, set)?;
    report(fixture, class, "counted", count)?;

    let (paint, cases) = fixture.enumeration("Paint", &["Red", "Green"])?;
    let first = Literal::Case {
        of: paint,
        case: *cases.first().ok_or("no case")?,
    };
    let shade = port("chosen", first);
    let mut zero = fixture.function("shade_of", vec![shade], vec![int("none")])?;
    let ret = fixture.returns(&mut zero)?;
    let out = fixture.port_of(zero.id, false, 0)?;
    let none = fixture.place_in(zero.graph, Kind::Literal(DataType::Integer))?;
    fixture.connect_in(zero.graph, (none, Pin::Value), (ret, out))?;
    fixture.connect_in(zero.graph, (zero.entry, Pin::Next), (ret, Pin::Enter))?;
    Ok(())
}

/// A document of its own: the shared corpus holds as many graphs as one may.
pub fn document() -> Made<Authoring> {
    let mut fixture = Fixture::new(11)?;
    let held = target(&mut fixture)?;
    caller(&mut fixture, &held)?;
    order(&mut fixture)?;
    failures(&mut fixture)?;
    Ok(fixture.authoring)
}
