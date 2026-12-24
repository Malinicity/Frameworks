//! What each line is code of, for a debugger that steps by node, and the uses
//! of macros and collapsed graphs a line was written through.

use super::{Line, Sites};
use crate::studio::build::Target;
use compiler::Part;
use debugger::{Operation, Operations};
use std::collections::BTreeMap;
use visual::document::GraphId;
use visual::graph::NodeId;

/// What one number stands for on every line.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum Named {
    Node(u128, GraphId, NodeId),
    State(u128, u32),
    Part(u128, Part),
}

#[derive(Default)]
struct Numbers(BTreeMap<Named, u32>);

impl Numbers {
    fn of(&mut self, named: Named) -> u32 {
        let next = number(self.0.len());
        *self.0.entry(named).or_insert(next)
    }
}

/// A count as a number: no compilation has as many nodes as would not fit.
fn number(count: usize) -> u32 {
    let Ok(number) = u32::try_from(count) else {
        return u32::MAX;
    };
    number
}

/// The uses a line was written through, outermost first. A line two expansions
/// wrote is taken as the first one's.
fn uses(line: &Line) -> impl Iterator<Item = (u128, GraphId, NodeId)> {
    let first = line.destinations.first().map(|held| held.expansion);
    let held = line.destinations.iter();
    let held = held.filter(move |held| held.invocation && Some(held.expansion) == first);
    held.map(|held| (held.document, held.graph, held.node))
}

impl Sites {
    /// The operation of every line that has one: its nodes, or the state or the
    /// part of a tree written there.
    pub(in crate::studio::run) fn operations(&self) -> Operations {
        let mut numbers = Numbers::default();
        let mut found = Operations::new();
        for (at, line) in &self.lines {
            let Some(name) = self.files.get(at.0) else {
                continue;
            };
            let mut nodes = Vec::new();
            match (self.states.get(at), self.parts.get(at)) {
                (Some(state), _) => {
                    let named = Named::State(state.document, u32::from(state.state));
                    nodes.push(numbers.of(named));
                }
                (None, Some(&Target::Part { document, part, .. })) => {
                    nodes.push(numbers.of(Named::Part(document, part)));
                }
                _ => {
                    for held in line.destinations.iter().filter(|held| !held.invocation) {
                        let named = Named::Node(held.document, held.graph, held.node);
                        let number = numbers.of(named);
                        if !nodes.contains(&number) {
                            nodes.push(number);
                        }
                    }
                }
            }
            if nodes.is_empty() {
                continue;
            }
            let through = uses(line)
                .map(|(document, graph, node)| numbers.of(Named::Node(document, graph, node)))
                .collect();
            let lines = found.entry(name.clone()).or_default();
            lines.insert(at.1, Operation { through, nodes });
        }
        found
    }

    /// The uses a line the debugger reports was written through, outermost
    /// first: as many as the stop there is inside of or at.
    fn through(&self, at: (usize, u32)) -> Vec<Target> {
        let line = self.lines.get(&at);
        let uses = line.into_iter().flat_map(uses);
        uses.map(|(document, graph, node)| Target::Node {
            document,
            graph,
            node,
        })
        .collect()
    }

    /// The use a stop at `at` is at, when it is not inside all of its line.
    pub(super) fn used_at(&self, at: (usize, u32)) -> Option<Target> {
        let (held, depth) = self.viewed()?;
        (held == at).then(|| self.through(at).get(depth).copied())?
    }

    /// The uses the stop at a line the debugger reports is inside of,
    /// outermost first.
    pub(in crate::studio::run) fn uses_around(&self, reported: &str, line: u32) -> Vec<Target> {
        let Some(file) = self.found(reported) else {
            return Vec::new();
        };
        let at = (file, line);
        let mut uses = self.through(at);
        if let Some((held, depth)) = self.viewed()
            && held == at
        {
            uses.truncate(depth);
        }
        uses
    }

    fn viewed(&self) -> Option<((usize, u32), usize)> {
        self.view.lock().ok().and_then(|held| *held)
    }

    /// Where the game is stopped now, and how many uses the stop is inside of
    /// when it is at one: what `targets` answers for that line. Every stop
    /// sets it anew.
    pub(in crate::studio::run) fn viewing(&self, at: Option<(&str, u32)>, depth: Option<usize>) {
        let found = at.and_then(|(file, line)| Some((self.found(file)?, line)));
        if let Ok(mut view) = self.view.lock() {
            *view = found.zip(depth);
        }
    }
}
