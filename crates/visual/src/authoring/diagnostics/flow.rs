//! Findings about the execution paths of one graph.
//!
//! Execution starts at a root: a node with execution outputs and no execution
//! input, such as an Entry, a Handler or the Inputs of a macro. From the roots
//! this determines what is reachable, which paths end where they must not,
//! which loops cannot be left, and whether a value or a local variable is
//! available where it is read. Nothing is executed.

mod assignment;
mod dominance;
mod passage;

use super::{Code, Diagnostic};
use crate::authoring::Authoring;
use crate::document::GraphId;
use crate::graph::{Graph, Kind, Node, Pin, SymbolId, ValueType};
use assignment::{Assignment, variables_read};
use dominance::Dominators;
use passage::Passages;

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
    /// Nodes shaped like a root that execution of this graph does not start at.
    misplaced: Vec<usize>,
    reached: Vec<bool>,
}

impl<'a> Flow<'a> {
    /// The flow of `graph`, where `starts` tells which roots execution
    /// begins at.
    fn of(graph: &'a Graph, starts: impl Fn(Kind) -> bool) -> Self {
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
        let shaped = entered.iter().zip(&exits).enumerate();
        let shaped = shaped.filter(|(_, (entered, exits))| !**entered && !exits.is_empty());
        let (roots, misplaced): (Vec<usize>, Vec<usize>) = shaped
            .map(|(index, _)| index)
            .partition(|index| nodes.get(*index).is_some_and(|node| starts(node.kind())));
        let mut flow = Self {
            reached: vec![false; nodes.len()],
            nodes,
            exits,
            reads,
            runs,
            roots,
            misplaced,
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

    /// The execution inputs that execution arrives at, each once.
    fn entered(&self, graph: &Graph) -> Vec<(usize, Pin)> {
        let index = |id| self.nodes.binary_search_by_key(&id, |node| node.id()).ok();
        let mut entered = Vec::new();
        for link in graph.edges() {
            let (Some(from), Some(to)) = (index(link.from.node), index(link.to.node)) else {
                continue;
            };
            let mut exits = self.exits.get(from).into_iter().flatten();
            let steps = exits.any(|(pin, _)| *pin == link.from.pin);
            let arrival = (to, link.to.pin);
            if steps && self.is_reached(from) && !entered.contains(&arrival) {
                entered.push(arrival);
            }
        }
        entered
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
}

impl Authoring {
    /// Whether reaching a node of `kind` that has no execution outputs ends a
    /// function without returning. A Return does return, and the end of a
    /// collapsed graph, or a use of one, is judged by what it holds.
    fn strands(&self, kind: Kind) -> bool {
        match kind {
            Kind::Return(_) | Kind::Outputs(_) => false,
            Kind::Expand(used) => {
                let item = self.symbols.expansion(used);
                item.is_none_or(|item| item.parent.is_none())
            }
            _ => true,
        }
    }

    pub(super) fn check_flow(&self, id: GraphId, graph: &Graph, found: &mut Vec<Diagnostic>) {
        let owner = self.symbols.function_of(id).map(|function| function.id);
        let boundary = self.symbols.macro_of(id).map(|item| item.id);
        let flow = Flow::of(graph, |kind| match (owner, boundary) {
            (Some(function), _) => kind == Kind::Entry(function),
            (None, Some(body)) => kind == Kind::Inputs(body),
            (None, None) => true,
        });
        // Reachability is a claim about a body: in a free graph a node may be
        // waiting for an event that has not been placed yet.
        let body = owner.is_some() || boundary.is_some();
        if flow.roots.is_empty() && !body {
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
        for node in &flow.misplaced {
            report(Code::MisplacedRoot, *node, None);
        }
        let home = self.symbols.home(id);
        let function = self.symbols.function_of(home);
        // A collapsed graph is part of the body it was collapsed in, so a path
        // that ends inside it ends the function. A body without any Return is
        // reported once, by FW0008, not at every open end.
        let returns = function.is_some_and(|declared| {
            let exit = Kind::Return(declared.id);
            let holds = self
                .session(home)
                .is_some_and(|session| session.graph().nodes().any(|node| node.kind() == exit));
            !declared.outputs.is_empty() && holds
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
                if exits.is_empty() && flow.kind(node).is_some_and(|kind| self.strands(kind)) {
                    report(Code::FallThrough, node, None);
                }
                for (pin, target) in exits {
                    if target.is_none() {
                        report(Code::FallThrough, node, Some(*pin));
                    }
                }
            }
        }
        if returns {
            // A use without ways out is reported above, as a whole.
            let mut passages = Passages::of(self);
            for (node, way_in) in flow.entered(graph) {
                let leaves = flow.exits.get(node).is_some_and(|exits| !exits.is_empty());
                let kind = flow.kind(node).filter(|_| leaves);
                if kind.is_some_and(|kind| passages.strands(kind, way_in)) {
                    report(Code::FallThrough, node, Some(way_in));
                }
            }
        }
        for node in flow.stuck() {
            report(Code::EndlessLoop, node, None);
        }
        let dominators = Dominators::of(&flow);
        let mut locals: Vec<(SymbolId, Assignment<'_>)> = match function {
            Some(function) => self
                .symbols
                .locals(function.id)
                .filter(|local| !self.symbols.is_complete(&local.default))
                .map(|local| (local.id, Assignment::of(self, local.id)))
                .collect(),
            None => Vec::new(),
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
                let (Some(reader), Some(kind)) = (flow.nodes.get(node), flow.kind(source)) else {
                    continue;
                };
                for read in variables_read(self, kind) {
                    let state = locals.iter_mut().find(|(local, _)| *local == read);
                    if state.is_some_and(|(_, state)| !state.before(id, reader.id())) {
                        report(Code::UnassignedLocal, node, Some(pin));
                        break;
                    }
                }
            }
        }
    }
}
