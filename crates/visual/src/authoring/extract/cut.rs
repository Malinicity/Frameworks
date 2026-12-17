//! The connections that cross the boundary of a selection, grouped into the
//! ports a body holding that selection needs.

use super::super::{SelectionError, StructureError};
use crate::graph::{Endpoint, Graph, GraphError, MAX_PORTS, NodeId, Pin, ValueType};

/// One port of the future body.
pub(super) struct Crossing {
    pub ty: ValueType,
    pub label: Box<str>,
    /// Endpoints outside the selection that this port connects to.
    pub outside: Vec<Endpoint>,
    /// Endpoints inside the selection that this port connects to.
    pub inside: Vec<Endpoint>,
}

pub(super) struct Cut {
    /// Ascending.
    pub selected: Vec<NodeId>,
    pub inputs: Vec<Crossing>,
    pub outputs: Vec<Crossing>,
    /// The one execution output of the selection that leads nowhere, if there
    /// is exactly one.
    pub open_end: Option<(NodeId, Pin)>,
}

fn refused(error: SelectionError) -> StructureError {
    StructureError::Selection(error)
}

impl Cut {
    pub fn of(graph: &Graph, nodes: &[NodeId]) -> Result<Self, StructureError> {
        let mut selected = nodes.to_vec();
        selected.sort_unstable();
        selected.dedup();
        if selected.is_empty() {
            return Err(refused(SelectionError::Empty));
        }
        for id in &selected {
            graph.node(*id).ok_or(GraphError::MissingNode)?;
        }
        let inside = |id: NodeId| selected.binary_search(&id).is_ok();
        let mut inputs: Vec<Crossing> = Vec::new();
        let mut outputs: Vec<Crossing> = Vec::new();
        let mut links: Vec<_> = graph.edges().collect();
        links.sort_unstable_by_key(|link| link.id);
        for link in &links {
            let (entering, leaving) = match (inside(link.from.node), inside(link.to.node)) {
                (false, true) => (true, false),
                (true, false) => (false, true),
                _ => continue,
            };
            let source = graph.node(link.from.node);
            let spec = source.and_then(|node| node.contract().output(link.from.pin));
            let target = graph.node(link.to.node);
            let target = target.and_then(|node| node.contract().input(link.to.pin));
            let (Some(spec), Some(target)) = (spec, target) else {
                return Err(refused(SelectionError::UntypedPort));
            };
            if spec.ty == ValueType::Unknown || target.ty == ValueType::Unknown {
                return Err(refused(SelectionError::UntypedPort));
            }
            let execution = spec.ty == ValueType::Execution;
            if entering {
                // Data is grouped by where it comes from; execution by where
                // it goes, which is what makes it a separate way in.
                let found = inputs.iter_mut().find(|crossing| {
                    if execution {
                        crossing.inside.contains(&link.to)
                    } else {
                        crossing.outside.contains(&link.from)
                    }
                });
                match found {
                    Some(crossing) if execution => crossing.outside.push(link.from),
                    Some(crossing) => crossing.inside.push(link.to),
                    None => inputs.push(Crossing {
                        ty: spec.ty,
                        label: target.label().into(),
                        outside: Vec::from([link.from]),
                        inside: Vec::from([link.to]),
                    }),
                }
            }
            if leaving {
                // Data is grouped by where it comes from; exits that lead to
                // the same place are one way out.
                let found = outputs.iter_mut().find(|crossing| {
                    if execution {
                        crossing.ty == ValueType::Execution && crossing.outside.contains(&link.to)
                    } else {
                        crossing.inside.contains(&link.from)
                    }
                });
                match found {
                    Some(crossing) if execution => crossing.inside.push(link.from),
                    Some(crossing) => crossing.outside.push(link.to),
                    None => outputs.push(Crossing {
                        ty: spec.ty,
                        label: spec.label().into(),
                        outside: Vec::from([link.to]),
                        inside: Vec::from([link.from]),
                    }),
                }
            }
        }
        if inputs.len() > MAX_PORTS || outputs.len() > MAX_PORTS {
            return Err(refused(SelectionError::TooManyPorts));
        }
        if detours(graph, &selected) {
            return Err(refused(SelectionError::Detour));
        }
        let mut open = Vec::new();
        for id in &selected {
            let Some(node) = graph.node(*id) else {
                continue;
            };
            for spec in node.contract().outputs() {
                let from = Endpoint {
                    node: *id,
                    pin: spec.pin,
                };
                let used = links.iter().any(|link| link.from == from);
                if spec.ty == ValueType::Execution && !used {
                    open.push((*id, spec.pin));
                }
            }
        }
        let open_end = match open.as_slice() {
            [only] => Some(*only),
            _ => None,
        };
        Ok(Self {
            selected,
            inputs,
            outputs,
            open_end,
        })
    }

    pub fn holds(&self, record: usize) -> bool {
        let found = self
            .selected
            .binary_search_by_key(&record, |id| id.number());
        found.is_ok()
    }

    /// A call is one step: entered at one point, left by at most one.
    pub fn admit_call(&self) -> Result<(), StructureError> {
        let ways = |crossings: &[Crossing]| {
            let execution = crossings.iter();
            execution.filter(|c| c.ty == ValueType::Execution).count()
        };
        match ways(&self.inputs) {
            0 => return Err(refused(SelectionError::Pure)),
            1 => {}
            _ => return Err(refused(SelectionError::Entries)),
        }
        if ways(&self.outputs) > 1 {
            return Err(refused(SelectionError::Exits));
        }
        Ok(())
    }
}

/// Whether a path leaves the selection and comes back into it, which would
/// make the node that replaces the selection depend on itself.
fn detours(graph: &Graph, selected: &[NodeId]) -> bool {
    let inside = |id: NodeId| selected.binary_search(&id).is_ok();
    let edges: Vec<_> = graph.edges().map(|l| (l.from.node, l.to.node)).collect();
    let mut pending: Vec<NodeId> = edges
        .iter()
        .filter(|(from, to)| inside(*from) && !inside(*to))
        .map(|(_, to)| *to)
        .collect();
    let mut seen = Vec::new();
    while let Some(node) = pending.pop() {
        if seen.contains(&node) {
            continue;
        }
        seen.push(node);
        for (from, to) in &edges {
            if *from != node {
                continue;
            }
            if inside(*to) {
                return true;
            }
            pending.push(*to);
        }
    }
    false
}
