//! What a call gives, read by something that runs: a question has no execution
//! wire and is only asked when its answer is taken.

use super::{ARGS, Author, Value, text};
use crate::support::{Made, Outcome};
use visual::graph::{DataType, Flow, Kind, Pin, SymbolId};

impl Author<'_> {
    /// Whether `node` has an execution wire of its own.
    pub(super) fn runs(&self, node: visual::graph::NodeId) -> Made<bool> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let mut pins = held.inputs().iter();
        Ok(pins.any(|spec| spec.pin == Pin::Enter))
    }

    /// The function whose body is being written.
    fn function(&self) -> Made<SymbolId> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let found = session.graph().nodes().find_map(|node| match node.kind() {
            Kind::Entry(function) => Some(function),
            _ => None,
        });
        Ok(found.ok_or("no entry")?)
    }

    /// Keep what a question answers in a local, which is what asks it.
    pub(super) fn keeps(&mut self, value: Value, ty: DataType) -> Outcome {
        let function = self.function()?;
        self.kept += 1;
        let name = ["kept_", &self.kept.to_string()].concat();
        let held = self.fixture.variable(function, &name, ty)?;
        let keep = self.put(Kind::Set(held))?;
        self.wire(value, (keep, Pin::Value))?;
        self.then(keep)
    }

    /// Walk the list a call gave, which takes it as a value of the program.
    pub(super) fn walks(&mut self, list: Value, ty: DataType) -> Outcome {
        let each = self.put(Kind::Flow(Flow::Each(ty)))?;
        self.wire(list, (each, Pin::In))?;
        self.then(each)?;
        self.last = (each, Pin::Completed);
        Ok(())
    }

    /// Arguments of a cue, which only the engine's `ClassDB` makes for a graph.
    pub(super) fn cue_args(&mut self) -> Made<Value> {
        let args = self.class(ARGS)?;
        let key = "ClassDB.instantiate";
        let id = match self.members.get(key) {
            Some(id) => *id,
            None => {
                let mut offer = self.offer("ClassDB", "instantiate", false)?;
                offer.open = DataType::Object(args);
                let id = self
                    .fixture
                    .declare(&visual::authoring::Refactor::Take(Box::new(offer)))?;
                self.members.insert(key.into(), id);
                id
            }
        };
        let node = self.put(Kind::Call(id))?;
        let name = self.data(node, false)?;
        let ty = DataType::Builtin(visual::graph::Builtin::StringName);
        let class = self.literal(text(ty, ARGS))?;
        self.wire(class, name)?;
        if self.runs(node)? {
            self.then(node)?;
        }
        self.data(node, true)
    }
}
