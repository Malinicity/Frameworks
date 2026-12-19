//! What is pending where execution is: a path that leaves a sequence or a loop
//! through an output that comes back to it has not ended when it ends.
//!
//! Each question is a walk over the graph that stays out of some outputs, so
//! none of them keeps a stack of what is pending.

use super::passage::Passages;
use super::{Arrival, Code, Flow};
use crate::graph::Pin;
use std::collections::BTreeSet;

/// What execution gets to.
pub(super) struct Walk {
    pub reached: Vec<bool>,
    /// The execution inputs arrived at.
    pub entered: BTreeSet<Arrival>,
    /// The execution outputs left by.
    pub left: BTreeSet<Arrival>,
}

impl Walk {
    pub fn reaches(&self, node: usize) -> bool {
        self.reached.get(node).copied() == Some(true)
    }
}

impl Flow<'_> {
    /// Follow execution from `pending`, each a node and the input it is
    /// entered by, staying out of the outputs that `admits` refuses.
    pub(super) fn walk(
        &self,
        passages: &mut Passages<'_>,
        mut pending: Vec<(usize, Option<Pin>)>,
        admits: impl Fn(usize, Pin) -> bool,
    ) -> Walk {
        let mut walk = Walk {
            reached: vec![false; self.nodes.len()],
            entered: BTreeSet::new(),
            left: BTreeSet::new(),
        };
        while let Some((node, way_in)) = pending.pop() {
            if way_in.is_some_and(|pin| !walk.entered.insert((node, pin))) {
                continue;
            }
            if let Some(seen) = walk.reached.get_mut(node) {
                *seen = true;
            }
            let ways = way_in.zip(self.kind(node));
            let ways = ways.and_then(|(pin, kind)| passages.ways_out(kind, pin));
            let exits = self.exits.get(node).into_iter().flatten();
            for (pin, arrival) in exits {
                let taken = ways.as_ref().is_none_or(|ways| ways.contains(pin));
                if !taken || !admits(node, *pin) || !walk.left.insert((node, *pin)) {
                    continue;
                }
                pending.extend(arrival.map(|(target, pin)| (target, Some(pin))));
            }
        }
        walk
    }

    /// Whether what follows `out` of `node` comes back to it.
    fn holds(&self, node: usize, out: Pin) -> bool {
        self.kind(node).is_some_and(|kind| kind.holds(out))
    }

    fn starts(&self) -> Vec<(usize, Option<Pin>)> {
        self.roots.iter().map(|root| (*root, None)).collect()
    }

    /// What is reached with nothing pending: a path that ends there ends the
    /// body.
    pub(super) fn settled(&self, passages: &mut Passages<'_>) -> Walk {
        self.walk(passages, self.starts(), |node, out| !self.holds(node, out))
    }

    /// The nodes whose outputs come back to them, with what is reached
    /// without coming through those outputs, and what is wrong with the wires
    /// that arrive at them: one from inside that begins the node again, or one
    /// from outside that leaves or continues it.
    pub(super) fn returning(
        &self,
        passages: &mut Passages<'_>,
        mut wrong: impl FnMut(Code, usize, Pin),
    ) -> Vec<(usize, Walk)> {
        let mut found = Vec::new();
        for node in 0..self.nodes.len() {
            let Some(kind) = self.kind(node) else {
                continue;
            };
            if !kind.returns() || !self.is_reached(node) {
                continue;
            }
            let exits = self.exits.get(node).into_iter().flatten();
            let held = exits.filter(|(pin, _)| kind.holds(*pin));
            let inside = held.filter_map(|(_, arrival)| *arrival);
            let inside = inside.map(|(target, pin)| (target, Some(pin))).collect();
            let inside = self.walk(passages, inside, |at, _| at != node);
            if inside.entered.contains(&(node, Pin::Enter)) {
                wrong(Code::Reentry, node, Pin::Enter);
            }
            let starts = self.starts();
            let outside = self.walk(passages, starts, |at, out| at != node || !kind.holds(out));
            for pin in [Pin::Break, Pin::Continue] {
                if outside.entered.contains(&(node, pin)) {
                    wrong(Code::OutsideLoop, node, pin);
                }
            }
            found.push((node, outside));
        }
        found
    }
}
