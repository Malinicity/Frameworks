//! The graph of the root of the scene: it activates the ability through the
//! component and reads what the component then says.

use crate::slash::PRESSED;
use crate::slash::{
    BLOW, BRACED, CANCELLED, COUNTED, ENDED, GRANTED, LEVELLED, READ, REMOVED, ROWED, STRUCK,
    TAPPED, UNBRACED,
};
use crate::support::{Fixture, Made, Outcome};
use crate::tables::seconds;
use visual::authoring::{Inherited, Refactor};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{
    Builtin, DataType, Element, Kind, Literal, NodeId, Operation, Parts, Pin, Relation, Service,
    SymbolId, ValueType,
};
use visual::semantic::Shape;

type Value = (NodeId, Pin);

const COMPONENT: &str = "AbilitySystemComponent";

pub const SAID: &[&str] = &[
    "START",
    STRUCK,
    "paid and struck",
    "time left read",
    "typed lists written",
    BLOW,
    // Loading ends the run that was there, as for any ability, and goes on
    // with the saved one.
    CANCELLED,
    "restored",
    BLOW,
    "two blows landed",
    COUNTED,
    ENDED,
    "answered and ended",
    "cooling down",
    STRUCK,
    CANCELLED,
    "nothing waits after a cancel",
    TAPPED,
    ROWED,
    TAPPED,
    ROWED,
    GRANTED,
    PRESSED,
    BRACED,
    UNBRACED,
    READ,
    LEVELLED,
    REMOVED,
    "DONE",
];

#[derive(Clone, Copy)]
enum Arg {
    Name(&'static str),
    Number(f64),
    Count(i64),
    Held(Value),
}

/// The body being written and where it goes on from.
struct Author<'c> {
    fixture: Fixture,
    catalog: &'c Catalog,
    graph: GraphId,
    last: Value,
}

impl Author<'_> {
    fn class(&mut self, name: &str) -> Made<SymbolId> {
        if let Some(held) = self.fixture.authoring.symbols().native_named(name) {
            return Ok(held.id);
        }
        let offer = self.catalog.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    /// The data pins of `node` past its target: those it gives, or takes.
    fn data(&self, node: NodeId, gives: bool) -> Made<Vec<Value>> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let pins = if gives { held.outputs() } else { held.inputs() };
        let data = pins
            .iter()
            .filter(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok(data.map(|spec| (node, spec.pin)).collect())
    }

    fn wire(&mut self, from: Value, to: Value) -> Outcome {
        self.fixture.connect_in(self.graph, from, to)
    }

    fn literal(&mut self, value: Literal) -> Made<Value> {
        Ok((self.fixture.literal_in(self.graph, value)?, Pin::Value))
    }

    fn then(&mut self, node: NodeId) -> Outcome {
        self.wire(self.last, (node, Pin::Enter))?;
        self.last = (node, Pin::Next);
        Ok(())
    }

    fn says(&mut self, words: &str) -> Outcome {
        let words = self.literal(Literal::Text(words.into()))?;
        let print = self.fixture.place_in(self.graph, Kind::Print)?;
        self.wire(words, (print, Pin::Message))?;
        self.then(print)
    }

    /// Go on only by `way` of a branch on `said`.
    fn only(&mut self, said: Value, way: Pin) -> Outcome {
        let branch = self.fixture.place_in(self.graph, Kind::Branch)?;
        self.wire(said, (branch, Pin::Condition))?;
        self.wire(self.last, (branch, Pin::Enter))?;
        self.last = (branch, way);
        Ok(())
    }

    fn wait(&mut self, duration: f64) -> Outcome {
        let delay = self.fixture.place_in(self.graph, Kind::Delay)?;
        let duration = self.literal(seconds(duration))?;
        self.wire(duration, (delay, Pin::Seconds))?;
        self.wire(self.last, (delay, Pin::Enter))?;
        self.last = (delay, Pin::Completed);
        Ok(())
    }

    fn find(&mut self, class: &str, path: &str) -> Made<Value> {
        let of = self.class(class)?;
        let find = Kind::Service(Service::Find, Some(of));
        let find = self.fixture.place_in(self.graph, find)?;
        let path = Literal::Builtin(Builtin::NodePath, Parts::Text(path.into()));
        let path = self.literal(path)?;
        let into = *self.data(find, false)?.first().ok_or("no path")?;
        self.wire(path, into)?;
        self.then(find)?;
        Ok(*self.data(find, true)?.first().ok_or("no node")?)
    }

    /// The declaration of a member of a class, taken the first time.
    fn member(&mut self, class: &str, name: &str, sort: fn(&Form) -> bool) -> Made<SymbolId> {
        self.class(class)?;
        let named = self.fixture.authoring.symbols().native_named(class);
        let held = named.and_then(|held| held.members.iter().find(|m| *m.name == *name));
        if let Some(held) = held {
            return Ok(held.id);
        }
        let catalog = self.catalog;
        let (owner, member) = catalog.member(class, name, sort).ok_or("no member")?;
        let offer = catalog.offer(owner, member).ok_or("no offer")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    /// Call `name` of the component on `target`: what it returns.
    fn call(&mut self, name: &str, target: Value, args: &[Arg]) -> Made<Value> {
        let id = self.member(COMPONENT, name, |form| matches!(form, Form::Method { .. }))?;
        let symbols = self.fixture.authoring.symbols();
        let (_, member) = symbols.native_member(id).ok_or("not kept")?;
        let Shape::Function { inputs, .. } = &member.shape else {
            return Err("not a function".into());
        };
        let inputs: Vec<Pin> = inputs.iter().map(|held| Pin::Port(held.port.id)).collect();
        let node = self.fixture.place_in(self.graph, Kind::Call(id))?;
        self.wire(target, (node, Pin::Target))?;
        for (pin, arg) in inputs.into_iter().zip(args) {
            let value = match arg {
                Arg::Name(name) => {
                    let name = Parts::Text((*name).into());
                    self.literal(Literal::Builtin(Builtin::StringName, name))?
                }
                Arg::Number(number) => self.literal(seconds(*number))?,
                Arg::Count(count) => self.literal(Literal::Integer(*count))?,
                Arg::Held(value) => *value,
            };
            self.wire(value, (node, pin))?;
        }
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        if held.inputs().iter().any(|spec| spec.pin == Pin::Enter) {
            self.then(node)?;
        }
        // A method that returns nothing has no value to give.
        match self.data(node, true)?.first() {
            Some(result) => Ok(*result),
            None => Ok((node, Pin::Next)),
        }
    }

    fn does(&mut self, hero: Value, name: &str, args: &[Arg], answer: bool) -> Outcome {
        let said = self.call(name, hero, args)?;
        self.only(said, if answer { Pin::True } else { Pin::False })
    }

    fn reads(&mut self, hero: Value, attribute: &'static str, value: f64) -> Outcome {
        let said = self.call("get_attribute", hero, &[Arg::Name(attribute)])?;
        let wanted = self.literal(seconds(value))?;
        self.equals(DataType::Float, said, wanted)
    }

    fn equals(&mut self, ty: DataType, said: Value, wanted: Value) -> Outcome {
        let equal = Kind::Relate(Relation::Equal, ty);
        let equal = self.fixture.place_in(self.graph, equal)?;
        for (from, to) in [said, wanted].into_iter().zip(self.data(equal, false)?) {
            self.wire(from, to)?;
        }
        let said = *self.data(equal, true)?.first().ok_or("no answer")?;
        self.only(said, Pin::True)
    }

    /// How long a tag or an effect still has, asked in the frame that applied it.
    fn times(&mut self, hero: Value) -> Outcome {
        let cooling = [Arg::Name("Cooldown.Slash")];
        let left = self.call("tag_time_remaining", hero, &cooling)?;
        let wanted = self.literal(seconds(2.0))?;
        self.equals(DataType::Float, left, wanted)?;
        // An instant effect is not active once applied.
        let left = self.call("effect_time_remaining", hero, &[Arg::Name("Hurt")])?;
        let wanted = self.literal(seconds(0.0))?;
        self.equals(DataType::Float, left, wanted)?;
        self.says("time left read")
    }

    /// The node that reads or writes a property of `class` on `target`.
    fn property(&mut self, of: [&str; 2], target: Value, write: bool) -> Made<NodeId> {
        let [class, name] = of;
        let id = self.member(class, name, |form| matches!(form, Form::Property { .. }))?;
        let kind = if write { Kind::Set(id) } else { Kind::Get(id) };
        let node = self.fixture.place_in(self.graph, kind)?;
        self.wire(target, (node, Pin::Target))?;
        Ok(node)
    }

    fn read(&mut self, of: [&str; 2], target: Value) -> Made<Value> {
        let node = self.property(of, target, false)?;
        Ok(*self.data(node, true)?.first().ok_or("no value")?)
    }

    fn write(&mut self, of: [&str; 2], target: Value, value: Value) -> Outcome {
        let node = self.property(of, target, true)?;
        let into = *self.data(node, false)?.first().ok_or("no input")?;
        self.wire(value, into)?;
        self.then(node)
    }

    fn holds_one(&mut self, list: Value, of: Element) -> Outcome {
        let length = Kind::Collection(Operation::Length, DataType::List(of));
        let length = self.fixture.place_in(self.graph, length)?;
        let into = *self.data(length, false)?.first().ok_or("no input")?;
        self.wire(list, into)?;
        let count = *self.data(length, true)?.first().ok_or("no length")?;
        let one = self.literal(Literal::Integer(1))?;
        self.equals(DataType::Integer, count, one)
    }

    /// Typed lists of the runtime, of texts and of resources, written by their
    /// names: the engine takes them only typed.
    fn writes_typed(&mut self, hero: Value) -> Outcome {
        let sets = [COMPONENT, "attribute_sets"];
        let spare = self.find(COMPONENT, "Spare/AbilitySystemComponent")?;
        let held = self.read(sets, hero)?;
        self.write(sets, spare, held)?;
        let held = self.read(sets, spare)?;
        self.holds_one(held, Element::Text)?;
        let cue = self.find("CueNotify", "Cue")?;
        let burst = self.read(["CueNotify", "burst"], cue)?;
        let sounds = ["CueEffectSet", "sounds"];
        let held = self.read(sounds, burst)?;
        self.write(sounds, burst, held)?;
        let held = self.read(sounds, burst)?;
        let stream = self.class("AudioStream")?;
        self.holds_one(held, Element::Object(stream))?;
        self.says("typed lists written")
    }

    fn body(&mut self) -> Outcome {
        self.says("START")?;
        let hero = self.find(COMPONENT, "Hero/AbilitySystemComponent")?;
        let slash = [Arg::Name("Slash")];
        self.does(hero, "grant_ability", &slash, true)?;
        self.does(hero, "try_activate_ability", &slash, true)?;
        self.reads(hero, "Mana", 40.0)?;
        self.reads(hero, "Health", 90.0)?;
        self.says("paid and struck")?;
        self.times(hero)?;
        self.writes_typed(hero)?;
        self.wait(0.3)?;
        self.reads(hero, "Health", 80.0)?;
        let record = self.call("save_state", hero, &[])?;
        self.does(hero, "load_state", &[Arg::Held(record)], true)?;
        self.says("restored")?;
        self.wait(0.3)?;
        self.reads(hero, "Health", 70.0)?;
        self.says("two blows landed")?;
        let strike = [Arg::Name("Event.Strike"), Arg::Number(1.0)];
        self.call("send_gameplay_event", hero, &strike)?;
        self.reads(hero, "Health", 60.0)?;
        self.says("answered and ended")?;
        self.does(hero, "try_activate_ability", &slash, false)?;
        self.says("cooling down")?;
        self.wait(2.0)?;
        self.does(hero, "try_activate_ability", &slash, true)?;
        self.call("cancel_all_abilities", hero, &[])?;
        self.wait(0.6)?;
        self.reads(hero, "Health", 50.0)?;
        self.reads(hero, "Mana", 30.0)?;
        self.says("nothing waits after a cancel")?;
        self.short(hero)?;
        self.guards(hero)?;
        self.says("DONE")
    }

    /// An ability that waits for nothing ends as it returns, so it starts again.
    fn short(&mut self, hero: Value) -> Outcome {
        let tap = [Arg::Name("Tap")];
        self.does(hero, "grant_ability", &tap, true)?;
        self.does(hero, "try_activate_ability", &tap, true)?;
        self.does(hero, "try_activate_ability", &tap, true)
    }

    fn guards(&mut self, hero: Value) -> Outcome {
        let guard = [Arg::Name("Guard")];
        let grant = self.call("grant_ability_ref", hero, &guard)?;
        // The grant listens to the input it is bound to.
        let shared = self.literal(Literal::Boolean(false))?;
        let bound = [Arg::Held(grant), Arg::Count(3), Arg::Held(shared)];
        self.does(hero, "bind_grant_input", &bound, true)?;
        self.does(hero, "try_activate_grant", &[Arg::Held(grant)], true)?;
        self.does(hero, "press_input", &[Arg::Count(3)], true)?;
        self.does(hero, "release_input", &[Arg::Count(3)], true)?;
        self.wait(0.4)?;
        let braced = [Arg::Name("State.Braced")];
        self.does(hero, "add_loose_tag", &braced, true)?;
        self.wait(0.3)?;
        self.does(hero, "remove_loose_tag", &braced, true)?;
        self.does(hero, "confirm_input", &[], true)?;
        let hurt = [Arg::Name("Hurt"), Arg::Number(1.0)];
        self.does(hero, "apply_effect", &hurt, true)?;
        self.wait(0.3)?;
        self.does(hero, "remove_ability", &guard, true)
    }
}

pub fn driver(mut fixture: Fixture, catalog: &Catalog) -> Made<Fixture> {
    let class = fixture.class("Driver")?;
    let offer = catalog.offer_class("Node").ok_or("no class")?;
    fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let found = catalog.member("Node", "_ready", |form| matches!(form, Form::Method { .. }));
    let (owner, member) = found.ok_or("no _ready")?;
    let offer = catalog.offer(owner, member).ok_or("no offer")?;
    let inherited = Inherited::Offered(Box::new(offer));
    let made = fixture.commit(&Refactor::Override { class, inherited })?;
    let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let mut nodes = session.graph().nodes();
    let entry = nodes.find(|node| node.kind() == Kind::Entry(id));
    let entry = entry.ok_or("no entry")?.id();
    drop(nodes);
    // `_ready` may not wait, so it emits a signal and its handler does the work.
    let go = fixture.signal(class, "go", Vec::new())?;
    let emit = fixture.place_in(graph, Kind::Emit(go))?;
    fixture.connect_in(graph, (entry, Pin::Next), (emit, Pin::Enter))?;
    let handler = fixture.place_in(graph, Kind::Handler(go))?;
    let mut author = Author {
        fixture,
        catalog,
        graph,
        last: (handler, Pin::Next),
    };
    author.body()?;
    Ok(author.fixture)
}
