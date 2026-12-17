//! Contracts for nodes whose declaration is absent from a stored document.
//!
//! Such a node is kept so that nothing is lost by opening and saving the file.
//! Its ports are the ones its stored connections mention; diagnostics report it.

use crate::graph::{Contract, EdgeRecord, Graph, NodeId, Pin, PinSpec, ValueType};
use std::sync::Arc;

const TITLE: &str = "Missing declaration";
const PORT: &str = "?";

fn assumed(pin: Pin) -> ValueType {
    match pin {
        Pin::Enter | Pin::Next => ValueType::Execution,
        _ => ValueType::Float,
    }
}

/// Give every node without a resolved declaration the ports its edges need.
pub(super) fn attach(graph: &mut Graph, edges: &[EdgeRecord]) {
    let orphan = |graph: &Graph, id: usize| {
        graph
            .node(NodeId(id))
            .is_some_and(|node| node.kind().symbol().is_some() && node.resolved.is_none())
    };
    let orphans: Vec<usize> = graph
        .nodes()
        .filter(|node| node.kind().symbol().is_some() && node.resolved.is_none())
        .map(|node| node.id().number())
        .collect();
    for id in &orphans {
        let mut inputs: Vec<PinSpec> = Vec::new();
        let mut outputs: Vec<PinSpec> = Vec::new();
        for edge in edges {
            if edge.to.0 == *id && !inputs.iter().any(|spec| spec.pin == edge.to.1) {
                let known = graph
                    .node(NodeId(edge.from.0))
                    .filter(|_| !orphan(graph, edge.from.0))
                    .and_then(|node| node.output_type(edge.from.1));
                let ty = match known {
                    Some(ty) => ty,
                    None => assumed(edge.to.1),
                };
                inputs.push(PinSpec::named(edge.to.1, ty, PORT));
            }
            if edge.from.0 == *id && !outputs.iter().any(|spec| spec.pin == edge.from.1) {
                let known = graph
                    .node(NodeId(edge.to.0))
                    .filter(|_| !orphan(graph, edge.to.0))
                    .and_then(|node| node.input_type(edge.to.1));
                let ty = match known {
                    Some(ty) => ty,
                    None => assumed(edge.from.1),
                };
                outputs.push(PinSpec::named(edge.from.1, ty, PORT));
            }
        }
        if let Ok(node) = graph.node_mut(NodeId(*id)) {
            node.resolved = Some(Arc::new(Contract::resolved(TITLE, inputs, outputs)));
        }
    }
}
