//! Drafts of the changes that declare macros or rework single nodes: tunnels,
//! splitting a structure pin, recombining it, and replacing a node.

use super::plan::{Draft, TunnelDraft};
use super::{Authoring, SelectionError, StructureError};
use crate::document::{GraphId, NamedGraph};
use crate::graph::{
    Counters, DataType, Endpoint, Given, GraphData, GraphError, Kind, NodeId, NodeRecord,
    NodeTemplate, Pin, Position, Properties, SymbolId, ValueType, Wire,
};
use crate::semantic::{Carries, Macro, Source, Tunnel};

/// How far a node inserted beside another is placed from it.
const BESIDE: i32 = 260;

fn tunnel_node(id: usize, kind: Kind, x: i32) -> NodeRecord {
    NodeRecord {
        id,
        kind,
        title: None,
        position: Position::new(x, 120),
        properties: Properties::default(),
        trigger: None,
        literal: None,
        given: Given::default(),
    }
}

fn proposed_tunnels(
    draft: &mut Draft,
    proposed: &[TunnelDraft],
    existing: &[Tunnel],
) -> Result<Vec<Tunnel>, StructureError> {
    let mut result: Vec<Tunnel> = Vec::new();
    for tunnel in proposed {
        let id = match tunnel.id {
            Some(id) => {
                let kept = existing.iter().any(|known| known.id == id);
                if !kept || result.iter().any(|taken| taken.id == id) {
                    return Err(StructureError::MissingSymbol);
                }
                id
            }
            None => draft.allocate()?,
        };
        result.push(Tunnel {
            id,
            name: tunnel.name.as_str().into(),
            carries: tunnel.carries.clone(),
        });
    }
    Ok(result)
}

impl Authoring {
    pub(super) fn create_macro(&self) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        let graph = draft.allocate_graph()?;
        let mut execution = |name: &str| -> Result<Vec<Tunnel>, GraphError> {
            Ok(Vec::from([Tunnel {
                id: draft.allocate()?,
                name: name.into(),
                carries: Carries::Execution,
            }]))
        };
        let inputs = execution("enter")?;
        let outputs = execution("then")?;
        draft.symbols.macros.push(Macro {
            id,
            graph,
            parent: None,
            inputs,
            outputs,
            source: Source::Here,
        });
        let body = NamedGraph {
            id: graph,
            name: self.free_symbol_name("macro"),
            data: GraphData {
                counters: Counters {
                    nodes: 2,
                    edges: 0,
                    frames: 0,
                },
                nodes: Vec::from([
                    tunnel_node(0, Kind::Inputs(id), 80),
                    tunnel_node(1, Kind::Outputs(id), 600),
                ]),
                ..GraphData::default()
            },
        };
        draft.insert.push((self.slots.len(), body));
        draft.outcome.symbol = Some(id);
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }

    pub(super) fn set_tunnels(
        &self,
        id: SymbolId,
        inputs: &[TunnelDraft],
        outputs: &[TunnelDraft],
    ) -> Result<Draft, StructureError> {
        let current = self
            .symbols
            .expansion(id)
            .ok_or(StructureError::MissingSymbol)?;
        self.own(id)?;
        let mut draft = self.draft();
        let inputs = proposed_tunnels(&mut draft, inputs, &current.inputs)?;
        let outputs = proposed_tunnels(&mut draft, outputs, &current.outputs)?;
        if inputs == current.inputs && outputs == current.outputs {
            return Err(GraphError::NoChange.into());
        }
        for item in &mut draft.symbols.macros {
            if item.id == id {
                item.inputs = inputs;
                item.outputs = outputs;
                break;
            }
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn split_pin(
        &self,
        graph: GraphId,
        endpoint: Endpoint,
        output: bool,
    ) -> Result<Draft, StructureError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let node = session.graph().node(endpoint.node);
        let node = node.ok_or(GraphError::MissingNode)?;
        let ty = if output {
            node.output_type(endpoint.pin)
        } else {
            node.input_type(endpoint.pin)
        };
        let Some(ValueType::Data(DataType::Struct(structure))) = ty else {
            return Err(StructureError::Selection(SelectionError::NotStructured));
        };
        if !output && node.incoming_from(endpoint.pin).is_some() {
            return Err(GraphError::NoChange.into());
        }
        let (kind, offset) = if output {
            (Kind::Break(structure), BESIDE)
        } else {
            (Kind::Make(structure), -BESIDE)
        };
        let at = node.position();
        let position = Position::new(at.x().saturating_add(offset), at.y());
        let mut draft = self.draft();
        let contract = draft.symbols.contract(kind, |id| self.name(id));
        let contract = contract.ok_or(GraphError::Unresolved)?;
        let added = Wire::Inserted(0, Pin::Value);
        let existing = Wire::Existing(endpoint);
        let rewrite = draft.rewrite(graph)?;
        rewrite
            .insert
            .push(NodeTemplate::resolved(kind, position, contract));
        rewrite.connect.push(if output {
            (existing, added)
        } else {
            (added, existing)
        });
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }

    pub(super) fn recombine(&self, graph: GraphId, id: NodeId) -> Result<Draft, StructureError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        if !matches!(node.kind(), Kind::Make(_) | Kind::Break(_)) {
            return Err(StructureError::Selection(SelectionError::NotStructured));
        }
        let mut draft = self.draft();
        // The connection of the whole value is what recombining gives back;
        // those of the individual fields are lost with the node.
        let fields = session.graph().edges().filter(|link| {
            let touches = link.from.node == id || link.to.node == id;
            let pin = if link.to.node == id {
                link.to.pin
            } else {
                link.from.pin
            };
            touches && pin != Pin::Value
        });
        draft.impact.links += fields.count();
        draft.rewrite(graph)?.delete.push(id);
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }

    pub(super) fn replace_node(
        &self,
        graph: GraphId,
        id: NodeId,
        kind: Kind,
    ) -> Result<Draft, StructureError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        if node.kind() == kind {
            return Err(GraphError::NoChange.into());
        }
        let mut draft = self.draft();
        draft.symbols.visible(kind, graph)?;
        // The same node with another number of outputs or another type is
        // still the one its author named, disabled or put a breakpoint in.
        let same = std::mem::discriminant(&kind) == std::mem::discriminant(&node.kind());
        let mut template = if same && node.literal().is_none() {
            node.template().rebound(kind, None)
        } else {
            NodeTemplate::new(kind, node.position())
        };
        if kind.is_resolved() {
            let contract = draft.symbols.contract(kind, |id| self.name(id));
            template = template.with_contract(contract.ok_or(GraphError::Unresolved)?);
        }
        let contract = template.contract();
        let nominals = draft.symbols.nominals();
        let admits = |output: Option<ValueType>, input: Option<ValueType>| {
            let fits = output
                .zip(input)
                .map(|(from, to)| nominals.carried(from, to));
            matches!(fits, Some(Ok(ty)) if ty != ValueType::Unknown)
        };
        let other = |end: Endpoint| session.graph().node(end.node);
        let mut connect = Vec::new();
        let mut lost = 0;
        for link in session.graph().edges() {
            if link.to.node == id {
                let found = contract.input(link.to.pin).map(|spec| spec.ty);
                let fed = other(link.from).and_then(|from| from.output_type(link.from.pin));
                if admits(fed, found) {
                    let to = Wire::Inserted(0, link.to.pin);
                    connect.push((Wire::Existing(link.from), to));
                } else {
                    lost += 1;
                }
            } else if link.from.node == id {
                let found = contract.output(link.from.pin).map(|spec| spec.ty);
                let fed = other(link.to).and_then(|to| to.input_type(link.to.pin));
                if admits(found, fed) {
                    let from = Wire::Inserted(0, link.from.pin);
                    connect.push((from, Wire::Existing(link.to)));
                } else {
                    lost += 1;
                }
            }
        }
        draft.impact.links += lost;
        let rewrite = draft.rewrite(graph)?;
        rewrite.delete.push(id);
        rewrite.insert.push(template);
        rewrite.moved = connect;
        rewrite.heirs.push((id, 0));
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }
}
