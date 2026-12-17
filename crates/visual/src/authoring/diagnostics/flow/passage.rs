//! Whether execution that enters a use of a reusable macro comes out of it
//! again.
//!
//! A use declares its ways out, but only the body of the macro says which of
//! them a given way in leads to, and whether some path ends before reaching
//! any. Each pair of graph and way in is followed once. Nothing is executed.

use super::assignment::{boundary, execution};
use crate::authoring::Authoring;
use crate::graph::{Endpoint, Kind, NodeId, Pin, SymbolId};
use std::collections::{BTreeMap, BTreeSet};

/// What entering a graph by one way in leads to.
#[derive(Clone, Default)]
struct Passage {
    /// Some path ends inside.
    strands: bool,
    /// The ways out that some path reaches.
    ways_out: Vec<Pin>,
}

pub(super) struct Passages<'a> {
    authoring: &'a Authoring,
    known: BTreeMap<(SymbolId, Pin), Passage>,
}

impl<'a> Passages<'a> {
    pub fn of(authoring: &'a Authoring) -> Self {
        Self {
            authoring,
            known: BTreeMap::new(),
        }
    }

    /// Whether a node of `kind`, entered by `way_in`, is a use of a reusable
    /// macro inside which some path ends. A collapsed graph is part of the
    /// body that holds it, and its open ends are reported where they are.
    pub fn strands(&mut self, kind: Kind, way_in: Pin) -> bool {
        let Kind::Expand(used) = kind else {
            return false;
        };
        let item = self.authoring.symbols.expansion(used);
        if item.is_none_or(|item| item.parent.is_some()) {
            return false;
        }
        let depth = self.authoring.symbols.macros.len();
        let passage = self.through(used, way_in, depth);
        passage.is_some_and(|passage| passage.strands)
    }

    /// The ways out that a node of `kind` can be left by after being entered
    /// by `way_in`. `None` when it is not a use of a graph that can be
    /// followed, and every declared way out has to be assumed.
    pub fn ways_out(&mut self, kind: Kind, way_in: Pin) -> Option<Vec<Pin>> {
        let Kind::Expand(used) = kind else {
            return None;
        };
        let depth = self.authoring.symbols.macros.len();
        let passage = self.through(used, way_in, depth)?;
        Some(passage.ways_out)
    }

    fn through(&mut self, used: SymbolId, way_in: Pin, depth: usize) -> Option<Passage> {
        if let Some(known) = self.known.get(&(used, way_in)) {
            return Some(known.clone());
        }
        let passage = self.follow(used, way_in, depth)?;
        self.known.insert((used, way_in), passage.clone());
        Some(passage)
    }

    fn follow(&mut self, used: SymbolId, way_in: Pin, depth: usize) -> Option<Passage> {
        let left = depth.checked_sub(1)?;
        let item = self.authoring.symbols.expansion(used)?;
        let content = self.authoring.session(item.graph)?.graph();
        let inputs = boundary(content, Kind::Inputs(used))?;
        let mut leads: BTreeMap<(NodeId, Pin), Endpoint> = BTreeMap::new();
        for link in content.edges() {
            leads.insert((link.from.node, link.from.pin), link.to);
        }
        let mut passage = Passage::default();
        let mut pending = Vec::from([(inputs, way_in)]);
        let mut entered = BTreeSet::new();
        while let Some(output) = pending.pop() {
            let Some(input) = leads.get(&output) else {
                passage.strands = true;
                continue;
            };
            if !entered.insert((input.node, input.pin)) {
                continue;
            }
            let Some(node) = content.node(input.node) else {
                continue;
            };
            match node.kind() {
                Kind::Outputs(body) if body == used => {
                    if !passage.ways_out.contains(&input.pin) {
                        passage.ways_out.push(input.pin);
                    }
                }
                Kind::Expand(inner) => match self.through(inner, input.pin, left) {
                    Some(inside) => {
                        passage.strands |= inside.strands;
                        let onward = inside.ways_out.into_iter();
                        pending.extend(onward.map(|pin| (input.node, pin)));
                    }
                    // A macro that cannot be followed is reported as missing,
                    // not as open.
                    None => {
                        let exits = execution(node.outputs());
                        pending.extend(exits.map(|pin| (input.node, pin)));
                    }
                },
                _ => {
                    let before = pending.len();
                    let exits = execution(node.outputs());
                    pending.extend(exits.map(|pin| (input.node, pin)));
                    passage.strands |= pending.len() == before;
                }
            }
        }
        Some(passage)
    }
}
