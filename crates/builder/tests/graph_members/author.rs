//! The graph that makes the calls: a class on the root of the scene that calls
//! each function on a node of its class, printing before and after.

use crate::support::{Fixture, Function, Made, Outcome, port};
use std::collections::BTreeMap;
use visual::authoring::{Inherited, Refactor};
use visual::catalog::{Catalog, Form, Offer};
use visual::document::GraphId;
use visual::graph::{
    DataType, Kind, Listen, Literal, NodeId, Parts, Pin, Refer, Service, SymbolId, Tie, ValueType,
};
use visual::semantic::Shape;

#[path = "author/results.rs"]
mod results;

/// Where the node of each class is, from the root.
#[path = "author/network.rs"]
#[allow(dead_code, reason = "only the network test writes this game")]
pub mod network;

const NODES: [(&str, &str); 10] = [
    ("AbilitySystemComponent", "Hero/AbilitySystemComponent"),
    ("CueNotify", "Cue"),
    ("DialogueRunner", "Talk"),
    ("GasOverlay", "Overlay"),
    ("ItemBag", "Hero/Bag"),
    ("QueryRunner", "Asker"),
    ("QuestJournal", "Hero/Journal"),
    ("StateTreeRunner", "Tree"),
    ("TargetReticle2D", "Flat"),
    ("TargetReticle3D", "Deep"),
];
/// The calls of one body, so that no graph holds too many nodes.
const EACH: usize = 12;
const ASC: &str = "AbilitySystemComponent";
const GRANT: &str = "GasGrant";
const SPEC: &str = "GasSpec";
/// An effect the sample registers, so that a spec exists to be sent.
const EFFECT: &str = "Damage";
const NOTICE: &str = "GasNotice";
const ARGS: &str = "CueArgs";
/// An ability the sample registers, so that a grant exists to be read.
const ABILITY: &str = "Mend";

/// A value that a node of the graph gives.
type Value = (NodeId, Pin);
/// The values that stand for an argument of each class.
type Given = BTreeMap<&'static str, Value>;

pub struct Author<'c> {
    pub fixture: Fixture,
    catalog: &'c Catalog,
    probe: SymbolId,
    members: BTreeMap<String, SymbolId>,
    /// The body being written and the pin its next step follows.
    graph: GraphId,
    last: Value,
    bodies: usize,
    /// How many answers have been kept, which names their locals.
    kept: usize,
    /// The bodies the root runs, in order.
    runs: Vec<SymbolId>,
}

fn text(ty: DataType, words: &str) -> Literal {
    match Literal::default_of(ty) {
        Literal::Text(_) => Literal::Text(words.into()),
        Literal::Builtin(of, Parts::Text(_)) => Literal::Builtin(of, Parts::Text(words.into())),
        other => other,
    }
}

impl<'c> Author<'c> {
    pub fn written(catalog: &'c Catalog, offered: &BTreeMap<&str, Vec<&str>>) -> Made<Self> {
        let mut author = Self::started(catalog, "Probe")?;
        for (class, names) in offered {
            author.class(class)?;
            if ![GRANT, SPEC, NOTICE].contains(class) {
                author.calls(class, names, offered)?;
            }
        }
        let heard = match offered.get(NOTICE) {
            Some(names) => Some(author.hears(names)?),
            None => None,
        };
        author.starts(heard)?;
        Ok(author)
    }

    /// A document with one node class named `name` and nothing written yet.
    fn started(catalog: &'c Catalog, name: &str) -> Made<Self> {
        let mut fixture = Fixture::new(0x0814)?;
        let probe = fixture.class(name)?;
        // Any body to start with: each one that is written takes its place.
        let body = fixture.method(probe, "idle", Vec::new(), Vec::new())?;
        let mut author = Self {
            fixture,
            catalog,
            probe,
            members: BTreeMap::new(),
            graph: body.graph,
            last: (body.entry, Pin::Next),
            bodies: 0,
            kept: 0,
            runs: Vec::new(),
        };
        author.reparented()?;
        Ok(author)
    }

    /// Make the class being written a node class.
    fn reparented(&mut self) -> Outcome {
        let node = self.class("Node")?;
        let (class, base) = (self.probe, Some(node));
        self.fixture.commit(&Refactor::Reparent { class, base })?;
        Ok(())
    }

    /// The class in the document: a member that mentions one takes it too.
    fn class(&mut self, name: &str) -> Made<SymbolId> {
        if let Some(held) = self.fixture.authoring.symbols().native_named(name) {
            return Ok(held.id);
        }
        let offer = self.catalog.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    fn offer(&self, class: &str, name: &str, signal: bool) -> Made<Offer> {
        let wanted = |form: &Form| {
            if signal {
                matches!(form, Form::Signal { .. })
            } else {
                matches!(form, Form::Method { .. })
            }
        };
        let found = self.catalog.member(class, name, wanted);
        let (owner, entry) = found.ok_or_else(|| [class, ".", name].concat())?;
        let offer = self.catalog.offer(owner, entry);
        Ok(offer.ok_or_else(|| [class, ".", name].concat())?)
    }

    fn member(&mut self, class: &str, name: &str) -> Made<SymbolId> {
        let key = [class, ".", name].concat();
        if let Some(id) = self.members.get(&key) {
            return Ok(*id);
        }
        let offer = self.offer(class, name, false)?;
        let id = self.fixture.declare(&Refactor::Take(Box::new(offer)))?;
        self.members.insert(key, id);
        Ok(id)
    }

    fn put(&mut self, kind: Kind) -> Made<NodeId> {
        self.fixture.place_in(self.graph, kind)
    }

    fn wire(&mut self, from: Value, to: Value) -> Outcome {
        self.fixture.connect_in(self.graph, from, to)
    }

    fn then(&mut self, node: NodeId) -> Outcome {
        self.wire(self.last, (node, Pin::Enter))?;
        self.last = (node, Pin::Next);
        Ok(())
    }

    fn literal(&mut self, value: Literal) -> Made<Value> {
        Ok((self.fixture.literal_in(self.graph, value)?, Pin::Value))
    }

    /// The first value `node` gives or takes, past the object it works on.
    fn data(&self, node: NodeId, gives: bool) -> Made<Value> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let pins = if gives { held.outputs() } else { held.inputs() };
        let mut pins = pins.iter();
        let found =
            pins.find(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok((node, found.ok_or("no value")?.pin))
    }

    fn entry(&self, function: SymbolId) -> Made<NodeId> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let found = session
            .graph()
            .nodes()
            .find(|node| node.kind() == Kind::Entry(function))
            .map(|node| node.id());
        Ok(found.ok_or("no entry")?)
    }

    fn says(&mut self, words: &str) -> Outcome {
        let words = self.literal(Literal::Text(words.into()))?;
        let print = self.put(Kind::Print)?;
        self.wire(words, (print, Pin::Message))?;
        self.then(print)
    }

    /// A new body of the root class, which becomes the one being written.
    fn body(&mut self) -> Made<Function> {
        self.bodies += 1;
        let name = ["calls_", &self.bodies.to_string()].concat();
        let body = self
            .fixture
            .method(self.probe, &name, Vec::new(), Vec::new())?;
        (self.graph, self.last) = (body.graph, (body.entry, Pin::Next));
        Ok(body)
    }

    fn find(&mut self, class: &str, path: &str) -> Made<Value> {
        let of = self.class(class)?;
        let find = self.put(Kind::Service(Service::Find, Some(of)))?;
        let (node, pin) = self.data(find, false)?;
        let ty = DataType::Builtin(visual::graph::Builtin::NodePath);
        let path = self.literal(text(ty, path))?;
        self.wire(path, (node, pin))?;
        self.then(find)?;
        self.data(find, true)
    }

    /// Call `name` on `target` with what `given` holds, and an engine default
    /// or an empty value for the rest. The result is the value it gives.
    fn call(
        &mut self,
        (class, name): (&str, &str),
        target: Value,
        given: &Given,
    ) -> Made<Option<Value>> {
        let id = self.member(class, name)?;
        let symbols = self.fixture.authoring.symbols();
        let (_, member) = symbols.native_member(id).ok_or("not kept")?;
        let Shape::Function {
            inputs, outputs, ..
        } = &member.shape
        else {
            return Err("not a function".into());
        };
        let inputs: Vec<(Pin, DataType, bool)> = inputs
            .iter()
            .map(|held| {
                let absent = held.optional || matches!(held.port.default, Literal::Absent(_));
                (
                    Pin::Port(held.port.id),
                    held.port.default.data_type(),
                    absent,
                )
            })
            .collect();
        let output = outputs
            .first()
            .map(|held| (Pin::Port(held.port.id), held.port.default.data_type()));
        let named = [class, ".", name].concat();
        self.says(&["CALLING ", &named].concat())?;
        let node = self.put(Kind::Call(id))?;
        self.wire(target, (node, Pin::Target))?;
        for (pin, ty, open) in inputs {
            let source = match ty {
                DataType::Object(of) => self.source(of, given),
                _ => None,
            };
            let value = match source {
                Some(value) => Some(value),
                None if name == "grant_ability_ref" || name == "grant_ability" => {
                    Some(self.literal(text(ty, ABILITY))?)
                }
                None if name.starts_with("make_effect_spec") => {
                    Some(self.literal(text(ty, EFFECT))?)
                }
                None if open => Some(self.literal(Literal::default_of(ty))?),
                None => None,
            };
            if let Some(value) = value {
                self.wire(value, (node, pin))?;
            }
        }
        let runs = self.runs(node)?;
        if runs {
            self.then(node)?;
        }
        match output {
            Some((pin, ty @ DataType::List(_))) => self.walks((node, pin), ty)?,
            Some((pin, ty)) if !runs => self.keeps((node, pin), ty)?,
            _ => {}
        }
        self.says(&["RETURNED ", &named].concat())?;
        Ok(output.map(|(pin, _)| (node, pin)))
    }

    fn source(&self, of: SymbolId, given: &Given) -> Option<Value> {
        let symbols = self.fixture.authoring.symbols();
        let is = |name: &str| symbols.native_named(name).is_some_and(|held| held.id == of);
        given
            .iter()
            .find_map(|(name, value)| is(name).then_some(*value))
    }

    /// The calls on the node of `class`, in bodies of a few each.
    fn calls(
        &mut self,
        class: &str,
        names: &[&str],
        offered: &BTreeMap<&str, Vec<&str>>,
    ) -> Outcome {
        let path = NODES.iter().find(|(held, _)| *held == class);
        let (_, path) = path.ok_or("a class with no node in the scene")?;
        let mut names = names.to_vec();
        // The grant the others are given is made first.
        names.sort_by_key(|name| *name != "grant_ability_ref");
        let grants = offered.get(GRANT).map_or(&[] as &[&str], Vec::as_slice);
        let specs = offered.get(SPEC).map_or(&[] as &[&str], Vec::as_slice);
        for some in names.chunks(EACH) {
            let body = self.body()?;
            let target = self.find(class, path)?;
            let mut given = Given::new();
            if class == "ItemBag" {
                given.insert("ItemBag", self.find("ItemBag", "Foe/Chest")?);
                // The one whose balance a trade moves.
                given.insert(ASC, self.find(ASC, "Hero/AbilitySystemComponent")?);
            }
            if class == ASC {
                let other = self.find(ASC, "Foe/AbilitySystemComponent")?;
                given.insert(ASC, other);
                // Who caused a cue that is told so.
                given.insert("Node", self.find("Node", "Foe")?);
                // A grant of its own for the calls that are given one.
                let grant = self.member(ASC, "grant_ability_ref")?;
                let node = self.put(Kind::Call(grant))?;
                self.wire(target, (node, Pin::Target))?;
                let name = self.data(node, false)?;
                let ty = DataType::Builtin(visual::graph::Builtin::StringName);
                let ability = self.literal(text(ty, ABILITY))?;
                self.wire(ability, name)?;
                self.then(node)?;
                let held = self.data(node, true)?;
                self.class(GRANT)?;
                given.insert(GRANT, held);
                // And a spec for the calls that send one.
                let spec = self.member(ASC, "make_effect_spec")?;
                let node = self.put(Kind::Call(spec))?;
                self.wire(target, (node, Pin::Target))?;
                let effect = self.data(node, false)?;
                let name = self.literal(text(ty, EFFECT))?;
                self.wire(name, effect)?;
                self.then(node)?;
                let held = self.data(node, true)?;
                self.class(SPEC)?;
                given.insert(SPEC, held);
            }
            if class == "StateTreeRunner" {
                given.insert("Node", self.find("Node", "Hero")?);
            }
            if class == "CueNotify" {
                given.insert(ARGS, self.cue_args()?);
            }
            for name in some {
                let made = self.call((class, name), target, &given)?;
                if let (true, Some(grant)) = (*name == "grant_ability_ref", made) {
                    for read in grants {
                        self.call((GRANT, read), grant, &given)?;
                    }
                }
                if let (true, Some(spec)) = (*name == "make_effect_spec", made) {
                    for set in specs {
                        self.call((SPEC, set), spec, &given)?;
                    }
                }
            }
            self.runs.push(body.id);
        }
        Ok(())
    }

    /// The handler of `ability_granted`, which reads the notice it is given.
    fn hears(&mut self, names: &[&str]) -> Made<SymbolId> {
        let notice = self.class(NOTICE)?;
        let takes = Vec::from([port("notice", Literal::Null(notice))]);
        let body = self
            .fixture
            .method(self.probe, "heard", takes, Vec::new())?;
        (self.graph, self.last) = (body.graph, (body.entry, Pin::Next));
        let held = (body.entry, self.fixture.port_of(body.id, true, 0)?);
        self.says("HEARD ability_granted")?;
        for name in names {
            self.call((NOTICE, name), held, &Given::new())?;
        }
        Ok(body.id)
    }

    /// `_ready` of the root: join the signal, then run every body.
    fn starts(&mut self, heard: Option<SymbolId>) -> Outcome {
        let ready = self.offer("Node", "_ready", false)?;
        let inherited = Inherited::Offered(Box::new(ready));
        let class = self.probe;
        let made = self
            .fixture
            .commit(&Refactor::Override { class, inherited })?;
        let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
        self.graph = graph;
        self.last = (self.entry(id)?, Pin::Next);
        if let Some(heard) = heard {
            let offer = self.offer(ASC, "ability_granted", true)?;
            let signal = self.fixture.declare(&Refactor::Take(Box::new(offer)))?;
            let source = self.find(ASC, NODES[0].1)?;
            let tie = Tie::Connect {
                deferred: false,
                once: false,
            };
            let link = Listen {
                tie,
                signal,
                method: Some(heard),
            };
            let joins = self.put(Kind::Listen(link))?;
            self.wire(source, (joins, Pin::Target))?;
            self.then(joins)?;
        }
        for id in self.runs.clone() {
            let this = self.put(Kind::Refer(Refer::Itself(self.probe)))?;
            let node = self.put(Kind::Call(id))?;
            self.wire((this, Pin::Value), (node, Pin::Target))?;
            self.then(node)?;
        }
        Ok(())
    }
}
