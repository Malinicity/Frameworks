//! The graph of the root of the scene, written node by node: it applies the
//! effects and reads what the component then says.

use crate::support::{Fixture, Made, Outcome};
use crate::tables::seconds;
use visual::authoring::{Inherited, Refactor};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{
    Builtin, DataType, Kind, Literal, NodeId, Parts, Pin, Relation, Service, SymbolId, ValueType,
};
use visual::semantic::Shape;

pub type Value = (NodeId, Pin);

pub const COMPONENT: &str = "AbilitySystemComponent";

#[derive(Clone, Copy)]
pub enum Arg {
    Name(&'static str),
    Number(f64),
    Count(i64),
    /// What another node gave.
    #[allow(
        dead_code,
        reason = "given by the test of the functions the tables name"
    )]
    Node(Value),
}

/// The body being written and where it goes on from.
pub struct Author<'c> {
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

    pub fn says(&mut self, words: &str) -> Outcome {
        let words = self.literal(Literal::Text(words.into()))?;
        let print = self.fixture.place_in(self.graph, Kind::Print)?;
        self.wire(words, (print, Pin::Message))?;
        self.then(print)
    }

    /// Go on only by `way` of a branch on `said`.
    pub fn only(&mut self, said: Value, way: Pin) -> Outcome {
        let branch = self.fixture.place_in(self.graph, Kind::Branch)?;
        self.wire(said, (branch, Pin::Condition))?;
        self.wire(self.last, (branch, Pin::Enter))?;
        self.last = (branch, way);
        Ok(())
    }

    pub fn wait(&mut self, duration: f64) -> Outcome {
        let delay = self.fixture.place_in(self.graph, Kind::Delay)?;
        let duration = self.literal(seconds(duration))?;
        self.wire(duration, (delay, Pin::Seconds))?;
        self.wire(self.last, (delay, Pin::Enter))?;
        self.last = (delay, Pin::Completed);
        Ok(())
    }

    pub fn find(&mut self, class: &str, path: &str) -> Made<Value> {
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

    /// Call `class.name` on `target`: what it returns.
    pub fn call(
        &mut self,
        (class, name): (&str, &str),
        target: Value,
        args: &[Arg],
    ) -> Made<Value> {
        self.class(class)?;
        let catalog = self.catalog;
        let found = catalog.member(class, name, |form| matches!(form, Form::Method { .. }));
        let (owner, member) = found.ok_or("no method")?;
        let offer = catalog.offer(owner, member).ok_or("no offer")?;
        let named = self.fixture.authoring.symbols().native_named(class);
        let held = named.and_then(|held| held.members.iter().find(|m| *m.name == *name));
        let id = match held {
            Some(held) => held.id,
            None => self.fixture.declare(&Refactor::Take(Box::new(offer)))?,
        };
        let symbols = self.fixture.authoring.symbols();
        let (_, member) = symbols.native_member(id).ok_or("not kept")?;
        let Shape::Function { inputs, .. } = &member.shape else {
            return Err("not a function".into());
        };
        let inputs: Vec<Pin> = inputs.iter().map(|held| Pin::Port(held.port.id)).collect();
        let node = self.fixture.place_in(self.graph, Kind::Call(id))?;
        self.wire(target, (node, Pin::Target))?;
        for (pin, arg) in inputs.into_iter().zip(args) {
            let literal = match arg {
                Arg::Name(name) => {
                    Literal::Builtin(Builtin::StringName, Parts::Text((*name).into()))
                }
                Arg::Number(number) => seconds(*number),
                Arg::Count(count) => Literal::Integer(*count),
                Arg::Node(given) => {
                    self.wire(*given, (node, pin))?;
                    continue;
                }
            };
            let value = self.literal(literal)?;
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

    /// Stop unless `given` equals `wanted`.
    pub fn equals(&mut self, given: Value, wanted: Literal, of: DataType) -> Outcome {
        let equal = Kind::Relate(Relation::Equal, of);
        let equal = self.fixture.place_in(self.graph, equal)?;
        let wanted = self.literal(wanted)?;
        for (from, to) in [given, wanted].into_iter().zip(self.data(equal, false)?) {
            self.wire(from, to)?;
        }
        let said = *self.data(equal, true)?.first().ok_or("no answer")?;
        self.only(said, Pin::True)
    }

    pub fn apply(&mut self, hero: Value, effect: &'static str, taken: bool) -> Outcome {
        let args = [Arg::Name(effect), Arg::Number(1.0)];
        let said = self.call((COMPONENT, "apply_effect"), hero, &args)?;
        self.only(said, if taken { Pin::True } else { Pin::False })
    }

    pub fn holds(&mut self, hero: Value, asked: &str, name: &'static str, held: bool) -> Outcome {
        let said = self.call((COMPONENT, asked), hero, &[Arg::Name(name)])?;
        self.only(said, if held { Pin::True } else { Pin::False })
    }

    pub fn reads(&mut self, hero: Value, attribute: &'static str, value: f64) -> Outcome {
        let args = [Arg::Name(attribute)];
        let said = self.call((COMPONENT, "get_attribute"), hero, &args)?;
        self.equals(said, seconds(value), DataType::Float)
    }

    pub fn removes(&mut self, hero: Value, effect: &'static str) -> Outcome {
        self.call((COMPONENT, "remove_effect"), hero, &[Arg::Name(effect)])?;
        Ok(())
    }

    fn children(&mut self, node: Value, count: i64) -> Outcome {
        let said = self.call(("Node", "get_child_count"), node, &[])?;
        self.equals(said, Literal::Integer(count), DataType::Integer)
    }

    /// A root of the scene whose `_ready` runs `body`.
    pub fn driver_of<'c>(
        mut fixture: Fixture,
        catalog: &'c Catalog,
        body: impl FnOnce(&mut Author<'c>) -> Outcome,
    ) -> Made<Fixture> {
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
        body(&mut author)?;
        Ok(author.fixture)
    }

    pub fn body(&mut self) -> Outcome {
        self.says("START")?;
        let hero = self.find(COMPONENT, "Hero/AbilitySystemComponent")?;
        self.brings(hero)?;
        self.stacks(hero)?;
        self.refuses(hero)?;
        self.grants(hero)?;
        self.says("DONE")
    }

    /// `Timed` adds 2 to `Attack` for 30 s, unless whoever applies it brings
    /// other numbers: a graph first, then an ability graph.
    fn brings(&mut self, hero: Value) -> Outcome {
        let args = [
            Arg::Name("Timed"),
            Arg::Number(1.0),
            Arg::Name("Data.Duration"),
            Arg::Number(1.0),
            Arg::Name("Data.Amount"),
            Arg::Number(7.0),
        ];
        let said = self.call((COMPONENT, "apply_effect_with"), hero, &args)?;
        self.only(said, Pin::True)?;
        self.reads(hero, "Attack", 17.0)?;
        self.wait(2.0)?;
        self.holds(hero, "has_effect", "Timed", false)?;
        self.reads(hero, "Attack", 10.0)?;
        self.says("the values of a graph were applied")?;
        self.holds(hero, "grant_ability", "Hasten", true)?;
        self.holds(hero, "try_activate_ability", "Hasten", true)?;
        self.reads(hero, "Attack", 13.0)?;
        self.wait(2.0)?;
        self.holds(hero, "has_effect", "Timed", false)?;
        self.reads(hero, "Attack", 10.0)?;
        self.says("the values of an ability were applied")
    }

    fn stacks(&mut self, hero: Value) -> Outcome {
        for _ in 0..3 {
            self.apply(hero, "Rage", true)?;
        }
        self.reads(hero, "Attack", 40.0)?;
        self.says("stacked to the limit")?;
        self.apply(hero, "Rage", true)?;
        self.reads(hero, "Attack", 40.0)?;
        self.reads(hero, "Mana", 45.0)?;
        self.says("overflow applied its effect")?;
        // It lasts 3 s: applied again after 2 s it is still there 2 s later.
        self.wait(2.0)?;
        self.apply(hero, "Rage", true)?;
        self.wait(2.0)?;
        self.holds(hero, "has_effect", "Rage", true)?;
        self.says("refreshed on reapplication")?;
        self.wait(2.0)?;
        self.holds(hero, "has_effect", "Rage", false)?;
        self.reads(hero, "Attack", 10.0)?;
        self.says("expired")?;
        self.apply(hero, "Charge", true)?;
        self.apply(hero, "Charge", true)?;
        self.reads(hero, "Attack", 20.0)?;
        for left in [15.0, 10.0] {
            let one = [Arg::Count(1)];
            self.call((COMPONENT, "advance_turn"), hero, &one)?;
            self.reads(hero, "Attack", left)?;
        }
        self.says("one stack left per turn")?;
        self.apply(hero, "Flat", true)?;
        self.apply(hero, "Flat", true)?;
        self.reads(hero, "Attack", 11.0)?;
        self.says("count not factored")?;
        self.apply(hero, "Shield", true)?;
        self.apply(hero, "Shield", false)?;
        self.holds(hero, "has_effect", "Shield", false)?;
        self.says("overflow denied and cleared")
    }

    fn refuses(&mut self, hero: Value) -> Outcome {
        let body = self.find("Node", "Hero")?;
        self.children(body, 1)?;
        self.apply(hero, "Ward", true)?;
        self.apply(hero, "Poison", false)?;
        self.holds(hero, "has_tag", "State.Poisoned", false)?;
        self.says("immune")?;
        self.children(body, 2)?;
        self.says("cue plays while it lasts")?;
        self.removes(hero, "Ward")?;
        self.children(body, 1)?;
        self.says("cue gone with it")?;
        self.apply(hero, "Poison", true)?;
        self.holds(hero, "has_tag", "State.Poisoned", true)?;
        self.apply(hero, "Cure", true)?;
        self.holds(hero, "has_effect", "Poison", false)?;
        self.says("removed by tag")?;
        self.apply(hero, "Finisher", false)?;
        self.reads(hero, "Health", 100.0)?;
        self.says("requirement kept it out")?;
        self.holds(hero, "add_loose_tag", "State.Marked", true)?;
        self.apply(hero, "Finisher", true)?;
        self.reads(hero, "Health", 90.0)?;
        self.says("requirement met")?;
        self.holds(hero, "add_loose_tag", "State.Guard", true)?;
        self.apply(hero, "Finisher", false)?;
        self.says("forbidden tag kept it out")
    }

    fn grants(&mut self, hero: Value) -> Outcome {
        self.holds(hero, "has_ability", "Jab", false)?;
        self.apply(hero, "Stance", true)?;
        self.holds(hero, "has_ability", "Jab", true)?;
        self.says("ability granted")?;
        self.removes(hero, "Stance")?;
        self.holds(hero, "has_ability", "Jab", false)?;
        self.says("ability taken back")?;
        self.apply(hero, "Never", false)?;
        self.says("chance of nothing")
    }
}
