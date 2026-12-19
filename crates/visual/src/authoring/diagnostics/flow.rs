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
mod pending;

use super::{Code, Diagnostic};
use crate::authoring::Authoring;
use crate::document::GraphId;
use crate::graph::{Flow as Deciding, Graph, Kind, Node, Pin, SymbolId};
use crate::semantic::{Command, Scope};
use assignment::{Assignment, execution, variables_read};
use dominance::Dominators;
use passage::Passages;

/// An execution input of a node, by the index of the node.
type Arrival = (usize, Pin);

/// The execution structure of a graph, over dense node indices.
struct Flow<'a> {
    nodes: Vec<&'a Node>,
    /// For each node, each execution output it can be left by and where that
    /// output leads.
    exits: Vec<Vec<(Pin, Option<Arrival>)>>,
    /// For each node, the nodes its data inputs read from.
    reads: Vec<Vec<(Pin, usize)>>,
    /// Whether the node takes part in execution at all.
    runs: Vec<bool>,
    roots: Vec<usize>,
    /// Nodes shaped like a root that execution of this graph does not start at.
    misplaced: Vec<usize>,
    reached: Vec<bool>,
    /// The execution inputs that execution arrives at, each once.
    entered: Vec<Arrival>,
}

impl<'a> Flow<'a> {
    /// The flow of `graph`, where `starts` tells which roots execution
    /// begins at.
    fn of(graph: &'a Graph, passages: &mut Passages<'_>, starts: impl Fn(Kind) -> bool) -> Self {
        let nodes: Vec<&Node> = graph.nodes().collect();
        let index = |id| nodes.binary_search_by_key(&id, |node| node.id()).ok();
        let mut exits: Vec<Vec<(Pin, Option<Arrival>)>> = nodes
            .iter()
            .map(|node| {
                let steps = execution(node.contract().outputs());
                steps.map(|pin| (pin, None)).collect()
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
                Some((_, arrival)) => *arrival = Some((to, link.to.pin)),
                None => {
                    if let Some(list) = reads.get_mut(to) {
                        list.push((link.to.pin, from));
                    }
                }
            }
        }
        let receives: Vec<bool> = nodes
            .iter()
            .map(|node| execution(node.contract().inputs()).next().is_some())
            .collect();
        let runs = receives
            .iter()
            .zip(&exits)
            .map(|(receives, exits)| *receives || !exits.is_empty())
            .collect();
        let shaped = receives.iter().zip(&exits).enumerate();
        // A timeline takes orders, and goes on by itself and not from them.
        let own = |index: usize| nodes.get(index).is_some_and(|node| node.kind().begins());
        let shaped = shaped
            .filter(|(index, (receives, exits))| !exits.is_empty() && (!**receives || own(*index)));
        let (roots, misplaced): (Vec<usize>, Vec<usize>) = shaped
            .map(|(index, _)| index)
            .partition(|index| nodes.get(*index).is_some_and(|node| starts(node.kind())));
        let mut flow = Self {
            reached: Vec::new(),
            entered: Vec::new(),
            nodes,
            exits,
            reads,
            runs,
            roots,
            misplaced,
        };
        flow.reach(passages);
        flow
    }

    fn targets(&self, node: usize) -> impl Iterator<Item = usize> {
        let exits = self.exits.get(node).into_iter().flatten();
        exits.filter_map(|(_, arrival)| arrival.map(|(target, _)| target))
    }

    /// Follow execution from the roots. A use of a graph is left only by the
    /// ways out that the ways in taken lead to, so its other exits are dropped
    /// and nothing downstream considers them.
    fn reach(&mut self, passages: &mut Passages<'_>) {
        let starts = self.roots.iter().map(|root| (*root, None)).collect();
        let walk = self.walk(passages, starts, |_, _| true);
        for (node, exits) in self.exits.iter_mut().enumerate() {
            if walk.reaches(node) {
                exits.retain(|(pin, _)| walk.left.contains(&(node, *pin)));
            }
        }
        self.reached = walk.reached;
        self.entered = walk.entered.into_iter().collect();
    }

    fn is_reached(&self, node: usize) -> bool {
        self.reached.get(node).copied() == Some(true)
    }

    fn kind(&self, node: usize) -> Option<Kind> {
        self.nodes.get(node).map(|node| node.kind())
    }

    /// Whether `node` has execution outputs at all, reachable or not.
    fn declares_exits(&self, node: usize) -> bool {
        let node = self.nodes.get(node);
        node.is_some_and(|node| execution(node.contract().outputs()).next().is_some())
    }

    /// Whether `source` ran before what `pin` of `node` gives is asked for.
    fn supplies(&self, before: &Dominators, source: usize, (node, pin): Arrival) -> bool {
        let order = match self.kind(node) {
            Some(Kind::Timeline(_)) => Command::taking(pin),
            _ => None,
        };
        // What an order takes is read where that order is given.
        let Some(order) = order.map(Command::pin) else {
            return before.strictly(source, node);
        };
        let mut all = self.exits.iter().enumerate();
        all.all(|(from, exits)| {
            let gives = exits.iter().any(|(_, at)| *at == Some((node, order)));
            let known = from == source || before.strictly(source, from);
            !gives || !self.is_reached(from) || known
        })
    }

    /// The nodes reached from which no path ever ends.
    fn stuck(&self) -> Vec<usize> {
        let mut back = vec![Vec::new(); self.nodes.len()];
        let mut pending = Vec::new();
        for (node, exits) in self.exits.iter().enumerate() {
            let begins = self.kind(node).is_some_and(Kind::begins);
            let ends = begins || exits.is_empty() || exits.iter().any(|(_, t)| t.is_none());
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
            Kind::Flow(flow) => flow.ends(Pin::Enter),
            _ => true,
        }
    }

    pub(super) fn check_flow(&self, id: GraphId, graph: &Graph, found: &mut Vec<Diagnostic>) {
        let owner = self.symbols.function_of(id).map(|function| function.id);
        let boundary = self.symbols.macro_of(id).map(|item| item.id);
        let mut passages = Passages::of(self);
        // A function of a class may also hold the handlers of its signals.
        let handles = owner
            .and_then(|function| self.symbols.function(function))
            .is_some_and(|function| function.runs_for().is_some());
        let flow = Flow::of(graph, &mut passages, |kind| match (owner, boundary) {
            (Some(function), _) => kind == Kind::Entry(function) || (handles && kind.begins()),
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
        // A path that ends with something pending goes on from there.
        let settled = flow.settled(&mut passages);
        let returning = flow.returning(&mut passages, |code, node, pin| {
            report(code, node, Some(pin));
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
            if matches!(flow.kind(node), Some(Kind::Flow(Deciding::Match(..)))) {
                let default = exits.iter().find(|(pin, _)| *pin == Pin::Fallback);
                if default.is_some_and(|(_, arrival)| arrival.is_none()) {
                    report(Code::UnhandledValue, node, Some(Pin::Fallback));
                }
            }
            if returns && settled.reaches(node) {
                let kind = flow.kind(node).filter(|_| !flow.declares_exits(node));
                if kind.is_some_and(|kind| self.strands(kind)) {
                    report(Code::FallThrough, node, None);
                }
                for (pin, arrival) in exits {
                    if arrival.is_none() && settled.left.contains(&(node, *pin)) {
                        report(Code::FallThrough, node, Some(*pin));
                    }
                }
            }
        }
        if returns {
            // A use that declares no ways out is reported above, as a whole.
            for (node, way_in) in &settled.entered {
                let kind = flow.kind(*node).filter(|_| flow.declares_exits(*node));
                if kind.is_some_and(|kind| passages.strands(kind, *way_in)) {
                    report(Code::FallThrough, *node, Some(*way_in));
                }
            }
        }
        for node in flow.stuck() {
            report(Code::EndlessLoop, node, None);
        }
        let dominators = Dominators::of(&flow);
        let symbols = &self.symbols;
        // The variables that start without a value and are answered for where
        // they are read, each with the finding a read of it may earn.
        let members = symbols.variables.iter();
        let members = members.filter(|variable| !matches!(variable.scope, Scope::Local(_)));
        let locals = function.into_iter().flat_map(|f| symbols.locals(f.id));
        let locals = locals.map(|local| (local, Code::UnassignedLocal));
        let members = members.map(|member| (member, Code::UnassignedMember));
        let mut unset: Vec<(SymbolId, Code, Assignment<'_>)> = locals
            .chain(members)
            .filter(|(variable, _)| variable.answered_where_read())
            .filter(|(variable, _)| !symbols.is_complete(&variable.default))
            .map(|(variable, code)| (variable.id, code, Assignment::of(self, variable.id)))
            .collect();
        for node in 0..flow.nodes.len() {
            if !flow.is_reached(node) {
                continue;
            }
            for (pin, source) in flow.sources(node) {
                // The values of a timeline are those of where it is, always.
                let produced = flow.runs.get(source).copied() == Some(true)
                    && !matches!(flow.kind(source), Some(Kind::Timeline(_)));
                // What a loop over a collection gives is there only in its body.
                let each = matches!(flow.kind(source), Some(Kind::Flow(Deciding::Each(_))));
                let gone = each
                    && returning
                        .iter()
                        .any(|(held, outside)| *held == source && outside.reaches(node));
                if produced && (gone || !flow.supplies(&dominators, source, (node, pin))) {
                    report(Code::UnavailableValue, node, Some(pin));
                }
                let (Some(reader), Some(origin)) = (flow.nodes.get(node), flow.nodes.get(source))
                else {
                    continue;
                };
                for read in variables_read(self, origin) {
                    let tracked = unset.iter_mut().find(|(v, ..)| *v == read.variable);
                    // A read that names its object is not shown by what this
                    // instance wrote.
                    if let Some((_, code, state)) = tracked
                        && !(read.own && state.before(id, reader.id()))
                    {
                        report(*code, node, Some(pin));
                        break;
                    }
                }
            }
        }
    }
}
