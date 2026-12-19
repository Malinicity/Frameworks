//! Changes to the active document that involve its declarations.

use super::{GraphTab, Workspace};
use visual::authoring::{Copied, Outcome, Plan, StructureError};
use visual::graph::{GraphError, Kind, NodeId, Position};

impl Workspace {
    /// Add a node to the active graph, resolving what its kind refers to.
    pub fn place(&mut self, kind: Kind, position: Position) -> Result<Option<NodeId>, GraphError> {
        let tab = self.active;
        let document = self.get_mut(tab.document);
        document
            .ok_or(GraphError::StaleRevision)?
            .place(tab.graph, kind, position)
    }

    /// Copy nodes of the active graph.
    pub fn copy(&self, ids: &[NodeId]) -> Result<Copied, GraphError> {
        let document = self.document().ok_or(GraphError::StaleRevision)?;
        document.authoring().copy(self.active.graph, ids)
    }

    /// Paste into the active graph what was copied from any document.
    pub fn paste(
        &mut self,
        copied: &Copied,
        position: Position,
    ) -> Result<Vec<NodeId>, StructureError> {
        let tab = self.active;
        let document = self.get_mut(tab.document);
        document
            .ok_or(GraphError::StaleRevision)?
            .paste(tab.graph, copied, position)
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
