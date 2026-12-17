//! Giving what the external side created identities that the local side has
//! not used.
//!
//! Both sides count on from the same base, so two independent additions
//! arrive with the same number. They are different things, and merging must
//! not mistake one for the other.

use super::{DocumentData, GraphId, MergeError};
use crate::graph::{Literal, Pin, SymbolId};
use crate::semantic::{Carries, Shape};

pub(super) fn rebased(
    base: &DocumentData,
    local: &DocumentData,
    external: &DocumentData,
) -> Result<DocumentData, MergeError> {
    // Every identity is below the counter it was drawn from, so once the
    // shifted counters fit, so does every shifted identity.
    let symbol_shift = local.next_symbol.saturating_sub(base.next_symbol);
    let graph_shift = local.next_graph.saturating_sub(base.next_graph);
    let symbol = |id: SymbolId| {
        if id.number() < base.next_symbol {
            id
        } else {
            SymbolId::new(id.number().saturating_add(symbol_shift))
        }
    };
    let graph = |id: GraphId| {
        if id.number() < base.next_graph {
            id
        } else {
            GraphId::new(id.number().saturating_add(graph_shift))
        }
    };
    let mut result = external.clone();
    let next_symbol = external.next_symbol.checked_add(symbol_shift);
    result.next_symbol = next_symbol.ok_or(MergeError::Exhausted)?;
    let next_graph = external.next_graph.checked_add(graph_shift);
    result.next_graph = next_graph.ok_or(MergeError::Exhausted)?;
    declarations(&mut result, &symbol, &graph);
    for named in &mut result.graphs {
        let original = base.graphs.iter().find(|known| known.id == named.id);
        let own = local.graphs.iter().find(|known| known.id == named.id);
        named.id = graph(named.id);
        let shifts = match (original, own) {
            (Some(original), Some(own)) => {
                let (from, to) = (original.data.counters, own.data.counters);
                Some((
                    from,
                    to.nodes.saturating_sub(from.nodes),
                    to.edges.saturating_sub(from.edges),
                    to.frames.saturating_sub(from.frames),
                ))
            }
            _ => None,
        };
        let node_id = |id: usize| match shifts {
            Some((from, shift, _, _)) if id >= from.nodes => id.saturating_add(shift),
            _ => id,
        };
        let pin = |pin: Pin| match pin {
            Pin::Port(id) => Pin::Port(symbol(id)),
            other => other,
        };
        let data = &mut named.data;
        if let Some((_, nodes, edges, frames)) = shifts {
            let counters = &mut data.counters;
            let shifted = (
                counters.nodes.checked_add(nodes),
                counters.edges.checked_add(edges),
                counters.frames.checked_add(frames),
            );
            let (Some(nodes), Some(edges), Some(frames)) = shifted else {
                return Err(MergeError::Exhausted);
            };
            (counters.nodes, counters.edges, counters.frames) = (nodes, edges, frames);
        }
        for node in &mut data.nodes {
            node.id = node_id(node.id);
            node.kind = node.kind.renamed(symbol);
            node.literal = node.literal.as_ref().map(|value| value.renamed(&symbol));
        }
        for edge in &mut data.edges {
            edge.from = (node_id(edge.from.0), pin(edge.from.1));
            edge.to = (node_id(edge.to.0), pin(edge.to.1));
            if let Some((from, _, shift, _)) = shifts
                && edge.id > from.edges
            {
                edge.id = edge.id.saturating_add(shift);
            }
        }
        for frame in &mut data.frames {
            if let Some((from, _, _, shift)) = shifts
                && frame.id >= from.frames
            {
                frame.id = frame.id.saturating_add(shift);
            }
            for member in &mut frame.members {
                *member = node_id(*member);
            }
        }
    }
    Ok(result)
}

fn declarations(
    data: &mut DocumentData,
    symbol: &impl Fn(SymbolId) -> SymbolId,
    graph: &impl Fn(GraphId) -> GraphId,
) {
    let value = |held: &mut Literal| *held = held.renamed(symbol);
    let symbols = &mut data.symbols;
    for item in &mut symbols.variables {
        item.id = symbol(item.id);
        value(&mut item.default);
        item.scope = match item.scope {
            crate::semantic::Scope::Local(owner) => crate::semantic::Scope::Local(symbol(owner)),
            crate::semantic::Scope::Class(owner) => crate::semantic::Scope::Class(symbol(owner)),
            member => member,
        };
    }
    for item in &mut symbols.functions {
        item.id = symbol(item.id);
        item.graph = graph(item.graph);
        item.owner = item.owner.map(symbol);
        item.overrides = item.overrides.map(symbol);
        for port in item.inputs.iter_mut().chain(&mut item.outputs) {
            port.id = symbol(port.id);
            value(&mut port.default);
        }
    }
    for item in &mut symbols.structures {
        item.id = symbol(item.id);
        for field in &mut item.fields {
            field.id = symbol(field.id);
            value(&mut field.default);
        }
    }
    for item in &mut symbols.enumerations {
        item.id = symbol(item.id);
        for case in &mut item.cases {
            case.id = symbol(case.id);
        }
    }
    for item in &mut symbols.signals {
        item.id = symbol(item.id);
        item.owner = item.owner.map(symbol);
        for port in &mut item.parameters {
            port.id = symbol(port.id);
            value(&mut port.default);
        }
    }
    for item in &mut symbols.classes {
        item.id = symbol(item.id);
        item.base = item.base.map(symbol);
    }
    for item in &mut symbols.imports {
        // Declarations of the other document keep their identities there;
        // what this document assigned to them is renumbered.
        item.id = symbol(item.id);
        for member in &mut item.members {
            member.id = symbol(member.id);
            if let Shape::Variable { default, .. } = &mut member.shape {
                value(default);
            }
            for taken in member.shape.ports_mut() {
                taken.port.id = symbol(taken.port.id);
                value(&mut taken.port.default);
            }
        }
    }
    for item in &mut symbols.macros {
        item.id = symbol(item.id);
        item.graph = graph(item.graph);
        item.parent = item.parent.map(graph);
        for tunnel in item.inputs.iter_mut().chain(&mut item.outputs) {
            tunnel.id = symbol(tunnel.id);
            if let Carries::Data(held) = &mut tunnel.carries {
                value(held);
            }
        }
    }
}
