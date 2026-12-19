//! One document with one graph, and the short operations the tests speak in.

use std::error::Error;
use visual::authoring::{Authoring, Outcome as Created, Plan, PortDraft, Refactor};
use visual::document::{DocumentData, DocumentId, GraphId, decode, encode};
use visual::graph::{
    Edit, Endpoint, GraphError, Kind, Literal, NodeId, Pin, Position, Session, SymbolId,
};

pub type Outcome = Result<(), Box<dyn Error>>;
pub type Made<T> = Result<T, Box<dyn Error>>;

pub fn port(id: Option<SymbolId>, name: &str, default: Literal) -> PortDraft {
    PortDraft {
        id,
        name: name.into(),
        default,
    }
}

pub fn field(name: &str, default: Literal) -> PortDraft {
    port(None, name, default)
}

pub struct Fixture {
    pub authoring: Authoring,
    pub main: GraphId,
}

impl Fixture {
    pub fn new() -> Made<Self> {
        Self::numbered(7)
    }

    /// The same, as the document `id`.
    pub fn numbered(id: u128) -> Made<Self> {
        let session = Session::new(256, 256).map_err(GraphError::message)?;
        let graphs = [(Box::from("Main"), session)];
        let authoring = Authoring::new(DocumentId::new(id), graphs);
        Ok(Self {
            authoring: authoring.map_err(|error| error.message())?,
            main: GraphId::new(0),
        })
    }

    pub fn plan_commit(&mut self, refactor: &Refactor) -> Made<Created> {
        let plan = self.authoring.plan(refactor);
        let plan = plan.map_err(|error| error.message())?;
        let outcome = self.authoring.commit(plan);
        Ok(outcome.map_err(|error| error.message())?)
    }

    pub fn plan(&self, refactor: &Refactor) -> Made<Plan> {
        Ok(self
            .authoring
            .plan(refactor)
            .map_err(|error| error.message())?)
    }

    pub fn commit(&mut self, plan: Plan) -> Made<Created> {
        Ok(self
            .authoring
            .commit(plan)
            .map_err(|error| error.message())?)
    }

    pub fn undo(&mut self) -> Outcome {
        self.authoring.undo().map_err(GraphError::message)?;
        Ok(())
    }

    pub fn redo(&mut self) -> Outcome {
        self.authoring.redo().map_err(GraphError::message)?;
        Ok(())
    }

    pub fn declare(&mut self, refactor: &Refactor) -> Made<SymbolId> {
        let outcome = self.plan_commit(refactor)?;
        outcome.symbol.ok_or_else(|| "nothing was declared".into())
    }

    pub fn rename(&mut self, id: SymbolId, name: &str) -> Outcome {
        let name = name.into();
        self.plan_commit(&Refactor::Rename { id, name })?;
        Ok(())
    }

    pub fn place_in(&mut self, graph: GraphId, kind: Kind, x: i32) -> Made<NodeId> {
        let placed = self.authoring.place(graph, kind, Position::new(x, 0));
        let placed = placed.map_err(GraphError::message)?;
        placed.ok_or_else(|| "nothing was placed".into())
    }

    pub fn place(&mut self, kind: Kind) -> Made<NodeId> {
        self.place_in(self.main, kind, 0)
    }

    pub fn endpoint(&self, node: NodeId, pin: Pin) -> Endpoint {
        Endpoint { node, pin }
    }

    pub fn edit(&mut self, edit: Edit) -> Result<(), GraphError> {
        let session = self.authoring.session(self.main);
        let revision = session.ok_or(GraphError::StaleRevision)?.revision();
        self.authoring.edit(self.main).apply(revision, edit)?;
        Ok(())
    }

    pub fn connect_in(
        &mut self,
        graph: GraphId,
        from: (NodeId, Pin),
        to: (NodeId, Pin),
    ) -> Outcome {
        let link = Edit::Connect(self.endpoint(from.0, from.1), self.endpoint(to.0, to.1));
        let session = self.authoring.session(graph).ok_or("missing graph")?;
        let revision = session.revision();
        let applied = self.authoring.edit(graph).apply(revision, link);
        applied.map_err(GraphError::message)?;
        Ok(())
    }

    pub fn connect(&mut self, from: (NodeId, Pin), to: (NodeId, Pin)) -> Outcome {
        self.connect_in(self.main, from, to)
    }

    pub fn links_in(&self, graph: GraphId) -> usize {
        match self.authoring.session(graph) {
            Some(session) => session.graph().link_count(),
            None => 0,
        }
    }

    pub fn nodes_in(&self, graph: GraphId) -> usize {
        match self.authoring.session(graph) {
            Some(session) => session.graph().nodes().count(),
            None => 0,
        }
    }

    pub fn links(&self) -> usize {
        self.links_in(self.main)
    }

    pub fn nodes(&self) -> usize {
        self.nodes_in(self.main)
    }

    pub fn inputs(&self, node: NodeId) -> usize {
        let session = self.authoring.session(self.main);
        let found = session.and_then(|session| session.graph().node(node));
        found.map_or(0, |node| node.contract().inputs().len())
    }

    pub fn outputs(&self, node: NodeId) -> usize {
        let session = self.authoring.session(self.main);
        let found = session.and_then(|session| session.graph().node(node));
        found.map_or(0, |node| node.contract().outputs().len())
    }

    pub fn literal(&self, node: NodeId) -> Option<Literal> {
        let session = self.authoring.session(self.main)?;
        session.graph().node(node)?.literal().cloned()
    }

    pub fn snapshot(&self) -> Made<DocumentData> {
        let data = self.authoring.snapshot();
        Ok(data.map_err(GraphError::message)?)
    }

    /// The document after being written and read back.
    pub fn reopened(&self) -> Made<DocumentData> {
        let text = encode(&self.snapshot()?).map_err(|error| error.problem.message())?;
        Ok(decode(&text).map_err(|error| error.problem.message())?)
    }
}
