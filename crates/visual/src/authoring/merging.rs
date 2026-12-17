//! Adopting a merged version of the document as one history step.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::document::{DocumentData, GraphId, MergeError, NamedGraph};
use crate::graph::GraphError;

impl Authoring {
    /// Replace the declarations and every graph that differs, or that holds a
    /// reference the merge resolves or leaves without a declaration: what such
    /// a node presents is derived while its graph is built. Graphs the merge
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
        let merged_name = |id: GraphId| {
            let found = merged.graphs.iter().find(|named| named.id == id);
            found.map(|named| &*named.name)
        };
        let rebinds = |named: &NamedGraph| {
            named.data.nodes.iter().any(|node| {
                let held = self.symbols.contract(node.kind, |id| self.name(id));
                let adopted = merged.symbols.contract(node.kind, merged_name);
                node.kind.is_resolved() && held.is_some() != adopted.is_some()
            })
        };
        let mut draft = self.draft();
        draft.adopted = true;
        draft.symbols = merged.symbols.clone();
        draft.next_symbol = merged.next_symbol.max(self.next_symbol);
        draft.next_graph = merged.next_graph.max(self.next_graph);
        for named in &current.graphs {
            if !merged.graphs.contains(named) || rebinds(named) {
                draft.remove.push(named.id);
            }
        }
        for (index, named) in merged.graphs.iter().enumerate() {
            if !current.graphs.contains(named) || rebinds(named) {
                draft.insert.push((index, named.clone()));
            }
        }
        Ok(draft)
    }
}
