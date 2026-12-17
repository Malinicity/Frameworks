//! Findings about the execution paths of one graph.
//!
//! Execution starts at a root: a node with execution outputs and no execution
//! input, such as an Entry, a Handler or the Inputs of a macro. From the roots
//! this determines what is reachable, which paths end where they must not,
//! which loops cannot be left, and whether a value or a local variable is
//! available where it is read. Nothing is executed.

mod dominance;

use super::{Code, Diagnostic};
use crate::authoring::Authoring;
use crate::document::GraphId;
use crate::graph::{Graph, Kind, Literal, Node, Pin, SymbolId, ValueType};
use dominance::Dominators;

/// The execution structure of a graph, over dense node indices.
struct Flow<'a> {
    nodes: Vec<&'a Node>,
    /// For each node, each execution output and where it leads.
    exits: Vec<Vec<(Pin, Option<usize>)>>,
    /// For each node, the nodes its data inputs read from.
    reads: Vec<Vec<(Pin, usize)>>,
    /// Whether the node takes part in execution at all.
    runs: Vec<bool>,
    roots: Vec<usize>,
    reached: Vec<bool>,
}

impl<'a> Flow<'a> {
    fn of(graph: &'a Graph) -> Self {
        let nodes: Vec<&Node> = graph.nodes().collect();
        let index = |id| nodes.binary_search_by_key(&id, |node| node.id()).ok();
        let mut exits: Vec<Vec<(Pin, Option<usize>)>> = nodes
            .iter()
            .map(|node| {
                let outputs = node.contract().outputs().iter();
                let steps = outputs.filter(|spec| spec.ty == ValueType::Execution);
                steps.map(|spec| (spec.pin, None)).collect()
            })
            .collect();
        let mut reads = vec![Vec::new(); nodes.len()];
        for link in graph.edges() {
            let (Some(from), Some(to)) = (index(link.from.node), index(link.to.node)) else {
                continue;
            };
            let exit = exits
                .get_mut(from)
                .and_then(|list| list.iter_mut().find(|(pin, _)| *pin == link.from.pin));
            match exit {
                Some((_, target)) => *target = Some(to),
                None => {
                    if let Some(list) = reads.get_mut(to) {
                        list.push((link.to.pin, from));
                    }
                }
            }
        }
        let entered: Vec<bool> = nodes
            .iter()
            .map(|node| {
                let inputs = node.contract().inputs();
                inputs.iter().any(|spec| spec.ty == ValueType::Execution)
            })
            .collect();
        let runs = entered
            .iter()
            .zip(&exits)
            .map(|(entered, exits)| *entered || !exits.is_empty())
            .collect();
        let roots = entered
            .iter()
            .zip(&exits)
            .enumerate()
            .filter(|(_, (entered, exits))| !**entered && !exits.is_empty())
            .map(|(index, _)| index)
            .collect();
        let mut flow = Self {
            reached: vec![false; nodes.len()],
            nodes,
            exits,
            reads,
            runs,
            roots,
        };
        flow.reach();
        flow
    }

    fn targets(&self, node: usize) -> impl Iterator<Item = usize> {
        let exits = self.exits.get(node).into_iter().flatten();
        exits.filter_map(|(_, target)| *target)
    }

    fn reach(&mut self) {
        let mut pending = self.roots.clone();
        let mut reached = vec![false; self.nodes.len()];
        while let Some(node) = pending.pop() {
            match reached.get_mut(node) {
                Some(seen) if !*seen => *seen = true,
                _ => continue,
            }
            pending.extend(self.targets(node));
        }
        self.reached = reached;
    }

    fn is_reached(&self, node: usize) -> bool {
        self.reached.get(node).copied() == Some(true)
    }

    fn kind(&self, node: usize) -> Option<Kind> {
        self.nodes.get(node).map(|node| node.kind())
    }

    /// The nodes reached from which no path ever ends.
    fn stuck(&self) -> Vec<usize> {
        let mut back = vec![Vec::new(); self.nodes.len()];
        let mut pending = Vec::new();
        for (node, exits) in self.exits.iter().enumerate() {
            let ends = exits.is_empty() || exits.iter().any(|(_, t)| t.is_none());
            if ends {
                pending.push(node);
            }
            for target in self.targets(node) {
                if let Some(list) = back.get_mut(target) {
                    list.push(node);
                }
            }
        }
        let mut finishes = vec![false; self.nodes.len()];
        while let Some(node) = pending.pop() {
            match finishes.get_mut(node) {
                Some(seen) if !*seen => *seen = true,
                _ => continue,
            }
            pending.extend(back.get(node).into_iter().flatten());
        }
        let all = finishes.iter().enumerate();
        all.filter(|(node, ends)| !**ends && self.is_reached(*node))
            .map(|(node, _)| node)
            .collect()
    }

    /// Every node whose value `node` reads, directly or through nodes that do
    /// not take part in execution, with the input of `node` it arrives at.
    fn sources(&self, node: usize) -> Vec<(Pin, usize)> {
        let mut found = Vec::new();
        let mut seen = Vec::new();
        let mut pending: Vec<(Pin, usize)> = self
            .reads
            .get(node)
            .cloned()
            .into_iter()
            .flatten()
            .collect();
        while let Some((pin, source)) = pending.pop() {
            if seen.contains(&(pin, source)) {
                continue;
            }
            seen.push((pin, source));
            found.push((pin, source));
            if self.runs.get(source).copied() == Some(false) {
                let further = self.reads.get(source).into_iter().flatten();
                pending.extend(further.map(|(_, deeper)| (pin, *deeper)));
            }
        }
        found
    }

    /// For each node, whether `local` has been written on every path that
    /// arrives at it.
    fn assigned(&self, local: SymbolId) -> Vec<bool> {
        let mut before = vec![true; self.nodes.len()];
        let mut pending = Vec::new();
        for root in &self.roots {
            if let Some(state) = before.get_mut(*root) {
                *state = false;
            }
            pending.push(*root);
        }
        let mut visited = vec![false; self.nodes.len()];
        while let Some(node) = pending.pop() {
            if let Some(seen) = visited.get_mut(node) {
                *seen = true;
            }
            let writes = self.kind(node) == Some(Kind::Set(local));
            let after = writes || before.get(node).copied() == Some(true);
            for target in self.targets(node) {
                let fresh = visited.get(target).copied() == Some(false);
                let Some(state) = before.get_mut(target) else {
                    continue;
                };
                let weakened = *state && !after;
                if weakened {
                    *state = false;
                }
                if weakened || fresh {
                    pending.push(target);
                }
            }
        }
        before
    }
}

impl Authoring {
    pub(super) fn check_flow(&self, id: GraphId, graph: &Graph, found: &mut Vec<Diagnostic>) {
        let flow = Flow::of(graph);
        if flow.roots.is_empty() {
            return;
        }
        let mut report = |code, node: usize, pin: Option<Pin>| {
            if let Some(node) = flow.nodes.get(node) {
                found.push(Diagnostic {
                    code,
                    graph: id,
                    node: Some(node.id()),
                    pin,
                    symbol: node.kind().symbol(),
                });
            }
        };
        let home = self.symbols.home(id);
        let function = self.symbols.function_of(home);
        // Reachability is a claim about a body: in a free graph a node may be
        // waiting for an event that has not been placed yet. A body without
        // any Return is reported once, by FW0008, not at every open end.
        let body = function.is_some() || self.symbols.macro_of(id).is_some();
        let returns = self.symbols.function_of(id).is_some_and(|declared| {
            let exit = Kind::Return(declared.id);
            !declared.outputs.is_empty() && flow.nodes.iter().any(|n| n.kind() == exit)
        });
        for (node, exits) in flow.exits.iter().enumerate() {
            if flow.runs.get(node).copied() != Some(true) {
                continue;
            }
            if !flow.is_reached(node) {
                if !body {
                    continue;
                }
                match flow.kind(node) {
                    Some(Kind::Return(_)) => report(Code::IsolatedReturn, node, None),
                    _ => report(Code::UnreachableNode, node, None),
                }
                continue;
            }
            if returns {
                for (pin, target) in exits {
                    if target.is_none() {
                        report(Code::FallThrough, node, Some(*pin));
                    }
                }
            }
        }
        for node in flow.stuck() {
            report(Code::EndlessLoop, node, None);
        }
        let dominators = Dominators::of(&flow);
        let locals: Vec<(SymbolId, Vec<bool>)> = match function {
            Some(function) if function.graph == id => self
                .symbols
                .locals(function.id)
                .filter(|local| matches!(local.default, Literal::Absent(_)))
                .map(|local| (local.id, flow.assigned(local.id)))
                .collect(),
            _ => Vec::new(),
        };
        for node in 0..flow.nodes.len() {
            if !flow.is_reached(node) {
                continue;
            }
            for (pin, source) in flow.sources(node) {
                let produced = flow.runs.get(source).copied() == Some(true);
                if produced && !dominators.strictly(source, node) {
                    report(Code::UnavailableValue, node, Some(pin));
                }
                let Some(Kind::Get(read)) = flow.kind(source) else {
                    continue;
                };
                let state = locals.iter().find(|(local, _)| *local == read);
                if state.is_some_and(|(_, before)| before.get(node).copied() == Some(false)) {
                    report(Code::UnassignedLocal, node, Some(pin));
                }
            }
        }
    }
}
