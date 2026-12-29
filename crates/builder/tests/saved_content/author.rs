//! Writing the body of `_ready` node by node.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::{Inherited, Refactor};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{
    Builtin, DataType, Element, Kind, Literal, NodeId, Parts, Pin, Relation, Service, SymbolId,
    ValueType,
};
use visual::semantic::Shape;

pub enum Arg {
    Name(&'static str),
    Count(i64),
    Text(String),
    /// A list of one name.
    Names(&'static str),
    Wire(Value),
}

pub type Value = (NodeId, Pin);

/// The body being written and where it goes on from.
pub struct Author<'c> {
    fixture: Fixture,
    catalog: &'c Catalog,
    graph: GraphId,
    last: Value,
}

impl<'c> Author<'c> {
    /// Give the class `Driver` a `_ready` that `write` fills.
    pub fn driver(
        mut fixture: Fixture,
        catalog: &'c Catalog,
        write: impl FnOnce(&mut Self) -> Outcome,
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
        let mut author = Self {
            fixture,
            catalog,
            graph,
            last: (entry, Pin::Next),
        };
        write(&mut author)?;
        Ok(author.fixture)
    }

    fn class(&mut self, name: &str) -> Made<SymbolId> {
        if let Some(held) = self.fixture.authoring.symbols().native_named(name) {
            return Ok(held.id);
        }
        let offer = self.catalog.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    /// The data pins of `node` past its target, with their types: those it gives, or takes.
    fn data(&self, node: NodeId, gives: bool) -> Made<Vec<(Value, ValueType)>> {
        let session = self.fixture.authoring.session(self.graph);
        let held = session.and_then(|session| session.graph().node(node));
        let held = held.ok_or("no node")?;
        let pins = if gives { held.outputs() } else { held.inputs() };
        let data = pins
            .iter()
            .filter(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok(data.map(|spec| ((node, spec.pin), spec.ty)).collect())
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

    /// Say `words` when `said` holds, and stop when not.
    pub fn truth(&mut self, said: Value, words: &str) -> Outcome {
        self.only(said, Pin::True)?;
        self.says(words)
    }

    /// Say `words` when `held` is `number`, and stop when not.
    pub fn equals(&mut self, held: Value, number: i64, words: &str) -> Outcome {
        let equal = Kind::Relate(Relation::Equal, DataType::Integer);
        let equal = self.fixture.place_in(self.graph, equal)?;
        let number = self.literal(Literal::Integer(number))?;
        for (from, (to, _)) in [held, number].into_iter().zip(self.data(equal, false)?) {
            self.wire(from, to)?;
        }
        let said = self.data(equal, true)?.first().ok_or("no answer")?.0;
        self.truth(said, words)
    }

    pub fn find(&mut self, class: &str, path: &str) -> Made<Value> {
        let of = self.class(class)?;
        let find = Kind::Service(Service::Find, Some(of));
        let find = self.fixture.place_in(self.graph, find)?;
        let path = Literal::Builtin(Builtin::NodePath, Parts::Text(path.into()));
        let path = self.literal(path)?;
        let into = self.data(find, false)?.first().ok_or("no path")?.0;
        self.wire(path, into)?;
        self.then(find)?;
        Ok(self.data(find, true)?.first().ok_or("no node")?.0)
    }

    fn argument(&mut self, arg: &Arg) -> Made<Value> {
        let value = match arg {
            Arg::Wire(from) => return Ok(*from),
            Arg::Name(name) => Literal::Builtin(Builtin::StringName, Parts::Text((*name).into())),
            Arg::Count(count) => Literal::Integer(*count),
            Arg::Text(text) => Literal::Text(text.as_str().into()),
            Arg::Names(name) => Literal::List {
                of: Element::Text,
                items: Box::new([Literal::Text((*name).into())]),
            },
        };
        self.literal(value)
    }

    fn call(
        &mut self,
        (class, name): (&str, &str),
        target: Option<Value>,
        args: &[Arg],
    ) -> Made<Option<Value>> {
        self.class(class)?;
        let catalog = self.catalog;
        let found = catalog.member(class, name, |form| matches!(form, Form::Method { .. }));
        let (owner, member) = found.ok_or_else(|| [class, ".", name].concat())?;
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
        if let Some(target) = target {
            self.wire(target, (node, Pin::Target))?;
        }
        for (pin, arg) in inputs.into_iter().zip(args) {
            let value = self.argument(arg)?;
            self.wire(value, (node, pin))?;
        }
        let session = self.fixture.authoring.session(self.graph);
        let held = session.and_then(|session| session.graph().node(node));
        let held = held.ok_or("no node")?;
        if held.inputs().iter().any(|spec| spec.pin == Pin::Enter) {
            self.then(node)?;
        }
        Ok(self.data(node, true)?.first().map(|found| found.0))
    }

    /// Call a method and leave what it returns.
    pub fn run(&mut self, method: (&str, &str), target: Value, args: &[Arg]) -> Outcome {
        self.call(method, Some(target), args).map(|_| ())
    }

    /// Call a method: what it returns.
    pub fn ask(&mut self, method: (&str, &str), target: Value, args: &[Arg]) -> Made<Value> {
        let said = self.call(method, Some(target), args)?;
        Ok(said.ok_or("no result")?)
    }

    /// Call a static method: what it returns.
    pub fn stat(&mut self, method: (&str, &str), args: &[Arg]) -> Made<Value> {
        let said = self.call(method, None, args)?;
        Ok(said.ok_or("no result")?)
    }
}
