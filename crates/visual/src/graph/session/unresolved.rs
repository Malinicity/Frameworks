//! Contracts for nodes whose declaration is absent from a stored document.
//!
//! Such a node is kept so that nothing is lost by opening and saving the file.
//! Its ports are the ones its stored connections mention; diagnostics report it.

use crate::graph::{Contract, EdgeRecord, Graph, NodeId, Pin, PinSpec, ValueType};
use std::sync::Arc;

const TITLE: &str = "Missing declaration";
const PORT: &str = "?";

/// The execution pins are named by the catalog. Every other pin carried data
/// of a type only the missing declaration knew, and no neighbour decides it.
fn stored(pin: Pin) -> PinSpec {
    let ty = match pin {
        Pin::Enter | Pin::Next => ValueType::Execution,
        _ => ValueType::Unknown,
    };
    PinSpec::named(pin, ty, PORT)
}

/// Give every node without a resolved declaration the ports its edges need.
pub(super) fn attach(graph: &mut Graph, edges: &[EdgeRecord]) {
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
                inputs.push(stored(edge.to.1));
            }
            if edge.from.0 == *id && !outputs.iter().any(|spec| spec.pin == edge.from.1) {
                outputs.push(stored(edge.from.1));
            }
        }
        if let Ok(node) = graph.node_mut(NodeId(*id)) {
            node.resolved = Some(Arc::new(Contract::resolved(TITLE, inputs, outputs)));
        }
    }
}
