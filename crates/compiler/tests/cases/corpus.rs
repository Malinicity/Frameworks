//! One document with a function for each behaviour a program can have.

use super::support::{Fixture, Function, Made, Outcome, port};
use std::sync::OnceLock;
use visual::authoring::{Authoring, Refactor};
use visual::document::DocumentData;
use visual::document::GraphId;
use visual::graph::{DataType, Element, Key, Kind, Literal, NodeId, Operation, Pin, SymbolId};
use visual::semantic::Purity;

#[path = "captures.rs"]
mod captures;
#[path = "frames.rs"]
mod frames;
#[path = "gate.rs"]
mod gate;
#[path = "numeric.rs"]
mod numeric;
#[path = "reuse.rs"]
mod reuse;

pub(crate) type End = (NodeId, Pin);

pub(crate) struct Wire<'a> {
    fixture: &'a mut Fixture,
    graph: GraphId,
}

impl Wire<'_> {
    fn node(&mut self, kind: Kind) -> Made<NodeId> {
        self.fixture.place_in(self.graph, kind)
    }

    fn link(&mut self, from: End, to: End) -> Outcome {
        self.fixture.connect_in(self.graph, from, to)
    }

    fn then(&mut self, from: NodeId, to: NodeId) -> Outcome {
        self.link((from, Pin::Next), (to, Pin::Enter))
    }
}

pub(crate) fn int(name: &str) -> visual::authoring::PortDraft {
    port(name, Literal::Integer(0))
}

fn add_function(fixture: &mut Fixture) -> Made<Function> {
    let mut f = fixture.function("add", vec![int("a"), int("b")], vec![int("sum")])?;
    let ret = fixture.returns(&mut f)?;
    let (a, b, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, true, 1)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let sum = w.node(Kind::AddInteger)?;
    w.link((f.entry, a), (sum, Pin::Left))?;
    w.link((f.entry, b), (sum, Pin::Right))?;
    w.link((sum, Pin::Result), (ret, out))?;
    w.then(f.entry, ret)?;
    Ok(f)
}

fn twice(fixture: &mut Fixture, add: &Function) -> Outcome {
    let mut f = fixture.function("twice", vec![int("x")], vec![int("sum")])?;
    let ret = fixture.returns(&mut f)?;
    let (x, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let (left, right, result) = (
        fixture.port_of(add.id, true, 0)?,
        fixture.port_of(add.id, true, 1)?,
        fixture.port_of(add.id, false, 0)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let call = w.node(Kind::Call(add.id))?;
    w.link((f.entry, x), (call, left))?;
    w.link((f.entry, x), (call, right))?;
    w.link((call, result), (ret, out))?;
    w.then(f.entry, call)?;
    w.then(call, ret)
}

fn choose(fixture: &mut Fixture) -> Outcome {
    let flag = port("flag", Literal::Boolean(false));
    let mut f = fixture.function(
        "choose",
        vec![flag, int("a"), int("b")],
        vec![int("picked")],
    )?;
    let held = fixture.variable(f.id, "held", DataType::Integer)?;
    let ret = fixture.returns(&mut f)?;
    let (c, a, b, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, true, 1)?,
        fixture.port_of(f.id, true, 2)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let branch = w.node(Kind::Branch)?;
    let (first, second) = (w.node(Kind::Set(held))?, w.node(Kind::Set(held))?);
    let get = w.node(Kind::Get(held))?;
    w.link((f.entry, c), (branch, Pin::Condition))?;
    w.then(f.entry, branch)?;
    w.link((branch, Pin::True), (first, Pin::Enter))?;
    w.link((branch, Pin::False), (second, Pin::Enter))?;
    w.link((f.entry, a), (first, Pin::Value))?;
    w.link((f.entry, b), (second, Pin::Value))?;
    w.then(first, ret)?;
    w.then(second, ret)?;
    w.link((get, Pin::Value), (ret, out))
}

fn pick(fixture: &mut Fixture) -> Outcome {
    let (color, cases) = fixture.enumeration("Color", &["Red", "Green", "Blue"])?;
    let by = port(
        "tint",
        Literal::Case {
            of: color,
            case: *cases.first().ok_or("no case")?,
        },
    );
    let mut f = fixture.function("pick", vec![by], vec![int("code")])?;
    let held = fixture.variable(f.id, "current", DataType::Integer)?;
    let ret = fixture.returns(&mut f)?;
    let (input, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let switch = w.node(Kind::Switch(color))?;
    let get = w.node(Kind::Get(held))?;
    w.link((f.entry, input), (switch, Pin::Value))?;
    w.then(f.entry, switch)?;
    for (index, case) in cases.iter().enumerate() {
        let set = w.node(Kind::Set(held))?;
        let code = w
            .fixture
            .literal_in(f.graph, Literal::Integer(10 * (index as i64 + 1)))?;
        w.link((switch, Pin::Port(*case)), (set, Pin::Enter))?;
        w.link((code, Pin::Value), (set, Pin::Value))?;
        w.then(set, ret)?;
    }
    w.link((get, Pin::Value), (ret, out))
}

/// Adds 0, 1, 2, ... to a total until the counter is in {5}: 0+1+2+3+4.
fn sum_to_five(fixture: &mut Fixture) -> Outcome {
    summing(fixture, "sum_to_five", 5)
}

/// The same loop with a million turns: the workload that measures a loop.
fn sum_to_million(fixture: &mut Fixture) -> Outcome {
    summing(fixture, "sum_to_million", 1_000_000)
}

fn summing(fixture: &mut Fixture, name: &str, stop: i64) -> Outcome {
    let mut f = fixture.function(name, vec![], vec![int("total")])?;
    let (total, counter) = (
        fixture.variable(f.id, "running", DataType::Integer)?,
        fixture.variable(f.id, "counter", DataType::Integer)?,
    );
    let ret = fixture.returns(&mut f)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let done = Literal::Set {
        of: Key::Integer,
        items: Box::from([Literal::Integer(stop)]),
    };
    let finish = fixture.literal_in(f.graph, done)?;
    let one = fixture.literal_in(f.graph, Literal::Integer(1))?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let contains = w.node(Kind::Collection(
        Operation::Contains,
        DataType::Set(Key::Integer),
    ))?;
    let branch = w.node(Kind::Branch)?;
    let (get_counter, get_total) = (w.node(Kind::Get(counter))?, w.node(Kind::Get(total))?);
    let (add_total, add_counter) = (w.node(Kind::AddInteger)?, w.node(Kind::AddInteger)?);
    let (set_total, set_counter) = (w.node(Kind::Set(total))?, w.node(Kind::Set(counter))?);
    let result = w.node(Kind::Get(total))?;
    w.link((finish, Pin::Value), (contains, Pin::Value))?;
    w.link((get_counter, Pin::Value), (contains, Pin::Item))?;
    w.link((contains, Pin::Result), (branch, Pin::Condition))?;
    w.then(f.entry, branch)?;
    w.link((branch, Pin::True), (ret, Pin::Enter))?;
    w.link((branch, Pin::False), (set_total, Pin::Enter))?;
    w.link((get_total, Pin::Value), (add_total, Pin::Left))?;
    w.link((get_counter, Pin::Value), (add_total, Pin::Right))?;
    w.link((add_total, Pin::Result), (set_total, Pin::Value))?;
    w.then(set_total, set_counter)?;
    w.link((get_counter, Pin::Value), (add_counter, Pin::Left))?;
    w.link((one, Pin::Value), (add_counter, Pin::Right))?;
    w.link((add_counter, Pin::Result), (set_counter, Pin::Value))?;
    w.link((set_counter, Pin::Next), (branch, Pin::Enter))?;
    w.link((result, Pin::Value), (ret, out))
}

fn overflow(fixture: &mut Fixture) -> Outcome {
    let mut f = fixture.function("square", vec![int("n")], vec![int("product")])?;
    let ret = fixture.returns(&mut f)?;
    let (n, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let product = w.node(Kind::MultiplyInteger)?;
    w.link((f.entry, n), (product, Pin::Left))?;
    w.link((f.entry, n), (product, Pin::Right))?;
    w.link((product, Pin::Result), (ret, out))?;
    w.then(f.entry, ret)
}

fn scale(fixture: &mut Fixture) -> Outcome {
    let k = port("k", Literal::Float(visual::graph::Float::default()));
    let out = port("scaled", Literal::Float(visual::graph::Float::default()));
    let mut f = fixture.function("scale", vec![int("n"), k], vec![out])?;
    let ret = fixture.returns(&mut f)?;
    let (n, k, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, true, 1)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let (widen, times) = (w.node(Kind::ToFloat)?, w.node(Kind::Multiply)?);
    w.link((f.entry, n), (widen, Pin::Value))?;
    w.link((widen, Pin::Result), (times, Pin::Left))?;
    w.link((f.entry, k), (times, Pin::Right))?;
    w.link((times, Pin::Result), (ret, out))?;
    w.then(f.entry, ret)
}

/// Appends a then b to an empty list and returns its length and its item 1.
fn collect(fixture: &mut Fixture) -> Outcome {
    let mut f = fixture.function(
        "collect",
        vec![int("a"), int("b")],
        vec![int("length"), int("second")],
    )?;
    let list = fixture.variable(f.id, "items", DataType::List(Element::Integer))?;
    let ret = fixture.returns(&mut f)?;
    let (a, b) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, true, 1)?,
    );
    let (length, second) = (
        fixture.port_of(f.id, false, 0)?,
        fixture.port_of(f.id, false, 1)?,
    );
    let one = fixture.literal_in(f.graph, Literal::Integer(1))?;
    let ty = DataType::List(Element::Integer);
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let (first_add, second_add) = (
        w.node(Kind::Collection(Operation::Append, ty))?,
        w.node(Kind::Collection(Operation::Append, ty))?,
    );
    let (first_set, second_set) = (w.node(Kind::Set(list))?, w.node(Kind::Set(list))?);
    let (get, mid) = (w.node(Kind::Get(list))?, w.node(Kind::Get(list))?);
    let (count, item) = (
        w.node(Kind::Collection(Operation::Length, ty))?,
        w.node(Kind::Collection(Operation::Get, ty))?,
    );
    let start = w.node(Kind::Get(list))?;
    w.link((start, Pin::Value), (first_add, Pin::Value))?;
    w.link((f.entry, a), (first_add, Pin::Item))?;
    w.link((first_add, Pin::Result), (first_set, Pin::Value))?;
    w.then(f.entry, first_set)?;
    w.link((mid, Pin::Value), (second_add, Pin::Value))?;
    w.link((f.entry, b), (second_add, Pin::Item))?;
    w.link((second_add, Pin::Result), (second_set, Pin::Value))?;
    w.then(first_set, second_set)?;
    w.then(second_set, ret)?;
    w.link((get, Pin::Value), (count, Pin::Value))?;
    w.link((count, Pin::Result), (ret, length))?;
    w.link((get, Pin::Value), (item, Pin::Value))?;
    w.link((one, Pin::Value), (item, Pin::Index))?;
    w.link((item, Pin::Item), (ret, second))
}

fn say(fixture: &mut Fixture) -> Outcome {
    let text = port("text", Literal::Text(Box::default()));
    let f = fixture.function("say", vec![text], vec![])?;
    let text = fixture.port_of(f.id, true, 0)?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let print = w.node(Kind::Print)?;
    w.link((f.entry, text), (print, Pin::Message))?;
    w.then(f.entry, print)
}

/// Text that Rust would read as something else, in a function whose name is a
/// keyword of Rust, and another that is not ASCII.
fn quoted(fixture: &mut Fixture, name: &str) -> Outcome {
    let f = fixture.function(name, vec![], vec![])?;
    let text = fixture.literal_in(
        f.graph,
        Literal::Text(Box::from("a\"b\\c{}\n\u{e9}\u{1F600}\t")),
    )?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let print = w.node(Kind::Print)?;
    w.link((text, Pin::Value), (print, Pin::Message))?;
    w.then(f.entry, print)
}

fn named(name: &str, built: Outcome) -> Outcome {
    built.map_err(|error| [name, ": ", &error.to_string()].concat().into())
}

/// On a hit: say so, wait, then remember how hard it was. `remembered` reads it.
fn listener(fixture: &mut Fixture, class: SymbolId, hit: SymbolId, last: SymbolId) -> Outcome {
    let mut remembered = fixture.method(
        class,
        "remembered",
        vec![],
        vec![port(
            "value",
            Literal::Float(visual::graph::Float::default()),
        )],
    )?;
    let ret = fixture.returns(&mut remembered)?;
    let out = fixture.port_of(remembered.id, false, 0)?;
    let mut w = Wire {
        graph: remembered.graph,
        fixture,
    };
    let get = w.node(Kind::Get(last))?;
    w.link((get, Pin::Value), (ret, out))?;
    w.then(remembered.entry, ret)?;
    let watcher = fixture.method(class, "listen", vec![], vec![])?;
    let amount = fixture.port_of_signal(hit, 0)?;
    let seen = fixture.literal_in(watcher.graph, Literal::Text("hit seen".into()))?;
    let late = fixture.literal_in(watcher.graph, Literal::Text("after the wait".into()))?;
    let pause = fixture.literal_in(
        watcher.graph,
        Literal::Float(visual::graph::Float::new(0.05).ok_or("not finite")?),
    )?;
    let mut w = Wire {
        graph: watcher.graph,
        fixture,
    };
    let handler = w.node(Kind::Handler(hit))?;
    let (first, wait, second, set) = (
        w.node(Kind::Print)?,
        w.node(Kind::Delay)?,
        w.node(Kind::Print)?,
        w.node(Kind::Set(last))?,
    );
    w.link((seen, Pin::Value), (first, Pin::Message))?;
    w.then(handler, first)?;
    w.link((pause, Pin::Value), (wait, Pin::Seconds))?;
    w.then(first, wait)?;
    w.link((wait, Pin::Completed), (second, Pin::Enter))?;
    w.link((late, Pin::Value), (second, Pin::Message))?;
    w.then(second, set)?;
    w.link((handler, amount), (set, Pin::Value))
}

/// An actor with health that hurts, announces it, and is hurt from outside.
fn actor(fixture: &mut Fixture) -> Outcome {
    let float = |name: &str| port(name, Literal::Float(visual::graph::Float::default()));
    let class = fixture.class("Actor")?;
    let health = fixture.member(
        class,
        "health",
        DataType::Float,
        Literal::Float(visual::graph::Float::new(10.0).ok_or("not finite")?),
    )?;
    let hit = fixture.signal(class, "hit", vec![float("amount")])?;
    let last = fixture.member(
        class,
        "last",
        DataType::Float,
        Literal::Float(visual::graph::Float::new(-1.0).ok_or("not finite")?),
    )?;
    let mut hurt = fixture.method(class, "hurt", vec![float("amount")], vec![float("left")])?;
    let ret = fixture.returns(&mut hurt)?;
    let (amount, left) = (
        fixture.port_of(hurt.id, true, 0)?,
        fixture.port_of(hurt.id, false, 0)?,
    );
    let argument = fixture.port_of_signal(hit, 0)?;
    let mut w = Wire {
        graph: hurt.graph,
        fixture,
    };
    let (get, set, subtract, emit) = (
        w.node(Kind::Get(health))?,
        w.node(Kind::Set(health))?,
        w.node(Kind::Subtract)?,
        w.node(Kind::Emit(hit))?,
    );
    let after = w.node(Kind::Get(health))?;
    w.link((get, Pin::Value), (subtract, Pin::Left))?;
    w.link((hurt.entry, amount), (subtract, Pin::Right))?;
    w.link((subtract, Pin::Result), (set, Pin::Value))?;
    w.then(hurt.entry, set)?;
    w.link((hurt.entry, amount), (emit, argument))?;
    w.then(set, emit)?;
    w.then(emit, ret)?;
    w.link((after, Pin::Value), (ret, left))?;
    listener(fixture, class, hit, last)?;
    stages(fixture, class)?;
    reread(fixture, class)?;
    let mut strike = fixture.function(
        "strike",
        vec![port("target", Literal::Null(class)), float("amount")],
        vec![float("left")],
    )?;
    let ret = fixture.returns(&mut strike)?;
    let (target, amount, left) = (
        fixture.port_of(strike.id, true, 0)?,
        fixture.port_of(strike.id, true, 1)?,
        fixture.port_of(strike.id, false, 0)?,
    );
    let (enter, input, output) = (
        Pin::Enter,
        fixture.port_of(hurt.id, true, 0)?,
        fixture.port_of(hurt.id, false, 0)?,
    );
    let mut w = Wire {
        graph: strike.graph,
        fixture,
    };
    let call = w.node(Kind::Call(hurt.id))?;
    w.link((strike.entry, target), (call, Pin::Target))?;
    w.link((strike.entry, amount), (call, input))?;
    w.link((call, output), (ret, left))?;
    w.link((strike.entry, Pin::Next), (call, enter))?;
    w.then(call, ret)
}

/// A function that calls itself without end: the depth limit stops it.
fn forever(fixture: &mut Fixture) -> Outcome {
    let mut f = fixture.function("forever", vec![int("n")], vec![int("never")])?;
    let ret = fixture.returns(&mut f)?;
    let (n, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let call = w.node(Kind::Call(f.id))?;
    w.link((f.entry, n), (call, n))?;
    w.link((call, out), (ret, out))?;
    w.then(f.entry, call)?;
    w.then(call, ret)
}

/// A function that calls itself and keeps a few kilobytes of locals alive in
/// every activation, so the native stack runs out long before the depth limit.
/// Each local is read after the call, so none of them can be dropped.
fn heavy(fixture: &mut Fixture) -> Outcome {
    let mut f = fixture.function("heavy", vec![int("n")], vec![int("never")])?;
    let mut held = Vec::new();
    for index in 0..400 {
        held.push(fixture.variable(
            f.id,
            &["bulk", &index.to_string()].concat(),
            DataType::Text,
        )?);
    }
    let ret = fixture.returns(&mut f)?;
    let (n, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let call = w.node(Kind::Call(f.id))?;
    w.link((f.entry, n), (call, n))?;
    w.link((call, out), (ret, out))?;
    w.then(f.entry, call)?;
    let mut last = call;
    for variable in held {
        let (get, print) = (w.node(Kind::Get(variable))?, w.node(Kind::Print)?);
        w.link((get, Pin::Value), (print, Pin::Message))?;
        w.then(last, print)?;
        last = print;
    }
    w.then(last, ret)
}

/// `(a + b) * (a - b)`: three checked operations and no control flow, the
/// workload that generated code is measured against handwritten Rust on.
fn poly(fixture: &mut Fixture) -> Outcome {
    let mut f = fixture.function("poly", vec![int("a"), int("b")], vec![int("r")])?;
    let ret = fixture.returns(&mut f)?;
    let (a, b) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, true, 1)?,
    );
    let out = fixture.port_of(f.id, false, 0)?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let (sum, gap, product) = (
        w.node(Kind::AddInteger)?,
        w.node(Kind::SubtractInteger)?,
        w.node(Kind::MultiplyInteger)?,
    );
    w.link((f.entry, a), (sum, Pin::Left))?;
    w.link((f.entry, b), (sum, Pin::Right))?;
    w.link((f.entry, a), (gap, Pin::Left))?;
    w.link((f.entry, b), (gap, Pin::Right))?;
    w.link((sum, Pin::Result), (product, Pin::Left))?;
    w.link((gap, Pin::Result), (product, Pin::Right))?;
    w.link((product, Pin::Result), (ret, out))?;
    w.then(f.entry, ret)
}

/// The document every behaviour test compiles. Declaring it takes many
/// seconds, so it is declared once in a test process and reopened from there.
pub fn document() -> Made<Authoring> {
    static SAVED: OnceLock<Result<DocumentData, String>> = OnceLock::new();
    let saved = SAVED.get_or_init(|| declared().map_err(|error| error.to_string()));
    let saved = saved.as_ref().map_err(Clone::clone)?;
    Ok(Authoring::restore(saved).map_err(|_| "the corpus did not reopen")?)
}

fn declared() -> Made<DocumentData> {
    let mut fixture = Fixture::new(7)?;
    let add = add_function(&mut fixture)?;
    named("twice", twice(&mut fixture, &add))?;
    named("fill", fill(&mut fixture))?;
    named("lookup", lookup(&mut fixture))?;
    named("descend", descend(&mut fixture, &add))?;
    named("choose", choose(&mut fixture))?;
    named("pick", pick(&mut fixture))?;
    named("sum_to_five", sum_to_five(&mut fixture))?;
    named("sum_to_million", sum_to_million(&mut fixture))?;
    named("overflow", overflow(&mut fixture))?;
    named("poly", poly(&mut fixture))?;
    named("scale", scale(&mut fixture))?;
    named("collect", collect(&mut fixture))?;
    named("say", say(&mut fixture))?;
    named("forever", forever(&mut fixture))?;
    named("heavy", heavy(&mut fixture))?;
    named("type", quoted(&mut fixture, "type"))?;
    named("Loud", quoted(&mut fixture, "Loud"))?;
    named("actor", actor(&mut fixture))?;
    numeric::add_to(&mut fixture)?;
    gate::add_to(&mut fixture)?;
    reuse::add_to(&mut fixture)?;
    frames::add_to(&mut fixture)?;
    captures::add_to(&mut fixture)?;
    let saved = fixture.authoring.snapshot();
    Ok(saved.map_err(|_| "the corpus did not save")?)
}

/// `pulse` announces `tick`; a handler of `tick` prints A, waits for no time (an unwired `Seconds` is zero),
/// prints B, waits for no time and prints C. A wait of no time still ends at
/// the next processing step, so B and C never share one with A or each other.
fn stages(fixture: &mut Fixture, class: SymbolId) -> Outcome {
    let tick = fixture.signal(class, "tick", vec![])?;
    let mut pulse = fixture.method(class, "pulse", vec![], vec![])?;
    let ret = fixture.returns(&mut pulse)?;
    let mut w = Wire {
        graph: pulse.graph,
        fixture,
    };
    let emit = w.node(Kind::Emit(tick))?;
    w.then(pulse.entry, emit)?;
    w.then(emit, ret)?;
    let stager = fixture.method(class, "stage", vec![], vec![])?;
    let mut texts = Vec::new();
    for text in ["stage A", "stage B", "stage C"] {
        texts.push(fixture.literal_in(stager.graph, Literal::Text(text.into()))?);
    }
    let mut w = Wire {
        graph: stager.graph,
        fixture,
    };
    let handler = w.node(Kind::Handler(tick))?;
    let (a, b, c) = (
        w.node(Kind::Print)?,
        w.node(Kind::Print)?,
        w.node(Kind::Print)?,
    );
    let (first, second) = (w.node(Kind::Delay)?, w.node(Kind::Delay)?);
    for (print, text) in [a, b, c].into_iter().zip(texts) {
        w.link((text, Pin::Value), (print, Pin::Message))?;
    }
    w.then(handler, a)?;
    w.then(a, first)?;
    w.link((first, Pin::Completed), (b, Pin::Enter))?;
    w.then(b, second)?;
    w.link((second, Pin::Completed), (c, Pin::Enter))
}

/// `descend(n)` calls itself with `n - 1` until `n` is zero and then calls
/// `add`, a function that starts no activation of its own. The call of `add`
/// counts against the depth limit as the call of any other function does.
fn descend(fixture: &mut Fixture, add: &Function) -> Outcome {
    let mut f = fixture.function("descend", vec![int("n")], vec![int("total")])?;
    let held = fixture.variable(f.id, "held", DataType::Integer)?;
    let ret = fixture.returns(&mut f)?;
    let (n, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let (left, right, sum) = (
        fixture.port_of(add.id, true, 0)?,
        fixture.port_of(add.id, true, 1)?,
        fixture.port_of(add.id, false, 0)?,
    );
    let zero = Literal::Set {
        of: Key::Integer,
        items: Box::from([Literal::Integer(0)]),
    };
    let stop = fixture.literal_in(f.graph, zero)?;
    let one = fixture.literal_in(f.graph, Literal::Integer(1))?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let contains = w.node(Kind::Collection(
        Operation::Contains,
        DataType::Set(Key::Integer),
    ))?;
    let branch = w.node(Kind::Branch)?;
    let (base, step, less) = (
        w.node(Kind::Call(add.id))?,
        w.node(Kind::Call(f.id))?,
        w.node(Kind::SubtractInteger)?,
    );
    let (keep_base, keep_step, read) = (
        w.node(Kind::Set(held))?,
        w.node(Kind::Set(held))?,
        w.node(Kind::Get(held))?,
    );
    w.link((stop, Pin::Value), (contains, Pin::Value))?;
    w.link((f.entry, n), (contains, Pin::Item))?;
    w.link((contains, Pin::Result), (branch, Pin::Condition))?;
    w.then(f.entry, branch)?;
    w.link((branch, Pin::True), (base, Pin::Enter))?;
    w.link((f.entry, n), (base, left))?;
    w.link((one, Pin::Value), (base, right))?;
    w.link((base, sum), (keep_base, Pin::Value))?;
    w.then(base, keep_base)?;
    w.then(keep_base, ret)?;
    w.link((f.entry, n), (less, Pin::Left))?;
    w.link((one, Pin::Value), (less, Pin::Right))?;
    w.link((branch, Pin::False), (step, Pin::Enter))?;
    w.link((less, Pin::Result), (step, n))?;
    w.link((step, out), (keep_step, Pin::Value))?;
    w.then(step, keep_step)?;
    w.then(keep_step, ret)?;
    w.link((read, Pin::Value), (ret, out))
}

/// Reads the element at `index` of a list variable and hands back both
/// outputs of the one node that does it: the element and whether it exists.
fn lookup(fixture: &mut Fixture) -> Outcome {
    let found = port("found", Literal::Boolean(false));
    let mut f = fixture.function("lookup", vec![int("index")], vec![int("item"), found])?;
    let list = fixture.variable(f.id, "items", DataType::List(Element::Integer))?;
    let ret = fixture.returns(&mut f)?;
    let (index, item, exists) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, false, 0)?,
        fixture.port_of(f.id, false, 1)?,
    );
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let (get, at) = (
        w.node(Kind::Get(list))?,
        w.node(Kind::Collection(
            Operation::Get,
            DataType::List(Element::Integer),
        ))?,
    );
    w.link((get, Pin::Value), (at, Pin::Value))?;
    w.link((f.entry, index), (at, Pin::Index))?;
    w.link((at, Pin::Item), (ret, item))?;
    w.link((at, Pin::Found), (ret, exists))?;
    w.then(f.entry, ret)
}

/// `fill(n)` appends the numbers `0..n` to a list variable one at a time
/// (read the list, append, write it back) and returns how long it is: the
/// workload that shows what growing a collection costs.
fn fill(fixture: &mut Fixture) -> Outcome {
    let mut f = fixture.function("fill", vec![int("n")], vec![int("length")])?;
    let ty = DataType::List(Element::Integer);
    let (items, counter) = (
        fixture.variable(f.id, "items", ty)?,
        fixture.variable(f.id, "counter", DataType::Integer)?,
    );
    let ret = fixture.returns(&mut f)?;
    let (n, out) = (
        fixture.port_of(f.id, true, 0)?,
        fixture.port_of(f.id, false, 0)?,
    );
    let one = fixture.literal_in(f.graph, Literal::Integer(1))?;
    let done = Literal::Set {
        of: Key::Integer,
        items: Box::from([Literal::Integer(0)]),
    };
    let zero = fixture.literal_in(f.graph, done)?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let (get_items, get_counter, get_counter_again) = (
        w.node(Kind::Get(items))?,
        w.node(Kind::Get(counter))?,
        w.node(Kind::Get(counter))?,
    );
    let (append, set_items, set_counter, add) = (
        w.node(Kind::Collection(Operation::Append, ty))?,
        w.node(Kind::Set(items))?,
        w.node(Kind::Set(counter))?,
        w.node(Kind::AddInteger)?,
    );
    let stop = w.node(Kind::Collection(
        Operation::Contains,
        DataType::Set(Key::Integer),
    ))?;
    let (more, branch) = (w.node(Kind::SubtractInteger)?, w.node(Kind::Branch)?);
    let (length, read) = (
        w.node(Kind::Collection(Operation::Length, ty))?,
        w.node(Kind::Get(items))?,
    );
    // It is over when `n - counter` is zero: Contains over {0} asks it.
    w.link((f.entry, n), (more, Pin::Left))?;
    w.link((get_counter_again, Pin::Value), (more, Pin::Right))?;
    w.link((zero, Pin::Value), (stop, Pin::Value))?;
    w.link((more, Pin::Result), (stop, Pin::Item))?;
    w.link((stop, Pin::Result), (branch, Pin::Condition))?;
    w.then(f.entry, branch)?;
    w.link((branch, Pin::True), (ret, Pin::Enter))?;
    w.link((branch, Pin::False), (set_items, Pin::Enter))?;
    w.link((get_items, Pin::Value), (append, Pin::Value))?;
    w.link((get_counter, Pin::Value), (append, Pin::Item))?;
    w.link((append, Pin::Result), (set_items, Pin::Value))?;
    w.then(set_items, set_counter)?;
    w.link((get_counter, Pin::Value), (add, Pin::Left))?;
    w.link((one, Pin::Value), (add, Pin::Right))?;
    w.link((add, Pin::Result), (set_counter, Pin::Value))?;
    w.link((set_counter, Pin::Next), (branch, Pin::Enter))?;
    w.link((read, Pin::Value), (length, Pin::Value))?;
    w.link((length, Pin::Result), (ret, out))
}

/// A pure result read before a write and again after it:
/// `before = read_life(); set_life(7); return before * 100 + (read_life() + read_life())`.
fn reread(fixture: &mut Fixture, class: SymbolId) -> Outcome {
    let life = fixture.member(class, "life", DataType::Integer, Literal::Integer(10))?;
    let mut read = fixture.method(class, "read_life", vec![], vec![int("found")])?;
    let ret = fixture.returns(&mut read)?;
    let out = fixture.port_of(read.id, false, 0)?;
    let get = fixture.place_in(read.graph, Kind::Get(life))?;
    fixture.connect_in(read.graph, (get, Pin::Value), (ret, out))?;
    fixture.connect_in(read.graph, (read.entry, Pin::Next), (ret, Pin::Enter))?;
    fixture.commit(&Refactor::SetPurity {
        id: read.id,
        purity: Purity::Pure,
    })?;
    let set_life = fixture.method(class, "set_life", vec![int("wanted")], vec![])?;
    let value = fixture.port_of(set_life.id, true, 0)?;
    let set = fixture.place_in(set_life.graph, Kind::Set(life))?;
    fixture.connect_in(set_life.graph, (set_life.entry, value), (set, Pin::Value))?;
    fixture.connect_in(
        set_life.graph,
        (set_life.entry, Pin::Next),
        (set, Pin::Enter),
    )?;

    let mut f = fixture.method(class, "reread", vec![], vec![int("out")])?;
    let ret = fixture.returns(&mut f)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let before = fixture.variable(f.id, "before", DataType::Integer)?;
    let result = fixture.port_of(read.id, false, 0)?;
    let argument = fixture.port_of(set_life.id, true, 0)?;
    let mut w = Wire {
        graph: f.graph,
        fixture,
    };
    let (first, keep, write, kept) = (
        w.node(Kind::Call(read.id))?,
        w.node(Kind::Set(before))?,
        w.node(Kind::Call(set_life.id))?,
        w.node(Kind::Get(before))?,
    );
    let seven = w.fixture.literal_in(f.graph, Literal::Integer(7))?;
    let hundred = w.fixture.literal_in(f.graph, Literal::Integer(100))?;
    let (multiply, twice, sum) = (
        w.node(Kind::MultiplyInteger)?,
        w.node(Kind::AddInteger)?,
        w.node(Kind::AddInteger)?,
    );
    w.link((first, result), (keep, Pin::Value))?;
    w.link((seven, Pin::Value), (write, argument))?;
    w.link((kept, Pin::Value), (multiply, Pin::Left))?;
    w.link((hundred, Pin::Value), (multiply, Pin::Right))?;
    w.link((first, result), (twice, Pin::Left))?;
    w.link((first, result), (twice, Pin::Right))?;
    w.link((multiply, Pin::Result), (sum, Pin::Left))?;
    w.link((twice, Pin::Result), (sum, Pin::Right))?;
    w.link((sum, Pin::Result), (ret, out))?;
    w.then(f.entry, keep)?;
    w.then(keep, write)?;
    w.then(write, ret)
}
