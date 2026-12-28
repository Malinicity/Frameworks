//! The graphs of the game, written node by node: the hooks of the cue and the
//! root of the scene, which runs the ability and binds the cues.

use crate::support::{Fixture, Made, Outcome, port};
use crate::tables::seconds;
use std::collections::BTreeMap;
use visual::authoring::{Inherited, Refactor};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{Builtin, DataType, Kind, Literal, NodeId, Parts, Pin, Service, SymbolId};
use visual::semantic::Shape;

type Value = (NodeId, Pin);

/// The body being written and where it goes on from.
pub struct Author<'c> {
    pub fixture: Fixture,
    catalog: &'c Catalog,
    graph: GraphId,
    last: Option<Value>,
    /// The members already taken: one is taken once.
    taken: BTreeMap<String, SymbolId>,
}

impl<'c> Author<'c> {
    pub fn new(catalog: &'c Catalog) -> Made<Self> {
        let fixture = Fixture::new(0xC0F)?;
        let graph = fixture.authoring.graphs().next().ok_or("no graph")?.0;
        Ok(Self {
            fixture,
            catalog,
            graph,
            last: None,
            taken: BTreeMap::new(),
        })
    }

    fn class(&mut self, name: &str) -> Made<SymbolId> {
        if let Some(held) = self.fixture.authoring.symbols().native_named(name) {
            return Ok(held.id);
        }
        let offer = self.catalog.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    /// A pin of `node` that takes, or gives, a value that is not its target.
    fn data(&self, node: NodeId, gives: bool) -> Made<Value> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let pins = if gives { held.outputs() } else { held.inputs() };
        let mut pins = pins.iter();
        let found = pins.find(|spec| {
            matches!(spec.ty, visual::graph::ValueType::Data(_)) && spec.pin != Pin::Target
        });
        Ok((node, found.ok_or("no value")?.pin))
    }

    fn wire(&mut self, from: Value, to: Value) -> Outcome {
        self.fixture.connect_in(self.graph, from, to)
    }

    fn literal(&mut self, value: Literal) -> Made<Value> {
        Ok((self.fixture.literal_in(self.graph, value)?, Pin::Value))
    }

    fn then(&mut self, node: NodeId) -> Outcome {
        self.wire(self.last.ok_or("no body")?, (node, Pin::Enter))?;
        self.last = Some((node, Pin::Next));
        Ok(())
    }

    fn says(&mut self, words: &str) -> Outcome {
        let text = self.literal(Literal::Text(words.into()))?;
        let print = self.fixture.place_in(self.graph, Kind::Print)?;
        self.wire(text, (print, Pin::Message))?;
        self.then(print)
    }

    /// The node at `path` under this one, as one of `class`.
    fn find(&mut self, class: &str, path: &str) -> Made<Value> {
        let of = self.class(class)?;
        let find = Kind::Service(Service::Find, Some(of));
        let find = self.fixture.place_in(self.graph, find)?;
        let path = self.literal(Literal::Builtin(
            Builtin::NodePath,
            Parts::Text(path.into()),
        ))?;
        let into = self.data(find, false)?;
        self.wire(path, into)?;
        self.then(find)?;
        self.data(find, true)
    }

    fn tag(&mut self, class: &str, name: &str) -> Made<Value> {
        let held = self.member(class, name)?;
        let symbols = self.fixture.authoring.symbols();
        let (_, member) = symbols.native_member(held).ok_or("not kept")?;
        let Shape::Function { inputs, .. } = &member.shape else {
            return Err("not a function".into());
        };
        let first = inputs.first().ok_or("no parameter")?;
        let words = if class == "CueLibrary" {
            "Cue.Spark"
        } else {
            "Strike"
        };
        let value = match first.port.default.data_type() {
            DataType::Builtin(of) => Literal::Builtin(of, Parts::Text(words.into())),
            _ => Literal::Text(words.into()),
        };
        self.literal(value)
    }

    fn member(&mut self, class: &str, name: &str) -> Made<SymbolId> {
        let key = [class, ".", name].concat();
        if let Some(id) = self.taken.get(&key) {
            return Ok(*id);
        }
        self.class(class)?;
        let found = self
            .catalog
            .member(class, name, |form| matches!(form, Form::Method { .. }));
        let (owner, member) = found.ok_or("no method")?;
        let offer = self.catalog.offer(owner, member).ok_or("no offer")?;
        let id = self.fixture.declare(&Refactor::Take(Box::new(offer)))?;
        self.taken.insert(key, id);
        Ok(id)
    }

    /// Call `class.name` on `target` with `given`, in the order of its
    /// parameters. A function that only reads is run by testing what it says.
    fn call(
        &mut self,
        (class, name): (&str, &str),
        target: Option<Value>,
        given: &[Value],
    ) -> Made<NodeId> {
        let id = self.member(class, name)?;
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
        for (pin, value) in inputs.into_iter().zip(given) {
            self.wire(*value, (node, pin))?;
        }
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        if held.inputs().iter().any(|spec| spec.pin == Pin::Enter) {
            self.then(node)?;
        } else {
            let branch = self.fixture.place_in(self.graph, Kind::Branch)?;
            let said = self.data(node, true)?;
            self.wire(said, (branch, Pin::Condition))?;
            self.wire(self.last.ok_or("no body")?, (branch, Pin::Enter))?;
            self.last = Some((branch, Pin::True));
        }
        Ok(node)
    }

    /// The resource of `class` at `path`.
    fn load(&mut self, class: &str, path: &str) -> Made<Value> {
        let of = self.class(class)?;
        let load = Kind::Service(Service::Load, Some(of));
        let load = self.fixture.place_in(self.graph, load)?;
        let stored = Literal::Stored {
            of,
            uid: "".into(),
            path: path.into(),
        };
        let stored = self.literal(stored)?;
        let into = self.data(load, false)?;
        self.wire(stored, into)?;
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(load).ok_or("no node")?;
        if held.inputs().iter().any(|spec| spec.pin == Pin::Enter) {
            self.then(load)?;
        }
        self.data(load, true)
    }

    /// `executed` of the class of the hooks, which prints.
    pub fn hooks(&mut self) -> Outcome {
        let class = self.fixture.class("SparkHooks")?;
        let args = self.class("CueArgs")?;
        let inputs = vec![port("params", Literal::Null(args))];
        let body = self.fixture.method(class, "executed", inputs, Vec::new())?;
        (self.graph, self.last) = (body.graph, Some((body.entry, Pin::Next)));
        self.says("SPARKED")
    }

    /// `_ready` of the root of the scene.
    pub fn driver(&mut self) -> Outcome {
        let class = self.fixture.class("Driver")?;
        self.class("Node")?;
        let catalog = self.catalog;
        let found = catalog.member("Node", "_ready", |form| matches!(form, Form::Method { .. }));
        let (owner, member) = found.ok_or("no _ready")?;
        let offer = catalog.offer(owner, member).ok_or("no offer")?;
        let inherited = Inherited::Offered(Box::new(offer));
        let made = self
            .fixture
            .commit(&Refactor::Override { class, inherited })?;
        let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
        let session = self.fixture.authoring.session(graph).ok_or("no body")?;
        let mut nodes = session.graph().nodes();
        let entry = nodes.find(|node| node.kind() == Kind::Entry(id));
        let entry = entry.ok_or("no entry")?.id();
        drop(nodes);
        (self.graph, self.last) = (graph, Some((entry, Pin::Next)));

        self.says("START")?;
        let asc = "AbilitySystemComponent";
        let hero = self.find(asc, "Hero/AbilitySystemComponent")?;
        let grant = (asc, "grant_ability");
        let name = self.tag(grant.0, grant.1)?;
        self.call(grant, Some(hero), &[name])?;
        let strike = (asc, "try_activate_ability");
        let name = self.tag(strike.0, strike.1)?;
        self.call(strike, Some(hero), &[name])?;

        let unbind = ("CueLibrary", "unbind");
        let tag = self.tag(unbind.0, unbind.1)?;
        self.call(unbind, None, &[tag])?;
        self.call(strike, Some(hero), &[name])?;
        self.says("UNBOUND")?;

        let scene = self.load("PackedScene", "res://spark.tscn")?;
        self.call(("CueLibrary", "bind"), None, &[tag, scene])?;
        self.says("BOUND")?;
        self.call(strike, Some(hero), &[name])?;

        let this = Kind::Refer(visual::graph::Refer::Itself(class));
        let this = (self.fixture.place_in(self.graph, this)?, Pin::Value);
        let placed = self.find("CueNotify", "Placed")?;
        let magnitude = self.literal(seconds(2.0))?;
        let make = ("CueLibrary", "make_args");
        let made = self.call(make, None, &[tag, this, magnitude])?;
        self.says("MADE")?;
        let made = self.data(made, true)?;
        self.call(("CueNotify", "execute_cue"), Some(placed), &[made])?;
        self.says("DONE")
    }
}
