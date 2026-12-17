//! Definite assignment of one local variable over the body of its function,
//! including the graphs collapsed out of that body.
//!
//! The lattice has two values, "written on every path so far" and "not", and
//! a value only ever weakens. Each execution input is therefore revisited at
//! most once after it was first reached, and a collapsed graph is summarized
//! once per pair of tunnels, so the work is bounded by the size of the body.

use super::passage::Passages;
use crate::authoring::Authoring;
use crate::document::GraphId;
use crate::graph::{Endpoint, Graph, Kind, Node, NodeId, Pin, SymbolId, ValueType};
use crate::semantic::Access;
use std::collections::BTreeMap;

/// Whether the local is written on arrival at each execution input reached.
type Arrivals = BTreeMap<At, bool>;

/// An execution pin of a node, as an ordered key.
type At = (NodeId, Pin);

pub(super) struct Assignment<'a> {
    authoring: &'a Authoring,
    local: SymbolId,
    /// Whether every path through a collapsed graph, from one way in to one
    /// way out, writes the local.
    summaries: BTreeMap<(GraphId, Pin, Pin), bool>,
    graphs: BTreeMap<GraphId, Arrivals>,
    passages: Passages<'a>,
}

impl<'a> Assignment<'a> {
    pub fn of(authoring: &'a Authoring, local: SymbolId) -> Self {
        Self {
            authoring,
            local,
            passages: Passages::of(authoring),
            summaries: BTreeMap::new(),
            graphs: BTreeMap::new(),
        }
    }

    /// Whether the local is written on every path that arrives at `node` of
    /// `graph`. A node that execution does not reach has nothing to answer for.
    pub fn before(&mut self, graph: GraphId, node: NodeId) -> bool {
        let depth = self.authoring.symbols.macros.len();
        self.ensure(graph, depth);
        let Some(arrivals) = self.graphs.get(&graph) else {
            return true;
        };
        let mut at = arrivals.iter().filter(|((found, _), _)| *found == node);
        at.all(|(_, written)| *written)
    }

    fn ensure(&mut self, graph: GraphId, depth: usize) {
        if self.graphs.contains_key(&graph) {
            return;
        }
        let Some(session) = self.authoring.session(graph) else {
            return;
        };
        let content = session.graph();
        let symbols = &self.authoring.symbols;
        let parent = symbols
            .macro_of(graph)
            .and_then(|item| Some((item.id, item.parent?)));
        let mut seeds = Vec::new();
        match parent {
            // The body of the function: nothing is written when it is entered.
            None => {
                let Some(function) = symbols.function_of(graph) else {
                    return;
                };
                let entry = Kind::Entry(function.id);
                for node in content.nodes().filter(|node| node.kind() == entry) {
                    let exits = execution(node.outputs());
                    seeds.extend(exits.map(|pin| ((node.id(), pin), false)));
                }
            }
            // A collapsed graph is entered in the state its uses are reached in.
            Some((body, parent)) => {
                let Some(left) = depth.checked_sub(1) else {
                    return;
                };
                self.ensure(parent, left);
                let Some(outer) = self.graphs.get(&parent) else {
                    return;
                };
                let host = self.authoring.session(parent);
                let Some(inputs) = boundary(content, Kind::Inputs(body)) else {
                    return;
                };
                for ((node, pin), written) in outer {
                    let used = host.and_then(|session| session.graph().node(*node));
                    if used.is_some_and(|used| used.kind() == Kind::Expand(body)) {
                        seeds.push(((inputs, *pin), *written));
                    }
                }
            }
        }
        let arrivals = self.solve(content, seeds, depth);
        self.graphs.insert(graph, arrivals);
    }

    /// Propagate from `seeds`, each an execution output and the state it is
    /// left in.
    fn solve(&mut self, content: &Graph, mut pending: Vec<(At, bool)>, depth: usize) -> Arrivals {
        let mut leads: BTreeMap<At, Endpoint> = BTreeMap::new();
        for link in content.edges() {
            leads.insert((link.from.node, link.from.pin), link.to);
        }
        let mut arrivals = Arrivals::new();
        while let Some((output, written)) = pending.pop() {
            let Some(input) = leads.get(&output) else {
                continue;
            };
            let key = (input.node, input.pin);
            let known = arrivals.get(&key).copied();
            let state = known.map_or(written, |known| known && written);
            if known == Some(state) {
                continue;
            }
            arrivals.insert(key, state);
            let Some(node) = content.node(input.node) else {
                continue;
            };
            let ways = self.passages.ways_out(node.kind(), input.pin);
            let exits = execution(node.outputs());
            for exit in exits.filter(|pin| ways.as_ref().is_none_or(|w| w.contains(pin))) {
                let after = state
                    || match node.kind() {
                        Kind::Set(target) => target == self.local && self.stores(node),
                        Kind::Expand(used) => self.writes(used, input.pin, exit, depth),
                        _ => false,
                    };
                pending.push(((input.node, exit), after));
            }
        }
        arrivals
    }

    /// Whether `node`, a Set of the local, leaves a value in it.
    fn stores(&self, node: &Node) -> bool {
        let declared = self.authoring.symbols.variable(self.local);
        let writable = declared.is_some_and(|local| local.access != Access::ReadOnly);
        writable && node.incoming_from(Pin::Value).is_some()
    }

    /// Whether going through a use of `used`, in by `way_in` and out by
    /// `way_out`, writes the local. Only a collapsed graph can: a reusable
    /// macro does not see the locals of the function that uses it.
    fn writes(&mut self, used: SymbolId, way_in: Pin, way_out: Pin, depth: usize) -> bool {
        let Some(item) = self.authoring.symbols.expansion(used) else {
            return false;
        };
        let (Some(_), Some(left)) = (item.parent, depth.checked_sub(1)) else {
            return false;
        };
        let key = (item.graph, way_in, way_out);
        if let Some(known) = self.summaries.get(&key) {
            return *known;
        }
        let Some(session) = self.authoring.session(item.graph) else {
            return false;
        };
        let content = session.graph();
        let ends =
            boundary(content, Kind::Inputs(used)).zip(boundary(content, Kind::Outputs(used)));
        let Some((inputs, outputs)) = ends else {
            return false;
        };
        let arrivals = self.solve(content, Vec::from([((inputs, way_in), false)]), left);
        // A way out that is never reached from this way in constrains nothing.
        let written = arrivals.get(&(outputs, way_out)).copied() != Some(false);
        self.summaries.insert(key, written);
        written
    }
}

/// The variables whose value a node of `kind` hands to its consumer: what a
/// Get reads, and what a collapsed graph without execution reads to produce
/// its outputs, however deep.
pub(super) fn variables_read(authoring: &Authoring, kind: Kind) -> Vec<SymbolId> {
    let mut read = Vec::new();
    let mut kinds = Vec::from([kind]);
    let mut seen = Vec::new();
    while let Some(kind) = kinds.pop() {
        let used = match kind {
            Kind::Get(variable) => {
                read.push(variable);
                continue;
            }
            Kind::Expand(used) if !seen.contains(&used) => used,
            _ => continue,
        };
        seen.push(used);
        let item = authoring.symbols.expansion(used);
        let Some(item) = item.filter(|item| item.parent.is_some()) else {
            continue;
        };
        let Some(session) = authoring.session(item.graph) else {
            continue;
        };
        let content = session.graph();
        let Some(outputs) = boundary(content, Kind::Outputs(used)) else {
            continue;
        };
        let exit = content.node(outputs);
        if exit.is_some_and(|node| execution(node.inputs()).next().is_some()) {
            continue;
        }
        let mut feeding = Vec::from([outputs]);
        let mut next = 0;
        while let Some(at) = feeding.get(next).copied() {
            next += 1;
            for link in content.edges().filter(|link| link.to.node == at) {
                if !feeding.contains(&link.from.node) {
                    feeding.push(link.from.node);
                }
            }
        }
        let feeding = feeding.iter().filter_map(|id| content.node(*id));
        kinds.extend(feeding.map(Node::kind));
    }
    read
}

pub(super) fn execution(pins: &[crate::graph::PinSpec]) -> impl Iterator<Item = Pin> + '_ {
    let steps = pins.iter().filter(|spec| spec.ty == ValueType::Execution);
    steps.map(|spec| spec.pin)
}

pub(super) fn boundary(content: &Graph, kind: Kind) -> Option<NodeId> {
    let mut nodes = content.nodes();
    nodes.find(|node| node.kind() == kind).map(|node| node.id())
}
