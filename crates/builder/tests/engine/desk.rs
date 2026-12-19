//! What the tests of whole games build their graphs with.

use crate::support::{Fixture, Made, Outcome};
use crate::{TURN, catalog, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Generated, Input, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Inherited, Refactor, Usage, Use};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{Kind, Literal, NodeId, Pin, Position, Refer, SymbolId, ValueType};
use visual::semantic::Exported;

pub struct Desk {
    pub fixture: Fixture,
    engine: Catalog,
}

impl Desk {
    pub fn new(document: u128) -> Made<Self> {
        Ok(Self {
            fixture: Fixture::new(document)?,
            engine: catalog::catalog()?,
        })
    }

    pub fn taken(&mut self, name: &str) -> Made<SymbolId> {
        let known = self.fixture.authoring.symbols().native_named(name);
        if let Some(held) = known {
            return Ok(held.id);
        }
        let offer = self.engine.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    pub fn class(&mut self, name: &str, base: &str) -> Made<SymbolId> {
        let class = self.fixture.class(name)?;
        let base = Some(self.taken(base)?);
        self.fixture.commit(&Refactor::Reparent { class, base })?;
        Ok(class)
    }

    pub fn exported(&mut self, class: SymbolId, name: &str, value: Literal) -> Made<SymbolId> {
        let ty = value.data_type();
        let id = self.fixture.member(class, name, ty, value)?;
        let export = Some(Box::new(Exported::named(name)));
        self.fixture.commit(&Refactor::SetExport { id, export })?;
        Ok(id)
    }

    /// The body `class` gives a method the engine calls.
    pub fn hook(&mut self, class: SymbolId, base: &str, name: &str) -> Made<(GraphId, NodeId)> {
        let known = |form: &Form| matches!(form, Form::Method { .. });
        let asked = self.engine.member(base, name, known);
        let (owner, entry) = asked.ok_or("no method")?;
        let offer = self.engine.offer(owner, entry).ok_or("not offered")?;
        let inherited = Inherited::Offered(Box::new(offer));
        let made = self
            .fixture
            .commit(&Refactor::Override { class, inherited })?;
        let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
        Ok((graph, self.node(graph, |kind| kind == Kind::Entry(id))?))
    }

    /// The last node of `graph` that is `wanted`.
    pub fn node(&self, graph: GraphId, wanted: impl Fn(Kind) -> bool) -> Made<NodeId> {
        let session = self.fixture.authoring.session(graph).ok_or("no body")?;
        let nodes = session.graph().nodes().filter(|node| wanted(node.kind()));
        Ok(nodes.map(|node| node.id()).max().ok_or("no node")?)
    }

    /// Use a member of the engine in `graph`.
    pub fn uses(&mut self, graph: GraphId, of: (&str, &str), usage: Usage) -> Made<NodeId> {
        let hears = !matches!(usage, Usage::Get | Usage::Set | Usage::Call);
        let known = |form: &Form| matches!(form, Form::Signal { .. }) == hears;
        let found = self.engine.member(of.0, of.1, known);
        let (owner, entry) = found.ok_or_else(|| [of.0, ".", of.1].concat())?;
        let offer = self.engine.offer(owner, entry).ok_or("not offered")?;
        let place = Use {
            offer,
            usage,
            graph,
            position: Position::new(0, 0),
            wire: None,
        };
        let made = self.fixture.commit(&Refactor::Use(Box::new(place)))?;
        let id = made.symbol.ok_or("no member")?;
        self.node(graph, |kind| kind.mentions().any(|held| held == id))
    }

    pub fn put(&mut self, graph: GraphId, kind: Kind) -> Made<NodeId> {
        self.fixture.place_in(graph, kind)
    }

    pub fn this(&mut self, graph: GraphId, class: SymbolId) -> Made<(NodeId, Pin)> {
        let node = self.put(graph, Kind::Refer(Refer::Itself(class)))?;
        Ok((node, Pin::Value))
    }

    pub fn value(&mut self, graph: GraphId, value: Literal) -> Made<(NodeId, Pin)> {
        Ok((self.fixture.literal_in(graph, value)?, Pin::Value))
    }

    /// The data pin of `node` at a place, past the object it works on.
    pub fn pin(&self, graph: GraphId, node: NodeId, gives: bool, at: usize) -> Made<(NodeId, Pin)> {
        let session = self.fixture.authoring.session(graph).ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let pins = if gives { held.outputs() } else { held.inputs() };
        let mut pins = pins
            .iter()
            .filter(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok((node, pins.nth(at).ok_or("no pin")?.pin))
    }

    pub fn wire(&mut self, graph: GraphId, from: (NodeId, Pin), to: (NodeId, Pin)) -> Outcome {
        self.fixture.connect_in(graph, from, to)
    }

    /// Give the input of `node` at a place what `from` gives.
    pub fn give(
        &mut self,
        graph: GraphId,
        from: (NodeId, Pin),
        node: NodeId,
        at: usize,
    ) -> Outcome {
        let to = self.pin(graph, node, false, at)?;
        self.wire(graph, from, to)
    }

    pub fn fixed(&mut self, graph: GraphId, value: Literal, node: NodeId, at: usize) -> Outcome {
        let value = self.value(graph, value)?;
        self.give(graph, value, node, at)
    }

    /// One after another, each by its first way out.
    pub fn chain(&mut self, graph: GraphId, nodes: &[NodeId]) -> Outcome {
        for pair in nodes.windows(2) {
            if let [from, to] = pair {
                self.wire(graph, (*from, Pin::Next), (*to, Pin::Enter))?;
            }
        }
        Ok(())
    }

    /// Build it, put it in a project with `files` and run `script` there.
    pub fn play(&self, name: &str, script: &str, files: &[(&str, &str)]) -> Made<String> {
        self.played(name, script, files, Profile::Debug)
    }

    pub fn played(
        &self,
        name: &str,
        script: &str,
        files: &[(&str, &str)],
        profile: Profile,
    ) -> Made<String> {
        self.run_of(&self.made()?, name, script, files, profile)
    }

    pub fn made(&self) -> Made<Generated> {
        let input = Input::capture(&self.fixture.authoring, |_| None)?;
        Ok(compile(&input.against(None))?)
    }

    pub fn run_of(
        &self,
        made: &Generated,
        name: &str,
        script: &str,
        files: &[(&str, &str)],
        profile: Profile,
    ) -> Made<String> {
        let project = repository().join("target").join(name);
        {
            let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
            let store = store_of(profile)?;
            let built = store.build(made, profile, &AtomicBool::new(false))?;
            launch::clear(&project)?;
            install(&built.generation, &project)?;
        }
        for (file, text) in files {
            fs::write(project.join(file), text)?;
        }
        if !files.is_empty() {
            // The engine learns where each identity is.
            launch::prepare(&project, "extends SceneTree\n")?;
            let mut import = std::process::Command::new(launch::godot()?);
            import.args(["--headless", "--import", "--path"]);
            import.arg(&project).output()?;
        }
        run(&project, script)
    }
}

pub fn number(value: f64) -> Made<Literal> {
    Ok(Literal::Float(
        visual::graph::Float::new(value).ok_or("no number")?,
    ))
}
