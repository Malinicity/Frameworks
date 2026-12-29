//! Interfaces, functions without an object, constants of a document, and what
//! the author does in the engine's own step next to what the program does in
//! it.

use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::{catalog, expect, launch, repository, run, store_of, turn};
use builder::{Profile, install};
use compiler::{Generated, Input, compile};
use std::sync::atomic::AtomicBool;
use visual::authoring::{Authoring, Inherited, Refactor};
use visual::catalog::Form;
use visual::graph::{DataType, Float, Kind, Literal, Pin, Refer, SymbolId};
use visual::semantic::{Exported, Receiver};

/// Run `script` with `generated` built in both profiles. What each prints was
/// worked out by hand and holds `lines`.
pub fn play(generated: &Generated, name: &str, (script, lines): (&str, &[&str])) -> Outcome {
    for profile in [Profile::Debug, Profile::Release] {
        expect(&play_in(generated, name, (profile, script))?, lines);
    }
    Ok(())
}

fn play_in(generated: &Generated, name: &str, (profile, script): (Profile, &str)) -> Made<String> {
    let built = match profile {
        Profile::Debug => "-debug",
        Profile::Release => "-release",
    };
    let project = repository().join(["target/game-project-", name, built].concat());
    {
        let _turn = turn(profile)?;
        let store = store_of(profile)?;
        let built = store.build(generated, profile, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    run(&project, script)
}

fn whole(name: &str) -> visual::authoring::PortDraft {
    port(name, Literal::Integer(0))
}

fn shown(fixture: &mut Fixture, class: SymbolId, name: &str, value: i64) -> Made<SymbolId> {
    let id = fixture.member(class, name, DataType::Integer, Literal::Integer(value))?;
    let export = Some(Box::new(Exported::named(name)));
    fixture.commit(&Refactor::SetExport { id, export })?;
    Ok(id)
}

/// Add `more` to `member` and answer what it is then.
fn adds(
    fixture: &mut Fixture,
    body: &Function,
    (from, member): ((visual::graph::NodeId, Pin), SymbolId),
    (kind, more): (Kind, (visual::graph::NodeId, Pin)),
) -> Made<visual::graph::NodeId> {
    let graph = body.graph;
    let get = fixture.place_in(graph, Kind::Get(member))?;
    let sum = fixture.place_in(graph, kind)?;
    let set = fixture.place_in(graph, Kind::Set(member))?;
    fixture.connect_in(graph, (get, Pin::Value), (sum, Pin::Left))?;
    fixture.connect_in(graph, more, (sum, Pin::Right))?;
    fixture.connect_in(graph, (sum, Pin::Result), (set, Pin::Value))?;
    fixture.connect_in(graph, from, (set, Pin::Enter))?;
    Ok(set)
}

/// The function `id` with the nodes it was created with.
pub fn written(fixture: &Fixture, id: SymbolId) -> Made<Function> {
    let symbols = fixture.authoring.symbols();
    let graph = symbols.function(id).ok_or("no function")?.graph;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let find = |kind: Kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    Ok(Function {
        id,
        graph,
        entry: find(Kind::Entry(id)).ok_or("no entry")?,
        ret: find(Kind::Return(id)),
    })
}

/// A class that loses `amount` from its health and answers what is left.
fn hurtable(
    fixture: &mut Fixture,
    name: &str,
    (interface, stated): (SymbolId, SymbolId),
    health: i64,
) -> Made<(SymbolId, SymbolId)> {
    let class = fixture.class(name)?;
    let has = true;
    fixture.commit(&Refactor::Implement {
        class,
        interface,
        has,
    })?;
    let member = shown(fixture, class, "health", health)?;
    let given = fixture.authoring.provider(class, stated);
    let body = written(fixture, given.ok_or("no function was given")?)?;
    let amount = (body.entry, fixture.port_of(body.id, true, 0)?);
    let start = (body.entry, Pin::Next);
    let less = (Kind::SubtractInteger, amount);
    let set = adds(fixture, &body, (start, member), less)?;
    let ret = body.ret.ok_or("no return")?;
    let get = fixture.place_in(body.graph, Kind::Get(member))?;
    let out = fixture.port_of(body.id, false, 0)?;
    fixture.connect_in(body.graph, (get, Pin::Value), (ret, out))?;
    fixture.connect_in(body.graph, (set, Pin::Next), (ret, Pin::Enter))?;
    Ok((class, member))
}

struct Known {
    interface: SymbolId,
    hurt: SymbolId,
}

fn knight(fixture: &mut Fixture, known: &Known, bonus: SymbolId) -> Made<SymbolId> {
    let (class, _) = hurtable(fixture, "Knight", (known.interface, known.hurt), 10)?;
    let steps = shown(fixture, class, "steps", 0)?;
    let rested = shown(fixture, class, "rested", 0)?;
    // The author's part of a step, in a class whose waits need the same step.
    let catalog = catalog::catalog()?;
    let method = |form: &Form| matches!(form, Form::Method { .. });
    let found = catalog.member("Node", "_process", method);
    let (owner, entry) = found.ok_or("no method")?;
    let offer = catalog.offer(owner, entry).ok_or("not offered")?;
    let inherited = Inherited::Offered(Box::new(offer));
    let made = fixture.commit(&Refactor::Override { class, inherited })?;
    let body = written(fixture, made.symbol.ok_or("no function")?)?;
    let one = fixture.literal_in(body.graph, Literal::Integer(1))?;
    let more = (Kind::AddInteger, (one, Pin::Value));
    adds(fixture, &body, ((body.entry, Pin::Next), steps), more)?;

    let rest = fixture.signal(class, "rest", Vec::new())?;
    let listens = fixture.method(class, "listens", Vec::new(), Vec::new())?;
    let graph = listens.graph;
    let handler = fixture.place_in(graph, Kind::Handler(rest))?;
    let delay = fixture.place_in(graph, Kind::Delay)?;
    let brief = Literal::Float(Float::new(0.05).ok_or("no number")?);
    let brief = fixture.literal_in(graph, brief)?;
    fixture.connect_in(graph, (brief, Pin::Value), (delay, Pin::Seconds))?;
    fixture.connect_in(graph, (handler, Pin::Next), (delay, Pin::Enter))?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let more = (Kind::AddInteger, (one, Pin::Value));
    adds(fixture, &listens, ((delay, Pin::Completed), rested), more)?;

    // A price that asks nobody, with a value the whole document shares.
    let mut tariff = fixture.method(class, "tariff", vec![whole("of")], vec![whole("cost")])?;
    let receiver = Receiver::Static;
    let id = tariff.id;
    fixture.commit(&Refactor::SetReceiver { id, receiver })?;
    let graph = tariff.graph;
    let ret = fixture.returns(&mut tariff)?;
    let get = fixture.place_in(graph, Kind::Get(bonus))?;
    let sum = fixture.place_in(graph, Kind::AddInteger)?;
    let of = (tariff.entry, fixture.port_of(id, true, 0)?);
    let out = fixture.port_of(id, false, 0)?;
    fixture.connect_in(graph, of, (sum, Pin::Left))?;
    fixture.connect_in(graph, (get, Pin::Value), (sum, Pin::Right))?;
    fixture.connect_in(graph, (sum, Pin::Result), (ret, out))?;
    fixture.connect_in(graph, (tariff.entry, Pin::Next), (ret, Pin::Enter))?;
    Ok(id)
}

/// A class that works on whatever can be hurt.
fn arena(fixture: &mut Fixture, known: &Known, tariff: SymbolId) -> Outcome {
    let class = fixture.class("Arena")?;
    let node = fixture.authoring.symbols().native_named("Node");
    let node = node.ok_or("the engine class was not taken")?.id;
    let held = |of| port("held", Literal::Null(of));
    let given = vec![held(node), whole("amount")];
    let mut strike = fixture.method(class, "strike", given, vec![whole("left")])?;
    let graph = strike.graph;
    let ret = fixture.returns(&mut strike)?;
    let given = (strike.entry, fixture.port_of(strike.id, true, 0)?);
    let cast = fixture.place_in(graph, Kind::Refer(Refer::Cast(node, known.interface)))?;
    let call = fixture.place_in(graph, Kind::Call(known.hurt))?;
    let out = fixture.port_of(strike.id, false, 0)?;
    fixture.connect_in(graph, given, (cast, Pin::Value))?;
    fixture.connect_in(graph, (strike.entry, Pin::Next), (cast, Pin::Enter))?;
    fixture.connect_in(graph, (cast, Pin::Result), (call, Pin::Target))?;
    let amount = (strike.entry, fixture.port_of(strike.id, true, 1)?);
    let takes = fixture.port_of(known.hurt, true, 0)?;
    fixture.connect_in(graph, amount, (call, takes))?;
    fixture.connect_in(graph, (cast, Pin::Next), (call, Pin::Enter))?;
    let gives = fixture.port_of(known.hurt, false, 0)?;
    fixture.connect_in(graph, (call, gives), (ret, out))?;
    fixture.connect_in(graph, (call, Pin::Next), (ret, Pin::Enter))?;
    let none = fixture.literal_in(graph, Literal::Integer(-1))?;
    let ret = fixture.place_in(graph, Kind::Return(strike.id))?;
    fixture.connect_in(graph, (none, Pin::Value), (ret, out))?;
    fixture.connect_in(graph, (cast, Pin::False), (ret, Pin::Enter))?;

    let flag = vec![port("answer", Literal::Boolean(false))];
    let mut can = fixture.method(class, "can", vec![held(node)], flag)?;
    let graph = can.graph;
    let ret = fixture.returns(&mut can)?;
    let given = (can.entry, fixture.port_of(can.id, true, 0)?);
    let asks = fixture.place_in(graph, Kind::Refer(Refer::Is(node, known.interface)))?;
    let out = fixture.port_of(can.id, false, 0)?;
    fixture.connect_in(graph, given, (asks, Pin::Value))?;
    fixture.connect_in(graph, (asks, Pin::Result), (ret, out))?;
    fixture.connect_in(graph, (can.entry, Pin::Next), (ret, Pin::Enter))?;

    // An object held as a class that does not have the interface may be of one
    // that inherits from it and does.
    let offer = catalog::catalog()?
        .offer_class("Node2D")
        .ok_or("no class")?;
    let placed = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let flag = vec![port("answer", Literal::Boolean(false))];
    let mut placed_can = fixture.method(class, "turned", vec![held(placed)], flag)?;
    let graph = placed_can.graph;
    let ret = fixture.returns(&mut placed_can)?;
    let given = (placed_can.entry, fixture.port_of(placed_can.id, true, 0)?);
    let cast = Kind::Refer(Refer::Cast(placed, known.interface));
    let cast = fixture.place_in(graph, cast)?;
    let yes = fixture.literal_in(graph, Literal::Boolean(true))?;
    let out = fixture.port_of(placed_can.id, false, 0)?;
    fixture.connect_in(graph, given, (cast, Pin::Value))?;
    fixture.connect_in(graph, (placed_can.entry, Pin::Next), (cast, Pin::Enter))?;
    fixture.connect_in(graph, (yes, Pin::Value), (ret, out))?;
    fixture.connect_in(graph, (cast, Pin::Next), (ret, Pin::Enter))?;
    let no = fixture.literal_in(graph, Literal::Boolean(false))?;
    let missed = fixture.place_in(graph, Kind::Return(placed_can.id))?;
    fixture.connect_in(graph, (no, Pin::Value), (missed, out))?;
    fixture.connect_in(graph, (cast, Pin::False), (missed, Pin::Enter))?;

    // Two references are compared by the object they are of.
    let both = vec![held(placed), port("other", Literal::Null(placed))];
    let flag = vec![port("answer", Literal::Boolean(false))];
    let mut twins = fixture.method(class, "twins", both, flag)?;
    let graph = twins.graph;
    let ret = fixture.returns(&mut twins)?;
    let same = fixture.place_in(graph, Kind::Same(DataType::Object(placed)))?;
    for (at, pin) in [(0, Pin::Left), (1, Pin::Right)] {
        let given = (twins.entry, fixture.port_of(twins.id, true, at)?);
        fixture.connect_in(graph, given, (same, pin))?;
    }
    let out = fixture.port_of(twins.id, false, 0)?;
    fixture.connect_in(graph, (same, Pin::Result), (ret, out))?;
    fixture.connect_in(graph, (twins.entry, Pin::Next), (ret, Pin::Enter))?;

    let mut price = fixture.method(class, "price", Vec::new(), vec![whole("cost")])?;
    let graph = price.graph;
    let ret = fixture.returns(&mut price)?;
    let call = fixture.place_in(graph, Kind::Call(tariff))?;
    let hundred = fixture.literal_in(graph, Literal::Integer(100))?;
    let takes = fixture.port_of(tariff, true, 0)?;
    let gives = fixture.port_of(tariff, false, 0)?;
    let out = fixture.port_of(price.id, false, 0)?;
    fixture.connect_in(graph, (hundred, Pin::Value), (call, takes))?;
    fixture.connect_in(graph, (call, gives), (ret, out))?;
    fixture.connect_in(graph, (price.entry, Pin::Next), (call, Pin::Enter))?;
    fixture.connect_in(graph, (call, Pin::Next), (ret, Pin::Enter))
}

/// A class of another document that has the interface of the first.
fn elsewhere(from: &Authoring, known: &Known) -> Made<Fixture> {
    let mut fixture = Fixture::new(0x5d6)?;
    let interface = fixture.declare(&Refactor::Import {
        document: from.id(),
        symbol: known.interface,
        name: "Hurtable".into(),
    })?;
    let taken = fixture.authoring.interface_of(interface, |_| Some(from));
    let taken = taken.ok_or("nothing to take")?;
    fixture.commit(&Refactor::UpdateImport {
        id: interface,
        interface: taken,
    })?;
    let import = fixture.authoring.symbols().import(interface);
    let member = import.and_then(|held| held.members.first());
    let stated = member.ok_or("nothing was taken")?.id;
    hurtable(&mut fixture, "Crate", (interface, stated), 100)?;
    Ok(fixture)
}

#[test]
fn objects_go_where_their_interface_is_asked_for() -> Outcome {
    let mut first = Fixture::new(0x5d5)?;
    let bonus = first.declare(&Refactor::CreateConstant(DataType::Integer))?;
    let value = Literal::Integer(7);
    first.commit(&Refactor::SetDefault { id: bonus, value })?;
    let interface = first.declare(&Refactor::CreateInterface)?;
    first.commit(&Refactor::Rename {
        id: interface,
        name: "Hurtable".into(),
    })?;
    let hurt = first.method(
        interface,
        "hurt",
        vec![whole("amount")],
        vec![whole("left")],
    )?;
    let hurt = hurt.id;
    let known = Known { interface, hurt };
    let tariff = knight(&mut first, &known, bonus)?;
    arena(&mut first, &known, tariff)?;
    let second = elsewhere(&first.authoring, &known)?;
    let generated = compile(&Input::project([&second.authoring, &first.authoring])?)?;
    let lines = [
        "STATED false",
        "KNIGHT 7 4 4",
        "CRATE 97 true false",
        "OTHER -1",
        "TURNED false",
        "TWINS true false",
        "NULL -1",
        "STATIC 12 107",
        "STEP true 1",
    ];
    play(&generated, "promises", ("interfaces", &lines))
}
