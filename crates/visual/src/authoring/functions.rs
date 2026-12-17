//! Drafts of the changes that concern functions and their signatures.

use super::plan::{Draft, PortDraft};
use super::types::proposed_ports;
use super::{Authoring, StructureError};
use crate::document::NamedGraph;
use crate::graph::{
    Counters, GraphData, GraphError, Kind, NodeRecord, Position, Properties, SymbolId,
};
use crate::semantic::{Function, Purity};

impl Authoring {
    pub(super) fn create_function(&self) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        let graph = draft.allocate_graph()?;
        draft.symbols.functions.push(Function::new(id, graph));
        let entry = NodeRecord {
            id: 0,
            kind: Kind::Entry(id),
            title: None,
            position: Position::new(80, 120),
            properties: Properties::default(),
            literal: None,
        };
        let body = NamedGraph {
            id: graph,
            name: self.free_symbol_name("function"),
            data: GraphData {
                counters: Counters {
                    nodes: 1,
                    edges: 0,
                    frames: 0,
                },
                nodes: Vec::from([entry]),
                ..GraphData::default()
            },
        };
        draft.insert.push((self.slots.len(), body));
        draft.outcome.symbol = Some(id);
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }

    pub(super) fn set_signature(
        &self,
        id: SymbolId,
        inputs: &[PortDraft],
        outputs: &[PortDraft],
    ) -> Result<Draft, StructureError> {
        let current = self
            .symbols
            .function(id)
            .ok_or(StructureError::MissingSymbol)?;
        let mut draft = self.draft();
        let inputs = proposed_ports(&mut draft, inputs, &current.inputs)?;
        let outputs = proposed_ports(&mut draft, outputs, &current.outputs)?;
        if inputs == current.inputs && outputs == current.outputs {
            return Err(GraphError::NoChange.into());
        }
        let function = draft
            .symbols
            .functions
            .iter_mut()
            .find(|function| function.id == id)
            .ok_or(StructureError::MissingSymbol)?;
        function.inputs = inputs;
        function.outputs = outputs;
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}

impl Authoring {
    pub(super) fn set_purity(&self, id: SymbolId, purity: Purity) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let mut functions = draft.symbols.functions.iter_mut();
        let function = functions
            .find(|function| function.id == id)
            .ok_or(StructureError::MissingSymbol)?;
        if function.purity == purity {
            return Err(GraphError::NoChange.into());
        }
        function.purity = purity;
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}
