//! The nodes that decide which way execution goes, how many times and when,
//! running in the engine.

use crate::promises::play;
use crate::support::{Fixture, Function, Made, Outcome, port};
use compiler::{Input, compile};
use visual::authoring::{PortDraft, Refactor, TunnelDraft};
use visual::document::GraphId;
use visual::graph::{DataType, Element, Flow, Key, Kind, Literal, NodeId, Pin, Relation, SymbolId};
use visual::semantic::{Carries, Purity};

const PLAY: &str = r#"extends SceneTree

var heard = []

func told(flows, asked: Callable) -> Array:
	heard = []
	asked.call()
	return heard

func _initialize():
	var flows = Flows.new()
	var other = Flows.new()
	root.add_child(flows)
	root.add_child(other)
	for held in [flows, other]:
		held.said.connect(func(n): heard.append(n))
	print("SEQUENCE ", told(flows, flows.in_order))
	for last in [0, 1, 3]:
		print("RANGE ", last, " ", told(flows, flows.range_up.bind(0, last, 1)))
	print("DOWN ", told(flows, flows.range_up.bind(5, 0, -2)))
	print("EDGE ", told(flows, flows.range_up.bind(9223372036854775805, 9223372036854775807, 5)))
	print("NESTED ", told(flows, flows.nested))
	print("SKIPS ", told(flows, flows.skips))
	print("WHILE ", told(flows, flows.while_less))
	print("EACH ", told(flows, flows.each_item))
	print("SWITCH ", told(flows, flows.chosen.bind("b")), told(flows, flows.chosen.bind("z")))
	print("ONCE ", told(flows, func():
		for held in [flows, flows, other, flows]: held.once(false)
		flows.once(true)
		flows.once(false)))
	print("TIMES ", told(flows, func(): for n in 4: flows.times()))
	print("FLIP ", told(flows, func(): for n in 3: flows.flip()))
	print("MULTI ", told(flows, func(): for n in 5: flows.multi(false, false)))
	var many = Flows.new()
	many.said.connect(func(n): heard.append(n))
	var all = told(many, func(): for n in 6: many.multi(true, true))
	var first = all.slice(0, 3)
	var second = all.slice(3, 6)
	first.sort()
	second.sort()
	print("RANDOM ", first, " ", second)
	many.free()
	print("GATE ", told(flows, func():
		for way in [0, 2, 0, 1, 0, 3, 0, 3, 0]: flows.gate(way)))
	print("USES ", told(flows, func(): for n in 3: flows.each_use()))
	flows.certain(true)
	flows.certain(false)
	flows.range_up(0, 5, 0)
	await process_frame
	heard = []
	flows.go.emit()
	print("BEFORE ", heard)
	await create_timer(0.4).timeout
	print("WAITED ", heard)
	heard = []
	for n in 3:
		flows.poke.emit()
		await create_timer(0.02).timeout
	print("QUIET ", heard)
	await create_timer(0.4).timeout
	print("SETTLED ", heard)
	heard = []
	flows.doze.emit()
	print("CALLED ", heard)
	await create_timer(0.4).timeout
	print("CAME BACK ", heard, " ", flows.has_method("dwell"))
	flows.queue_free()
	other.queue_free()
	await process_frame
	quit()
"#;

struct Work {
    fixture: Fixture,
    class: SymbolId,
    said: SymbolId,
}

impl Work {
    fn method(&mut self, name: &str, inputs: Vec<PortDraft>) -> Made<Function> {
        self.fixture.method(self.class, name, inputs, Vec::new())
    }

    fn node(&mut self, graph: GraphId, flow: Flow) -> Made<NodeId> {
        self.fixture.place_in(graph, Kind::Flow(flow))
    }

    fn join(&mut self, graph: GraphId, from: (NodeId, Pin), to: (NodeId, Pin)) -> Outcome {
        self.fixture.connect_in(graph, from, to)
    }

    /// Say the number at `what` after `from`.
    fn says(&mut self, graph: GraphId, from: (NodeId, Pin), what: (NodeId, Pin)) -> Made<NodeId> {
        let emit = self.fixture.place_in(graph, Kind::Emit(self.said))?;
        let pin = self.fixture.port_of_signal(self.said, 0)?;
        self.join(graph, what, (emit, pin))?;
        self.join(graph, from, (emit, Pin::Enter))?;
        Ok(emit)
    }

    fn whole(&mut self, graph: GraphId, value: i64) -> Made<(NodeId, Pin)> {
        let node = self.fixture.literal_in(graph, Literal::Integer(value))?;
        Ok((node, Pin::Value))
    }

    fn say(&mut self, graph: GraphId, from: (NodeId, Pin), value: i64) -> Made<NodeId> {
        let what = self.whole(graph, value)?;
        self.says(graph, from, what)
    }

    fn given(&self, body: &Function, at: usize) -> Made<(NodeId, Pin)> {
        Ok((body.entry, self.fixture.port_of(body.id, true, at)?))
    }

    /// What `kind` makes of the two numbers.
    fn makes(
        &mut self,
        graph: GraphId,
        kind: Kind,
        (left, right): ((NodeId, Pin), (NodeId, Pin)),
    ) -> Made<(NodeId, Pin)> {
        let node = self.fixture.place_in(graph, kind)?;
        self.join(graph, left, (node, Pin::Left))?;
        self.join(graph, right, (node, Pin::Right))?;
        Ok((node, Pin::Result))
    }

    /// A loop from zero up to `last`, entered from `from`.
    fn turns(&mut self, graph: GraphId, from: (NodeId, Pin), last: i64) -> Made<NodeId> {
        let node = self.node(graph, Flow::For)?;
        let zero = self.whole(graph, 0)?;
        let last = self.whole(graph, last)?;
        self.join(graph, zero, (node, Pin::First))?;
        self.join(graph, last, (node, Pin::Last))?;
        self.join(graph, from, (node, Pin::Enter))?;
        Ok(node)
    }
}

fn loops(work: &mut Work) -> Outcome {
    let body = work.method("in_order", Vec::new())?;
    let node = work.node(body.graph, Flow::Sequence(3))?;
    work.join(body.graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
    for at in 0..3 {
        work.say(body.graph, (node, Pin::Slot(at)), i64::from(at) + 1)?;
    }

    let ports = ["first", "last", "step"].map(|name| port(name, Literal::Integer(0)));
    let body = work.method("range_up", Vec::from(ports))?;
    let node = work.node(body.graph, Flow::For)?;
    for (at, pin) in [Pin::First, Pin::Last, Pin::Step].into_iter().enumerate() {
        let given = work.given(&body, at)?;
        work.join(body.graph, given, (node, pin))?;
    }
    work.join(body.graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
    work.says(body.graph, (node, Pin::Body), (node, Pin::Index))?;
    work.say(body.graph, (node, Pin::Completed), 100)?;

    // For each outer turn, the inner loop stops where both are the same.
    let body = work.method("nested", Vec::new())?;
    let graph = body.graph;
    let outer = work.turns(graph, (body.entry, Pin::Next), 3)?;
    let inner = work.turns(graph, (outer, Pin::Body), 3)?;
    let indices = ((outer, Pin::Index), (inner, Pin::Index));
    let same = Kind::Relate(Relation::Equal, DataType::Integer);
    let same = work.makes(graph, same, indices)?;
    let branch = work.fixture.place_in(graph, Kind::Branch)?;
    work.join(graph, same, (branch, Pin::Condition))?;
    work.join(graph, (inner, Pin::Body), (branch, Pin::Enter))?;
    work.join(graph, (branch, Pin::True), (inner, Pin::Break))?;
    let ten = work.whole(graph, 10)?;
    let tens = work.makes(graph, Kind::MultiplyInteger, ((outer, Pin::Index), ten))?;
    let both = work.makes(graph, Kind::AddInteger, (tens, (inner, Pin::Index)))?;
    work.says(graph, (branch, Pin::False), both)?;
    work.say(graph, (outer, Pin::Completed), 100)?;

    let body = work.method("skips", Vec::new())?;
    let graph = body.graph;
    let node = work.turns(graph, (body.entry, Pin::Next), 4)?;
    let two = work.whole(graph, 2)?;
    let less = Kind::Relate(Relation::Less, DataType::Integer);
    let less = work.makes(graph, less, ((node, Pin::Index), two))?;
    let branch = work.fixture.place_in(graph, Kind::Branch)?;
    work.join(graph, less, (branch, Pin::Condition))?;
    work.join(graph, (node, Pin::Body), (branch, Pin::Enter))?;
    work.join(graph, (branch, Pin::True), (node, Pin::Continue))?;
    work.says(graph, (branch, Pin::False), (node, Pin::Index))?;

    let body = work.method("while_less", Vec::new())?;
    let graph = body.graph;
    let count = work.fixture.variable(body.id, "count", DataType::Integer)?;
    let get = (work.fixture.place_in(graph, Kind::Get(count))?, Pin::Value);
    let three = work.whole(graph, 3)?;
    let less = Kind::Relate(Relation::Less, DataType::Integer);
    let less = work.makes(graph, less, (get, three))?;
    let node = work.node(graph, Flow::While)?;
    work.join(graph, less, (node, Pin::Condition))?;
    work.join(graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
    let one = work.whole(graph, 1)?;
    let more = work.makes(graph, Kind::AddInteger, (get, one))?;
    let set = work.fixture.place_in(graph, Kind::Set(count))?;
    work.join(graph, more, (set, Pin::Value))?;
    work.join(graph, (node, Pin::Body), (set, Pin::Enter))?;
    work.says(graph, (set, Pin::Next), get)?;
    work.say(graph, (node, Pin::Completed), 100)?;
    Ok(())
}

fn choices(work: &mut Work) -> Outcome {
    let body = work.method("each_item", Vec::new())?;
    let graph = body.graph;
    let whole = Element::of(DataType::Integer).ok_or("no element")?;
    let key = Key::of(DataType::Integer).ok_or("no key")?;
    let numbers = || [8, 3, 8].map(Literal::Integer);
    let held = [
        (
            DataType::List(whole),
            Literal::List {
                of: whole,
                items: numbers().into(),
            },
        ),
        (
            DataType::Set(key),
            Literal::Set {
                of: key,
                items: [3, 8].map(Literal::Integer).into(),
            },
        ),
        (
            DataType::Map(key, whole),
            Literal::Map {
                key,
                of: whole,
                entries: [(1, 10), (2, 20)]
                    .map(|(key, held)| (Literal::Integer(key), Literal::Integer(held)))
                    .into(),
            },
        ),
    ];
    let mut last = (body.entry, Pin::Next);
    for (ty, value) in held {
        let node = work.node(graph, Flow::Each(ty))?;
        let given = work.fixture.literal_in(graph, value)?;
        work.join(graph, (given, Pin::Value), (node, Pin::In))?;
        work.join(graph, last, (node, Pin::Enter))?;
        if matches!(ty, DataType::Map(..)) {
            let said = work.says(graph, (node, Pin::Body), (node, Pin::Key))?;
            work.says(graph, (said, Pin::Next), (node, Pin::Value))?;
        } else {
            work.says(graph, (node, Pin::Body), (node, Pin::Item))?;
        }
        last = (node, Pin::Completed);
    }

    let text = |name| port(name, Literal::default_of(DataType::Text));
    let body = work.method("chosen", Vec::from([text("word")]))?;
    let graph = body.graph;
    let node = work.node(graph, Flow::Match(DataType::Text, 2))?;
    let given = work.given(&body, 0)?;
    work.join(graph, given, (node, Pin::Value))?;
    work.join(graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
    for (at, word) in ["a", "b"].into_iter().enumerate() {
        let held = work.fixture.literal_in(graph, Literal::Text(word.into()))?;
        let pin = Pin::Slot(u8::try_from(at)?);
        work.join(graph, (held, Pin::Value), (node, pin))?;
        work.say(graph, (node, pin), i64::try_from(at)?)?;
    }
    work.say(graph, (node, Pin::Fallback), 9)?;

    let flag = port("holds", Literal::Boolean(true));
    let body = work.method("certain", Vec::from([flag]))?;
    let graph = body.graph;
    let node = work.node(graph, Flow::Assert)?;
    let given = work.given(&body, 0)?;
    let held = Literal::Text("the door must be there".into());
    let held = work.fixture.literal_in(graph, held)?;
    work.join(graph, given, (node, Pin::Condition))?;
    work.join(graph, (held, Pin::Value), (node, Pin::Message))?;
    work.join(graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
    work.say(graph, (node, Pin::Next), 5)?;
    Ok(())
}

/// Nodes that remember what they did.
fn remembers(work: &mut Work) -> Outcome {
    let flag = |name| port(name, Literal::Boolean(false));
    let body = work.method("once", Vec::from([flag("again")]))?;
    let graph = body.graph;
    let node = work.node(graph, Flow::Once(false))?;
    let branch = work.fixture.place_in(graph, Kind::Branch)?;
    let given = work.given(&body, 0)?;
    work.join(graph, given, (branch, Pin::Condition))?;
    work.join(graph, (body.entry, Pin::Next), (branch, Pin::Enter))?;
    work.join(graph, (branch, Pin::True), (node, Pin::Reset))?;
    work.join(graph, (branch, Pin::False), (node, Pin::Enter))?;
    work.say(graph, (node, Pin::Next), 1)?;

    let body = work.method("times", Vec::new())?;
    let graph = body.graph;
    let node = work.node(graph, Flow::Times)?;
    let two = work.whole(graph, 2)?;
    work.join(graph, two, (node, Pin::Amount))?;
    work.join(graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
    work.says(graph, (node, Pin::Next), (node, Pin::Index))?;

    let body = work.method("flip", Vec::new())?;
    let graph = body.graph;
    let node = work.node(graph, Flow::Flip)?;
    work.join(graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
    work.say(graph, (node, Pin::True), 1)?;
    work.say(graph, (node, Pin::False), 2)?;

    let body = work.method("multi", Vec::from([flag("loop"), flag("random")]))?;
    let graph = body.graph;
    let node = work.node(graph, Flow::Multi(3))?;
    for (at, pin) in [Pin::Loop, Pin::Random].into_iter().enumerate() {
        let given = work.given(&body, at)?;
        work.join(graph, given, (node, pin))?;
    }
    let one = work.whole(graph, 1)?;
    work.join(graph, one, (node, Pin::Start))?;
    let seed = work.whole(graph, 42)?;
    work.join(graph, seed, (node, Pin::Seed))?;
    work.join(graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
    for at in 0..3 {
        work.say(graph, (node, Pin::Slot(at)), i64::from(at))?;
    }

    let way = port("way", Literal::Integer(0));
    let body = work.method("gate", Vec::from([way]))?;
    let graph = body.graph;
    let node = work.node(graph, Flow::Gate(false))?;
    let choose = work.node(graph, Flow::Match(DataType::Integer, 4))?;
    let given = work.given(&body, 0)?;
    work.join(graph, given, (choose, Pin::Value))?;
    work.join(graph, (body.entry, Pin::Next), (choose, Pin::Enter))?;
    let ways = [Pin::Enter, Pin::Close, Pin::Open, Pin::Toggle];
    for ((at, pin), held) in (0..).zip(ways).zip(0..) {
        let held = work.whole(graph, held)?;
        work.join(graph, held, (choose, Pin::Slot(at)))?;
        work.join(graph, (choose, Pin::Slot(at)), (node, pin))?;
    }
    work.say(graph, (node, Pin::Next), 1)?;
    Ok(())
}

/// A macro that lets through once, used twice: each use remembers its own.
fn expansions(work: &mut Work) -> Outcome {
    let made = work.fixture.commit(&Refactor::CreateMacro)?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("no macro")?;
    let tunnel = |name: &str| TunnelDraft {
        id: None,
        name: name.into(),
        carries: Carries::Execution,
    };
    work.fixture.commit(&Refactor::SetTunnels {
        id,
        inputs: vec![tunnel("in")],
        outputs: vec![tunnel("out")],
    })?;
    let declared = work.fixture.authoring.symbols().expansion(id);
    let declared = declared.ok_or("no declaration")?;
    let way_in = Pin::Port(declared.inputs.first().ok_or("no input")?.id);
    let out = Pin::Port(declared.outputs.first().ok_or("no output")?.id);
    let session = work.fixture.authoring.session(graph).ok_or("no body")?;
    let find = |kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    let inputs = find(Kind::Inputs(id)).ok_or("no inputs node")?;
    let outputs = find(Kind::Outputs(id)).ok_or("no outputs node")?;
    let once = work.node(graph, Flow::Once(false))?;
    work.join(graph, (inputs, way_in), (once, Pin::Enter))?;
    work.join(graph, (once, Pin::Next), (outputs, out))?;

    let body = work.method("each_use", Vec::new())?;
    let graph = body.graph;
    let first = work.fixture.place_in(graph, Kind::Expand(id))?;
    let order = work.node(graph, Flow::Sequence(2))?;
    work.join(graph, (body.entry, Pin::Next), (order, Pin::Enter))?;
    work.join(graph, (order, Pin::Slot(0)), (first, way_in))?;
    work.say(graph, (first, out), 1)?;
    let second = work.fixture.place_in(graph, Kind::Expand(id))?;
    work.join(graph, (order, Pin::Slot(1)), (second, way_in))?;
    work.say(graph, (second, out), 2)?;
    Ok(())
}

/// Waits inside what comes back, and one that starts over.
fn waits(work: &mut Work) -> Outcome {
    let graph = work.method("listen", Vec::new())?.graph;
    let go = work.fixture.signal(work.class, "go", Vec::new())?;
    let poke = work.fixture.signal(work.class, "poke", Vec::new())?;
    let handler = work.fixture.place_in(graph, Kind::Handler(go))?;
    let order = work.node(graph, Flow::Sequence(2))?;
    work.join(graph, (handler, Pin::Next), (order, Pin::Enter))?;
    let turns = work.turns(graph, (order, Pin::Slot(0)), 3)?;
    let said = work.says(graph, (turns, Pin::Body), (turns, Pin::Index))?;
    let delay = work.fixture.place_in(graph, Kind::Delay)?;
    let brief = Literal::Float(visual::graph::Float::new(0.02).ok_or("no number")?);
    let brief = work.fixture.literal_in(graph, brief)?;
    work.join(graph, (brief, Pin::Value), (delay, Pin::Seconds))?;
    work.join(graph, (said, Pin::Next), (delay, Pin::Enter))?;
    let ten = work.whole(graph, 10)?;
    let more = work.makes(graph, Kind::AddInteger, ((turns, Pin::Index), ten))?;
    work.says(graph, (delay, Pin::Completed), more)?;
    work.say(graph, (order, Pin::Slot(1)), 100)?;

    let handler = work.fixture.place_in(graph, Kind::Handler(poke))?;
    let quiet = work.node(graph, Flow::Retrigger)?;
    let pause = Literal::Float(visual::graph::Float::new(0.2).ok_or("no number")?);
    let pause = work.fixture.literal_in(graph, pause)?;
    work.join(graph, (pause, Pin::Value), (quiet, Pin::Seconds))?;
    work.join(graph, (handler, Pin::Next), (quiet, Pin::Enter))?;
    work.say(graph, (quiet, Pin::Completed), 7)?;
    Ok(())
}

/// A function that waits twice, each time with locals of its own, and leaves
/// what it had pending when it returns.
fn waited_for(work: &mut Work) -> Outcome {
    let given = Vec::from([port("number", Literal::Integer(0))]);
    let result = Vec::from([port("more", Literal::Integer(0))]);
    let body = work.fixture.method(work.class, "dwell", given, result)?;
    let id = body.id;
    let purity = Purity::Waits;
    work.fixture.commit(&Refactor::SetPurity { id, purity })?;
    let graph = body.graph;
    let kept = work.fixture.variable(id, "kept", DataType::Integer)?;
    let order = work.node(graph, Flow::Sequence(2))?;
    work.join(graph, (body.entry, Pin::Next), (order, Pin::Enter))?;
    let held = work.fixture.place_in(graph, Kind::Get(kept))?;
    let number = work.given(&body, 0)?;
    let sum = work.makes(graph, Kind::AddInteger, ((held, Pin::Value), number))?;
    let set = work.fixture.place_in(graph, Kind::Set(kept))?;
    work.join(graph, sum, (set, Pin::Value))?;
    work.join(graph, (order, Pin::Slot(0)), (set, Pin::Enter))?;
    let delay = work.fixture.place_in(graph, Kind::Delay)?;
    let brief = Literal::Float(visual::graph::Float::new(0.02).ok_or("no number")?);
    let brief = work.fixture.literal_in(graph, brief)?;
    work.join(graph, (brief, Pin::Value), (delay, Pin::Seconds))?;
    work.join(graph, (set, Pin::Next), (delay, Pin::Enter))?;
    let after = work.fixture.place_in(graph, Kind::Get(kept))?;
    let said = work.says(graph, (delay, Pin::Completed), (after, Pin::Value))?;
    let hundred = work.whole(graph, 100)?;
    let more = work.makes(graph, Kind::AddInteger, ((after, Pin::Value), hundred))?;
    let back = match body.ret {
        Some(held) => held,
        None => work.fixture.place_in(graph, Kind::Return(id))?,
    };
    let out = work.fixture.port_of(id, false, 0)?;
    work.join(graph, more, (back, out))?;
    work.join(graph, (said, Pin::Next), (back, Pin::Enter))?;
    let never = work.say(graph, (order, Pin::Slot(1)), 999)?;
    let end = work.fixture.place_in(graph, Kind::Return(id))?;
    work.join(graph, (never, Pin::Next), (end, Pin::Enter))?;
    work.join(graph, hundred, (end, out))?;

    let graph = work.method("await_dwell", Vec::new())?.graph;
    let doze = work.fixture.signal(work.class, "doze", Vec::new())?;
    let handler = work.fixture.place_in(graph, Kind::Handler(doze))?;
    let turns = work.turns(graph, (handler, Pin::Next), 2)?;
    let call = work.fixture.place_in(graph, Kind::Call(id))?;
    let five = work.whole(graph, 5)?;
    let number = work.makes(graph, Kind::AddInteger, ((turns, Pin::Index), five))?;
    let input = work.fixture.port_of(id, true, 0)?;
    work.join(graph, number, (call, input))?;
    work.join(graph, (turns, Pin::Body), (call, Pin::Enter))?;
    work.says(graph, (call, Pin::Next), (call, out))?;
    work.say(graph, (turns, Pin::Completed), 7)?;
    Ok(())
}

#[test]
fn execution_goes_the_way_and_the_times_the_author_said() -> Outcome {
    let mut fixture = Fixture::new(0x5c4)?;
    let class = fixture.class("Flows")?;
    let given = Vec::from([port("number", Literal::Integer(0))]);
    let said = fixture.signal(class, "said", given)?;
    let mut work = Work {
        fixture,
        class,
        said,
    };
    loops(&mut work)?;
    choices(&mut work)?;
    remembers(&mut work)?;
    expansions(&mut work)?;
    waits(&mut work)?;
    waited_for(&mut work)?;
    let input = Input::capture(&work.fixture.authoring, |_| None)?;
    let generated = compile(&input.against(None))?;
    let lines = [
        "SEQUENCE [1, 2, 3]",
        "RANGE 0 [100]",
        "RANGE 1 [0, 100]",
        "RANGE 3 [0, 1, 2, 100]",
        "DOWN [5, 3, 1, 100]",
        "EDGE [9223372036854775805, 100]",
        "NESTED [10, 20, 21, 100]",
        "SKIPS [2, 3]",
        "WHILE [1, 2, 3, 100]",
        "EACH [8, 3, 8, 3, 8, 1, 10, 2, 20]",
        "SWITCH [1][9]",
        "ONCE [1, 1, 1]",
        "TIMES [1, 2]",
        "FLIP [1, 2, 1]",
        "MULTI [1, 2, 0]",
        "RANDOM [0, 1, 2] [0, 1, 2]",
        "GATE [1, 1]",
        "USES [1, 2]",
        "Failed",
        "the door must be there",
        "OutOfRange",
        "BEFORE [0]",
        "WAITED [0, 10, 1, 11, 2, 12, 100]",
        "QUIET []",
        "SETTLED [7]",
        "CALLED []",
        "CAME BACK [5, 105, 6, 106, 7] false",
    ];
    play(&generated, "flow", (PLAY, &lines))
}
