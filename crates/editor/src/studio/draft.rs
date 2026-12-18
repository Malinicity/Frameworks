//! The few operations tests build a document with.

use std::error::Error;
use visual::authoring::{Authoring, Outcome as Created, Refactor};
use visual::document::{DocumentId, GraphId};
use visual::graph::{Edit, Endpoint, GraphError, Kind, NodeId, Pin, Position, Session, SymbolId};

pub(super) type Made<T> = Result<T, Box<dyn Error>>;
pub(super) type Outcome = Made<()>;

/// The few operations these tests build their document with.
pub(super) struct Draft {
    pub(super) authoring: Authoring,
    next: i32,
}

impl Draft {
    pub(super) fn new(document: u128) -> Made<Self> {
        let session = Session::new(64, 64).map_err(GraphError::message)?;
        let graphs = [(Box::from("Main"), session)];
        let authoring = Authoring::new(DocumentId::new(document), graphs);
        Ok(Self {
            authoring: authoring.map_err(|error| error.message())?,
            next: 0,
        })
    }

    pub(super) fn commit(&mut self, refactor: &Refactor) -> Made<Created> {
        let plan = self.authoring.plan(refactor);
        let plan = plan.map_err(|error| error.message())?;
        let outcome = self.authoring.commit(plan);
        Ok(outcome.map_err(|error| error.message())?)
    }

    pub(super) fn place(&mut self, graph: GraphId, kind: Kind) -> Made<NodeId> {
        self.next += 300;
        let at = Position::new(self.next, 0);
        let placed = self.authoring.place(graph, kind, at);
        let placed = placed.map_err(GraphError::message)?;
        placed.ok_or_else(|| "nothing was placed".into())
    }

    pub(super) fn edit(&mut self, graph: GraphId, edit: Edit) -> Outcome {
        let session = self.authoring.session(graph).ok_or("missing graph")?;
        let revision = session.revision();
        let applied = self.authoring.edit(graph).apply(revision, edit);
        applied.map_err(GraphError::message)?;
        Ok(())
    }

    pub(super) fn connect(
        &mut self,
        graph: GraphId,
        from: (NodeId, Pin),
        to: (NodeId, Pin),
    ) -> Outcome {
        let end = |held: (NodeId, Pin)| Endpoint {
            node: held.0,
            pin: held.1,
        };
        self.edit(graph, Edit::Connect(end(from), end(to)))
    }

    pub(super) fn nodes(&self, graph: GraphId) -> Made<Vec<(NodeId, Kind)>> {
        let session = self.authoring.session(graph).ok_or("missing graph")?;
        let nodes = session.graph().nodes();
        Ok(nodes.map(|node| (node.id(), node.kind())).collect())
    }

    pub(super) fn node(&self, graph: GraphId, wanted: impl Fn(Kind) -> bool) -> Made<NodeId> {
        let held = self
            .nodes(graph)?
            .into_iter()
            .find(|(_, kind)| wanted(*kind));
        Ok(held.map(|(node, _)| node).ok_or("a node is missing")?)
    }

    /// A function named `name` and its entry node.
    pub(super) fn function(&mut self, name: &str) -> Made<(SymbolId, GraphId, NodeId)> {
        let outcome = self.commit(&Refactor::CreateFunction)?;
        let id = outcome.symbol.ok_or("no function")?;
        let graph = outcome.graph.ok_or("no graph")?;
        let renamed = self.authoring.rename_graph(graph, name);
        renamed.map_err(|error| error.message())?;
        let entry = self.node(graph, |kind| kind == Kind::Entry(id))?;
        Ok((id, graph, entry))
    }
}
