//! Adopting a merged version of the document as one history step.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::document::{DocumentData, MergeError};
use crate::graph::GraphError;

impl Authoring {
    /// Replace the declarations and every graph that differs. Graphs the merge
    /// left alone keep their nodes, their history and their identity.
    pub(super) fn adopt(&self, merged: &DocumentData) -> Result<Draft, StructureError> {
        if merged.id != self.id {
            return Err(StructureError::Merge(MergeError::DifferentDocument));
        }
        let current = self.snapshot()?;
        if *merged == current {
            return Err(GraphError::NoChange.into());
        }
        merged.admit().map_err(StructureError::Candidate)?;
        let mut draft = self.draft();
        draft.adopted = true;
        draft.symbols = merged.symbols.clone();
        draft.next_symbol = merged.next_symbol.max(self.next_symbol);
        draft.next_graph = merged.next_graph.max(self.next_graph);
        for named in &current.graphs {
            if !merged.graphs.contains(named) {
                draft.remove.push(named.id);
            }
        }
        for (index, named) in merged.graphs.iter().enumerate() {
            if !current.graphs.contains(named) {
                draft.insert.push((index, named.clone()));
            }
        }
        Ok(draft)
    }
}
