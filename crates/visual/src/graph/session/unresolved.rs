//! Contracts for nodes whose declaration is absent from a stored document.
//!
//! Such a node is kept so that nothing is lost by opening and saving the file.
//! Its ports are the ones its stored connections mention; diagnostics report it.

use crate::graph::{Contract, EdgeRecord, Graph, Kind, Node, NodeId, Pin, PinSpec, ValueType};
use std::sync::Arc;

const TITLE: &str = "Missing declaration";
const PORT: &str = "?";

/// The execution pins of the catalog keep their meaning, and a pin connected
/// to a known execution pin is one too. Every other pin carried data of a type
/// only the missing declaration knew, and no neighbour decides it. Only
/// execution brings several connections to one input, so a stored input that
/// several reach is execution, and so are the outputs that reach it.
fn stored(pin: Pin, opposite: Option<ValueType>, joined: bool) -> PinSpec {
    let ty = match pin {
        Pin::Enter | Pin::Next => ValueType::Execution,
        _ if joined || opposite == Some(ValueType::Execution) => ValueType::Execution,
        _ => ValueType::Unknown,
    };
    PinSpec::named(pin, ty, PORT)
}

/// Whether the document says what the ports of `node` are.
fn is_known(node: &Node) -> bool {
    node.resolved.is_some() && !matches!(node.kind(), Kind::Unknown(_))
}

/// Give every node without a resolved declaration the ports its edges need.
pub(super) fn attach(graph: &mut Graph, edges: &[EdgeRecord]) {
    let orphans: Vec<usize> = graph
        .nodes()
        .filter(|node| node.kind().is_resolved() && !is_known(node))
        .map(|node| node.id().number())
        .collect();
    if orphans.is_empty() {
        return;
    }
    let data = |ty: Option<ValueType>| {
        ty.is_some_and(|ty| !matches!(ty, ValueType::Execution | ValueType::Unknown))
    };
    // A neighbour that is known to carry data outweighs the number of arrivals.
    let joined = |to: (usize, Pin)| {
        let target = graph.node(NodeId(to.0));
        let mut arrivals = edges.iter().filter(|edge| edge.to == to);
        let feeds = |edge: &EdgeRecord| {
            let source = graph.node(NodeId(edge.from.0));
            source.and_then(|node| node.output_type(edge.from.1))
        };
        !data(target.and_then(|node| node.input_type(to.1)))
            && !arrivals.clone().any(|edge| data(feeds(edge)))
            && arrivals.nth(1).is_some()
    };
    let mut ports = Vec::new();
    for id in &orphans {
        let mut inputs: Vec<PinSpec> = Vec::new();
        let mut outputs: Vec<PinSpec> = Vec::new();
        for edge in edges {
            let node = |index: usize| graph.node(NodeId(index));
            if edge.to.0 == *id && !inputs.iter().any(|spec| spec.pin == edge.to.1) {
                let opposite = node(edge.from.0).and_then(|from| from.output_type(edge.from.1));
                inputs.push(stored(edge.to.1, opposite, joined(edge.to)));
            }
            if edge.from.0 == *id && !outputs.iter().any(|spec| spec.pin == edge.from.1) {
                let opposite = node(edge.to.0).and_then(|to| to.input_type(edge.to.1));
                outputs.push(stored(edge.from.1, opposite, joined(edge.to)));
            }
        }
        ports.push((inputs, outputs));
    }
    // Contracts are assigned only after every neighbour has been consulted, so
    // the result does not depend on the order of the orphans.
    for (id, (inputs, outputs)) in orphans.into_iter().zip(ports) {
        if let Ok(node) = graph.node_mut(NodeId(id)) {
            let held = node.resolved.take();
            let title = held.as_deref().map_or(TITLE, Contract::title);
            let contract = Contract::missing(title, inputs, outputs);
            node.resolved = Some(Arc::new(contract));
        }
    }
}
