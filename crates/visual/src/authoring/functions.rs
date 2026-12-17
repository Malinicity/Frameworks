//! Drafts of the changes that concern functions and their signatures.

use super::plan::{Draft, PortDraft};
use super::{Authoring, StructureError};
use crate::document::{GraphId, NamedGraph};
use crate::graph::{
    Counters, GraphData, GraphError, Kind, NodeRecord, Pin, Position, Properties, SymbolId,
};
use crate::semantic::{Function, Port, Scope, Variable};

type Renamed = Vec<(SymbolId, SymbolId)>;

fn remap(renamed: &Renamed, symbol: SymbolId) -> SymbolId {
    match renamed.iter().find(|(old, _)| *old == symbol) {
        Some((_, new)) => *new,
        None => symbol,
    }
}

fn copy_ports(
    draft: &mut Draft,
    renamed: &mut Renamed,
    ports: &[Port],
) -> Result<Vec<Port>, GraphError> {
    let mut copies = Vec::new();
    for port in ports {
        let fresh = draft.allocate()?;
        renamed.push((port.id, fresh));
        copies.push(Port {
            id: fresh,
            ..port.clone()
        });
    }
    Ok(copies)
}

fn proposed_ports(
    draft: &mut Draft,
    proposed: &[PortDraft],
    existing: &[Port],
) -> Result<Vec<Port>, StructureError> {
    let mut result: Vec<Port> = Vec::new();
    for port in proposed {
        let id = match port.id {
            Some(id) => {
                let kept = existing.iter().any(|known| known.id == id);
                if !kept || result.iter().any(|taken| taken.id == id) {
                    return Err(StructureError::MissingSymbol);
                }
                id
            }
            None => draft.allocate()?,
        };
        result.push(Port {
            id,
            name: port.name.as_str().into(),
            default: port.default.clone(),
        });
    }
    Ok(result)
}

impl Authoring {
    pub(super) fn create_function(&self) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        let graph = GraphId::new(self.next_graph);
        draft.symbols.functions.push(Function {
            id,
            graph,
            inputs: Vec::new(),
            outputs: Vec::new(),
        });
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
        draft.insert = Some((self.slots.len(), body));
        draft.outcome.symbol = Some(id);
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }

    pub(super) fn delete_function(&self, id: SymbolId) -> Result<Draft, StructureError> {
        let function = self
            .symbols
            .function(id)
            .ok_or(StructureError::MissingSymbol)?;
        let mut draft = self.draft();
        draft.remove = Some(function.graph);
        draft.symbols.functions.retain(|function| function.id != id);
        draft
            .symbols
            .variables
            .retain(|variable| variable.scope != Scope::Local(id));
        Ok(draft)
    }

    /// A copy owns new identities for itself, its ports and its locals, and
    /// its body refers to those. Calls to other functions keep their target.
    pub(super) fn duplicate_function(&self, id: SymbolId) -> Result<Draft, StructureError> {
        let source = self
            .symbols
            .function(id)
            .ok_or(StructureError::MissingSymbol)?;
        let index = self.index(source.graph)?;
        let slot = self.slots.get(index).ok_or(GraphError::StaleRevision)?;
        let mut draft = self.draft();
        let copy = draft.allocate()?;
        let mut renamed: Renamed = Vec::from([(id, copy)]);
        let inputs = copy_ports(&mut draft, &mut renamed, &source.inputs)?;
        let outputs = copy_ports(&mut draft, &mut renamed, &source.outputs)?;
        for local in self.symbols.locals(id) {
            let fresh = draft.allocate()?;
            renamed.push((local.id, fresh));
            draft.symbols.variables.push(Variable {
                id: fresh,
                scope: Scope::Local(copy),
                ..local.clone()
            });
        }
        let mut data = slot.session.snapshot()?;
        for node in &mut data.nodes {
            node.kind = match node.kind {
                Kind::Get(symbol) => Kind::Get(remap(&renamed, symbol)),
                Kind::Set(symbol) => Kind::Set(remap(&renamed, symbol)),
                Kind::Call(symbol) => Kind::Call(remap(&renamed, symbol)),
                Kind::Entry(symbol) => Kind::Entry(remap(&renamed, symbol)),
                Kind::Return(symbol) => Kind::Return(remap(&renamed, symbol)),
                other => other,
            };
        }
        let port = |pin: Pin| match pin {
            Pin::Port(symbol) => Pin::Port(remap(&renamed, symbol)),
            other => other,
        };
        for edge in &mut data.edges {
            edge.from.1 = port(edge.from.1);
            edge.to.1 = port(edge.to.1);
        }
        let mut base = String::from(&*slot.name);
        base.push_str("_copy");
        let graph = GraphId::new(self.next_graph);
        draft.symbols.functions.push(Function {
            id: copy,
            graph,
            inputs,
            outputs,
        });
        let body = NamedGraph {
            id: graph,
            name: self.free_symbol_name(&base),
            data,
        };
        draft.insert = Some((index + 1, body));
        draft.outcome.symbol = Some(copy);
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
