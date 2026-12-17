//! Changes to the active document that involve its declarations.

use super::{GraphTab, Workspace};
use visual::authoring::{Outcome, Plan, StructureError};
use visual::document::DocumentId;
use visual::graph::{Fragment, GraphError, Kind, NodeId, Position};

impl Workspace {
    /// Add a node to the active graph, resolving what its kind refers to.
    pub fn place(&mut self, kind: Kind, position: Position) -> Result<Option<NodeId>, GraphError> {
        let tab = self.active;
        let document = self.get_mut(tab.document);
        document
            .ok_or(GraphError::StaleRevision)?
            .place(tab.graph, kind, position)
    }

    /// Paste into the active graph a fragment copied from document `origin`.
    pub fn paste(
        &mut self,
        origin: DocumentId,
        fragment: &Fragment,
        position: Position,
    ) -> Result<Vec<NodeId>, GraphError> {
        let tab = self.active;
        let document = self.get_mut(tab.document);
        document
            .ok_or(GraphError::StaleRevision)?
            .paste(tab.graph, origin, fragment, position)
    }

    /// Apply a prepared change of declarations to the document `key`. A graph
    /// it created comes forward, and tabs of a graph it removed go away.
    pub fn commit(&mut self, key: u64, plan: Plan) -> Result<Outcome, StructureError> {
        let document = self.get_mut(key).ok_or(GraphError::StaleRevision)?;
        let outcome = document.commit(plan)?;
        self.settle_tabs(key);
        if let Some(graph) = outcome.graph {
            self.open(GraphTab {
                document: key,
                graph,
            });
        }
        Ok(outcome)
    }
}
