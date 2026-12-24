//! Drafts of the changes that concern functions and their signatures.

use super::plan::{Draft, PortDraft};
use super::types::proposed_ports;
use super::{Authoring, StructureError};
use crate::document::NamedGraph;
use crate::graph::{
    Counters, Given, GraphData, GraphError, Kind, NodeRecord, Position, Properties, SymbolId,
};
use crate::semantic::{CONSTRUCTION, Dispatch, Function, Purity, Receiver, Remote};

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
            trigger: None,
            literal: None,
            given: Given::default(),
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

    pub(super) fn construct(&self, class: SymbolId) -> Result<Draft, StructureError> {
        self.create_member_function(class, CONSTRUCTION)
    }

    /// A new function that `class` owns, its graph named `Class.name`.
    pub(super) fn create_member_function(
        &self,
        class: SymbolId,
        name: &str,
    ) -> Result<Draft, StructureError> {
        let owner = self.symbols.class(class);
        let owner = owner.ok_or(StructureError::MissingSymbol)?;
        let name = [&owner.name, ".", name].concat();
        let mut draft = self.create_function()?;
        let created = draft.outcome.symbol;
        let mut functions = draft.symbols.functions.iter_mut();
        if let Some(function) = functions.find(|held| Some(held.id) == created) {
            function.owner = Some(class);
        }
        for (_, body) in &mut draft.insert {
            body.name = name.as_str().into();
        }
        Ok(draft)
    }

    pub(super) fn set_signature(
        &self,
        id: SymbolId,
        inputs: &[PortDraft],
        outputs: &[PortDraft],
    ) -> Result<Draft, StructureError> {
        let Some(current) = self.symbols.function(id) else {
            return self.set_stated(id, inputs, outputs);
        };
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
    /// Say whether a function of a class needs an instance of it. Calls lose
    /// or gain the input for the object; what replaced it stops doing so.
    pub(super) fn set_receiver(
        &self,
        id: SymbolId,
        receiver: Receiver,
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let mut functions = draft.symbols.functions.iter_mut();
        let function = functions
            .find(|function| function.id == id)
            .ok_or(StructureError::MissingSymbol)?;
        if function.receiver == receiver || function.owner.is_none() {
            return Err(GraphError::NoChange.into());
        }
        function.receiver = receiver;
        if receiver == Receiver::Static {
            function.settle();
            draft.impact.overrides += usize::from(function.overrides.take().is_some());
        }
        draft.impact.overrides += super::overrides::release_overrides(&mut draft.symbols);
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// Turn off the mark that left a function open to scripts. A document
    /// saved with it still opens; nothing sets it again.
    pub(super) fn set_dispatch(
        &self,
        id: SymbolId,
        dispatch: Dispatch,
    ) -> Result<Draft, StructureError> {
        if dispatch == Dispatch::Scripts {
            return Err(StructureError::ScriptsRetired);
        }
        let mut draft = self.draft();
        let mut functions = draft.symbols.functions.iter_mut();
        let function = functions
            .find(|function| function.id == id)
            .ok_or(StructureError::MissingSymbol)?;
        if function.dispatch == dispatch {
            return Err(GraphError::NoChange.into());
        }
        function.dispatch = dispatch;
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// Say whether the games of others can ask for a function, and how. What
    /// asks for one that no longer can be is removed.
    pub(super) fn set_remote(
        &self,
        id: SymbolId,
        remote: Option<Remote>,
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let mut functions = draft.symbols.functions.iter_mut();
        let function = functions
            .find(|function| function.id == id)
            .ok_or(StructureError::MissingSymbol)?;
        if function.remote == remote || function.runs_for().is_none() {
            return Err(GraphError::NoChange.into());
        }
        if function.overrides.is_some() {
            return Err(StructureError::IncompatibleOverride);
        }
        if function.remote.is_none() {
            function.settle();
            function.purity = Purity::Impure;
        }
        function.remote = remote;
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn set_purity(&self, id: SymbolId, purity: Purity) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let mut functions = draft.symbols.functions.iter_mut();
        let function = functions
            .find(|function| function.id == id)
            .ok_or(StructureError::MissingSymbol)?;
        if function.purity == purity {
            return Err(GraphError::NoChange.into());
        }
        if purity == Purity::Waits {
            let own = function.runs_for().filter(|_| function.overrides.is_none());
            if own.is_none_or(|class| self.symbols.is_interface(class)) {
                return Err(StructureError::IncompatibleOverride);
            }
            function.settle();
        }
        if purity == Purity::Pure {
            function.remote = None;
        }
        function.purity = purity;
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}
