//! Definite assignment of one variable that has no default, over the graphs
//! that can read it: for a local, the body of its function and what is
//! collapsed out of it; for a private member, every graph of the document.
//!
//! The lattice has two values, "written on every path so far" and "not", and
//! a value only ever weakens. Each execution input is therefore revisited at
//! most once after it was first reached, and a graph that is gone through is
//! summarized once per pair of tunnels, so the work is bounded by the size of
//! what is analyzed. A call is not looked into: what a function writes does
//! not count for its caller.

use super::passage::Passages;
use crate::authoring::Authoring;
use crate::document::GraphId;
use crate::graph::{Endpoint, Graph, Kind, Node, NodeId, Pin, SymbolId, ValueType};
use crate::semantic::{Access, Scope};
use std::collections::BTreeMap;

/// Whether the variable is written on arrival at each execution input reached.
type Arrivals = BTreeMap<At, bool>;

/// An execution pin of a node, as an ordered key.
type At = (NodeId, Pin);

pub(super) struct Assignment<'a> {
    authoring: &'a Authoring,
    variable: SymbolId,
    member: bool,
    /// Whether every path through a graph that is gone through, from one way
    /// in to one way out, writes the variable.
    summaries: BTreeMap<(GraphId, Pin, Pin), bool>,
    graphs: BTreeMap<GraphId, Arrivals>,
    passages: Passages<'a>,
}

impl<'a> Assignment<'a> {
    pub fn of(authoring: &'a Authoring, variable: SymbolId) -> Self {
        let declared = authoring.symbols.variable(variable);
        Self {
            authoring,
            variable,
            member: declared.is_some_and(|found| !matches!(found.scope, Scope::Local(_))),
            passages: Passages::of(authoring),
            summaries: BTreeMap::new(),
            graphs: BTreeMap::new(),
        }
    }

    /// Whether the variable is written on every path that arrives at `node`
    /// of `graph`. A node that execution does not reach has nothing to answer
    /// for.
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
            // Nothing is written when a body is entered. A member is also read
            // by the handlers of a free graph and inside a reusable macro,
            // which start with nothing written either; a local is in scope in
            // neither.
            None => {
                let start = match (symbols.function_of(graph), symbols.macro_of(graph)) {
                    (Some(function), _) => Some(Kind::Entry(function.id)),
                    (None, Some(body)) if self.member => Some(Kind::Inputs(body.id)),
                    (None, None) if self.member => None,
                    _ => return,
                };
                let roots = content.nodes().filter(|node| match start {
                    Some(kind) => node.kind() == kind,
                    None => execution(node.inputs()).next().is_none(),
                });
                for node in roots {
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
                        Kind::Set(target) => target == self.variable && self.stores(node),
                        Kind::Expand(used) => self.writes(used, input.pin, exit, depth),
                        _ => false,
                    };
                pending.push(((input.node, exit), after));
            }
        }
        arrivals
    }

    /// Whether `node`, a Set of the variable, leaves a value in it.
    fn stores(&self, node: &Node) -> bool {
        let declared = self.authoring.symbols.variable(self.variable);
        let writable = declared.is_some_and(|local| local.access != Access::ReadOnly);
        let own = node.incoming_from(Pin::Target).is_none();
        writable && own && node.incoming_from(Pin::Value).is_some()
    }

    /// Whether going through a use of `used`, in by `way_in` and out by
    /// `way_out`, writes the variable. Both a collapsed graph and a reusable
    /// macro can write a member; only a collapsed graph sees a local.
    fn writes(&mut self, used: SymbolId, way_in: Pin, way_out: Pin, depth: usize) -> bool {
        let Some(item) = self.authoring.symbols.expansion(used) else {
            return false;
        };
        let seen = self.member || item.parent.is_some();
        let (true, Some(left)) = (seen, depth.checked_sub(1)) else {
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

/// A variable that a value comes from.
pub(super) struct Read {
    pub variable: SymbolId,
    /// Whether it is the variable of the running instance. A read that names
    /// its object, through a connected target, reads one this analysis does
    /// not follow: what the running instance wrote says nothing about it.
    pub own: bool,
}

/// The variables whose value `node` hands to its consumer: what a Get reads,
/// and what a macro or collapsed graph without execution reads to produce its
/// outputs, however deep.
pub(super) fn variables_read<'a>(authoring: &'a Authoring, node: &'a Node) -> Vec<Read> {
    let mut read = Vec::new();
    let mut nodes = Vec::from([node]);
    let mut seen = Vec::new();
    while let Some(node) = nodes.pop() {
        let used = match node.kind() {
            Kind::Get(variable) => {
                let own = node.incoming_from(Pin::Target).is_none();
                read.push(Read { variable, own });
                continue;
            }
            Kind::Expand(used) if !seen.contains(&used) => used,
            _ => continue,
        };
        seen.push(used);
        let item = authoring.symbols.expansion(used);
        let Some(item) = item else {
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
        nodes.extend(feeding.iter().filter_map(|id| content.node(*id)));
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
