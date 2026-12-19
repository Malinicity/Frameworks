//! Signals of other objects: waiting for one with what it carries, a limit of
//! time and an object that may go, and joining one to a function.

use crate::support::{Fixture, Made, Outcome, port};
use crate::{catalog, promises::play};
use compiler::{Input, compile};
use visual::authoring::{Refactor, Usage, Use};
use visual::catalog::Form;
use visual::document::GraphId;
use visual::graph::{DataType, Element, Float, Kind, Listen, Literal, NodeId, Pin, SymbolId, Tie};
use visual::graph::{Operation, Position};
use visual::semantic::{SOURCE_LOST, TIMED_OUT};

const PLAY: &str = r#"extends SceneTree

var heard = []

func wait_for(seconds: float):
	var from = Time.get_ticks_msec()
	while Time.get_ticks_msec() - from < seconds * 1000.0: await process_frame

func ring(bell, amount, list):
	var typed: Array[int] = []
	typed.assign(list)
	bell.emit_signal("rang", amount, Resource.new(), typed)

func _initialize():
	var ear = Ear.new()
	var bell = Bell.new()
	var other = Bell.new()
	for held in [ear, bell, other]: root.add_child(held)
	ear.said.connect(func(n): heard.append(n))
	await process_frame

	# What arrives after the wait is armed, once, and from that object only.
	ear.begin.emit(bell)
	ring(other, 9, [1])
	ring(bell, 5, [10, 20])
	ring(bell, 6, [])
	await wait_for(0.1)
	print("CARRIED ", heard, " ", bell.get_signal_connection_list("rang").size())

	# Nobody rings: the time runs out, and what rings later finds nobody.
	heard = []
	ear.begin.emit(bell)
	await wait_for(0.5)
	ring(bell, 7, [])
	await wait_for(0.1)
	print("LATE ", heard, " ", bell.get_signal_connection_list("rang").size())

	# The object goes before it rings. Two waits of one node, each its own.
	heard = []
	var brief = Bell.new()
	root.add_child(brief)
	ear.begin.emit(brief)
	ear.begin.emit(bell)
	brief.free()
	ring(bell, 1, [])
	await wait_for(0.1)
	heard.sort()
	print("LOST ", heard)

	# The one who waits is paused, leaves the tree and comes back.
	heard = []
	ear.begin.emit(bell)
	root.remove_child(ear)
	ring(bell, 2, [])
	root.add_child(ear)
	await wait_for(0.1)
	print("AWAY ", heard)

	# The one who waits goes: nothing is left joined.
	heard = []
	var gone = Ear.new()
	root.add_child(gone)
	await process_frame
	gone.begin.emit(bell)
	print("JOINED ", bell.get_signal_connection_list("rang").size())
	gone.free()
	print("FREED ", bell.get_signal_connection_list("rang").size())
	ear.begin.emit(bell)
	ear.forget.emit()
	print("CANCELLED ", bell.get_signal_connection_list("rang").size())

	# Seventeen at once: the last is refused and the others are heard.
	for n in 17: ear.begin.emit(bell)
	print("FULL ", bell.get_signal_connection_list("rang").size())
	ring(bell, 3, [])
	await wait_for(0.1)
	print("ALL ", heard.size(), " ", heard.count(3))

	# Functions joined to the signal of another object.
	heard = []
	print("ASKS ", ear.is_on(bell))
	ear.turn_on(bell)
	ear.turn_on(bell)
	print("ASKS ", ear.is_on(bell))
	ring(bell, 4, [])
	ear.turn_off(bell)
	ear.turn_off(bell)
	ring(bell, 5, [])
	print("ON ", heard)
	# Every function at once, and not the wait armed on the same signal.
	heard = []
	ear.turn_on(bell)
	ear.begin.emit(bell)
	print("HELD ", bell.get_signal_connection_list("rang").size())
	ear.turn_all_off(bell)
	ear.turn_all_off(bell)
	print("CLEARED ", bell.get_signal_connection_list("rang").size())
	ring(bell, 8, [])
	await wait_for(0.1)
	print("WAITED ", heard)
	heard = []
	ear.later(bell)
	ring(bell, 6, [])
	ring(bell, 7, [])
	print("SOON ", heard)
	await process_frame
	print("LATER ", heard)

	# A signal of the engine.
	heard = []
	var timer = Timer.new()
	root.add_child(timer)
	ear.clock(timer)
	ear.tick.emit(timer)
	timer.start(0.05)
	await wait_for(0.2)
	print("TIMER ", heard)
	ear.turn_on(null)
	quit()
"#;

struct Work {
    fixture: Fixture,
    ear: SymbolId,
    bell: SymbolId,
    rang: SymbolId,
    said: SymbolId,
}

impl Work {
    fn join(&mut self, graph: GraphId, from: (NodeId, Pin), to: (NodeId, Pin)) -> Outcome {
        self.fixture.connect_in(graph, from, to)
    }

    fn says(&mut self, graph: GraphId, from: (NodeId, Pin), what: (NodeId, Pin)) -> Made<NodeId> {
        let emit = self.fixture.place_in(graph, Kind::Emit(self.said))?;
        let pin = self.fixture.port_of_signal(self.said, 0)?;
        self.join(graph, what, (emit, pin))?;
        self.join(graph, from, (emit, Pin::Enter))?;
        Ok(emit)
    }

    fn say(&mut self, graph: GraphId, from: (NodeId, Pin), value: i64) -> Made<NodeId> {
        let what = self.fixture.literal_in(graph, Literal::Integer(value))?;
        self.says(graph, from, (what, Pin::Value))
    }
}

/// On `begin`, wait for the bell that comes with it, for a while.
fn waits(work: &mut Work) -> Outcome {
    let bell = Vec::from([port("held", Literal::Null(work.bell))]);
    let begin = work.fixture.signal(work.ear, "begin", bell)?;
    let forget = work.fixture.signal(work.ear, "forget", Vec::new())?;
    let body = work
        .fixture
        .method(work.ear, "attend", Vec::new(), Vec::new())?;
    let graph = body.graph;
    let handler = work.fixture.place_in(graph, Kind::Handler(begin))?;
    let wait = work.fixture.place_in(graph, Kind::Await(work.rang))?;
    let limit = Literal::Float(Float::new(0.3).ok_or("no number")?);
    let limit = work.fixture.literal_in(graph, limit)?;
    let bell = (handler, work.fixture.port_of_signal(begin, 0)?);
    work.join(graph, bell, (wait, Pin::Target))?;
    work.join(graph, (limit, Pin::Value), (wait, Pin::Seconds))?;
    work.join(graph, (handler, Pin::Next), (wait, Pin::Enter))?;
    let amount = (wait, work.fixture.port_of_signal(work.rang, 0)?);
    let list = (wait, work.fixture.port_of_signal(work.rang, 2)?);
    let of = DataType::List(Element::Integer);
    let many = work
        .fixture
        .place_in(graph, Kind::Collection(Operation::Length, of))?;
    work.join(graph, list, (many, Pin::Value))?;
    let sum = work.fixture.place_in(graph, Kind::AddInteger)?;
    work.join(graph, amount, (sum, Pin::Left))?;
    work.join(graph, (many, Pin::Result), (sum, Pin::Right))?;
    work.says(graph, (wait, Pin::Completed), (sum, Pin::Result))?;
    work.say(graph, (wait, TIMED_OUT), -1)?;
    // What the signal would have carried is the default of its type.
    let lost = work.say(graph, (wait, SOURCE_LOST), -2)?;
    work.says(graph, (lost, Pin::Next), amount)?;

    let handler = work.fixture.place_in(graph, Kind::Handler(forget))?;
    let cancel = work.fixture.place_in(graph, Kind::CancelWaits)?;
    work.join(graph, (handler, Pin::Next), (cancel, Pin::Enter))
}

/// `name`, which does `tie` between the bell it is given and `hear`.
fn joins(work: &mut Work, name: &str, (tie, hear): (Tie, SymbolId)) -> Outcome {
    let bell = Vec::from([port("held", Literal::Null(work.bell))]);
    let asks = tie == Tie::Asks;
    let gives = asks.then(|| port("answer", Literal::Boolean(false)));
    let gives = gives.into_iter().collect();
    let mut body = work.fixture.method(work.ear, name, bell, gives)?;
    let graph = body.graph;
    let link = Listen {
        tie,
        signal: work.rang,
        method: (tie != Tie::DisconnectAll).then_some(hear),
    };
    let node = work.fixture.place_in(graph, Kind::Listen(link))?;
    let bell = (body.entry, work.fixture.port_of(body.id, true, 0)?);
    work.join(graph, bell, (node, Pin::Target))?;
    if !asks {
        return work.join(graph, (body.entry, Pin::Next), (node, Pin::Enter));
    }
    let ret = work.fixture.returns(&mut body)?;
    let out = work.fixture.port_of(body.id, false, 0)?;
    work.join(graph, (node, Pin::Result), (ret, out))?;
    work.join(graph, (body.entry, Pin::Next), (ret, Pin::Enter))
}

fn connections(work: &mut Work, thing: SymbolId) -> Outcome {
    let list = Literal::default_of(DataType::List(Element::Integer));
    let takes = Vec::from([
        port("amount", Literal::Integer(0)),
        port("by", Literal::Null(thing)),
        port("list", list),
    ]);
    let hear = work.fixture.method(work.ear, "hear", takes, Vec::new())?;
    let amount = (hear.entry, work.fixture.port_of(hear.id, true, 0)?);
    work.says(hear.graph, (hear.entry, Pin::Next), amount)?;
    let connect = |deferred, once| Tie::Connect { deferred, once };
    joins(work, "turn_on", (connect(false, false), hear.id))?;
    joins(work, "later", (connect(true, true), hear.id))?;
    joins(work, "turn_off", (Tie::Disconnect, hear.id))?;
    joins(work, "turn_all_off", (Tie::DisconnectAll, hear.id))?;
    joins(work, "is_on", (Tie::Asks, hear.id))
}

/// The node of `graph` that `wanted` describes.
fn find(work: &Work, graph: GraphId, wanted: impl Fn(Kind) -> bool) -> Made<NodeId> {
    let session = work.fixture.authoring.session(graph).ok_or("no body")?;
    let mut nodes = session.graph().nodes();
    let node = nodes.find(|node| wanted(node.kind()));
    Ok(node.ok_or("no node")?.id())
}

/// A wait for a signal of the engine, and a function joined to it.
fn engine(work: &mut Work) -> Outcome {
    let catalog = catalog::catalog()?;
    let known = |form: &Form| matches!(form, Form::Signal { .. });
    let found = catalog.member("Timer", "timeout", known);
    let (owner, entry) = found.ok_or("no signal")?;
    let body = work
        .fixture
        .method(work.ear, "ticks", Vec::new(), Vec::new())?;
    let uses = |work: &mut Work, usage, graph| -> Made<NodeId> {
        let offer = catalog.offer(owner, entry).ok_or("not offered")?;
        let made = work.fixture.commit(&Refactor::Use(Box::new(Use {
            offer,
            usage,
            graph,
            position: Position::new(0, 900),
            wire: None,
        })))?;
        let id = made.symbol.ok_or("no signal")?;
        find(work, graph, |kind| kind.mentions().any(|held| held == id))
    };
    let wait = uses(work, Usage::Await, body.graph)?;
    let timer = work.fixture.authoring.symbols().native_named("Timer");
    let timer = timer.ok_or("the engine class was not taken")?.id;
    let given = Vec::from([port("held", Literal::Null(timer))]);
    let tick = work.fixture.signal(work.ear, "tick", given.clone())?;
    let handler = work.fixture.place_in(body.graph, Kind::Handler(tick))?;
    let held = (handler, work.fixture.port_of_signal(tick, 0)?);
    work.join(body.graph, held, (wait, Pin::Target))?;
    work.join(body.graph, (handler, Pin::Next), (wait, Pin::Enter))?;
    work.say(body.graph, (wait, Pin::Completed), 70)?;

    let struck = work
        .fixture
        .method(work.ear, "struck", Vec::new(), Vec::new())?;
    work.say(struck.graph, (struck.entry, Pin::Next), 80)?;
    let clock = work.fixture.method(work.ear, "clock", given, Vec::new())?;
    let connect = Tie::Connect {
        deferred: false,
        once: true,
    };
    let node = uses(work, Usage::Listen(connect), clock.graph)?;
    let session = work.fixture.authoring.session(clock.graph);
    let kind = session.and_then(|held| Some(held.graph().node(node)?.kind()));
    let Some(Kind::Listen(link)) = kind else {
        return Err("no connection".into());
    };
    let kind = Kind::Listen(Listen {
        method: Some(struck.id),
        ..link
    });
    let graph = clock.graph;
    work.fixture
        .commit(&Refactor::ReplaceNode { graph, node, kind })?;
    let node = find(work, graph, |held| held == kind)?;
    let timer = (clock.entry, work.fixture.port_of(clock.id, true, 0)?);
    work.join(graph, timer, (node, Pin::Target))?;
    work.join(graph, (clock.entry, Pin::Next), (node, Pin::Enter))
}

#[test]
fn signals_of_other_objects_are_awaited_and_joined() -> Outcome {
    let mut fixture = Fixture::new(0x5e6)?;
    let catalog = catalog::catalog()?;
    let offer = catalog.offer_class("Resource").ok_or("no class")?;
    let thing = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let bell = fixture.class("Bell")?;
    let list = Literal::default_of(DataType::List(Element::Integer));
    let carried = Vec::from([
        port("amount", Literal::Integer(0)),
        port("by", Literal::Null(thing)),
        port("list", list),
    ]);
    let rang = fixture.signal(bell, "rang", carried)?;
    let ear = fixture.class("Ear")?;
    let given = Vec::from([port("number", Literal::Integer(0))]);
    let said = fixture.signal(ear, "said", given)?;
    let mut work = Work {
        fixture,
        ear,
        bell,
        rang,
        said,
    };
    waits(&mut work)?;
    connections(&mut work, thing)?;
    engine(&mut work)?;
    let input = Input::capture(&work.fixture.authoring, |_| None)?;
    let generated = compile(&input.against(None))?;
    let lines = [
        "CARRIED [7] 0",
        "LATE [-1] 0",
        "LOST [-2, 0, 1]",
        "AWAY [2]",
        "JOINED 1",
        "FREED 0",
        "CANCELLED 0",
        "FULL 16",
        "ALL 16 16",
        "ASKS false",
        "ASKS true",
        "ON [4]",
        "HELD 2",
        "CLEARED 1",
        "WAITED [8]",
        "SOON []",
        "LATER [6]",
        "TIMER [80, 70]",
        "Frameworks fault Null",
        "Frameworks fault Capacity",
    ];
    play(&generated, "listeners", (PLAY, &lines))
}
