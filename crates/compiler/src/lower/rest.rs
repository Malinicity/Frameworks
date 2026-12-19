//! What follows when a path ends.
//!
//! A path that leaves a sequence by any output but the last, or a loop by its
//! body, comes back to that node when it ends. What it comes back to is part
//! of where execution is: the same node reached with something else pending is
//! another block. Coming back is therefore a jump like any other, so a wait in
//! the middle carries it in what it captures and needs nothing of its own.

use super::frames::FrameId;
use std::collections::BTreeMap;
use visual::graph::{NodeId, Pin};

/// What is pending where execution is. The default is the end of the body.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct RestId(usize);

/// Coming back to `node` through `entry`, with `outer` pending there.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Rest {
    pub frame: FrameId,
    pub node: NodeId,
    pub entry: Pin,
    pub outer: RestId,
}

#[derive(Default)]
pub(super) struct Rests {
    items: Vec<Rest>,
    known: BTreeMap<Rest, RestId>,
}

impl Rests {
    pub fn make(&mut self, rest: Rest) -> RestId {
        if let Some(found) = self.known.get(&rest) {
            return *found;
        }
        self.items.push(rest);
        let id = RestId(self.items.len());
        self.known.insert(rest, id);
        id
    }

    pub fn get(&self, id: RestId) -> Option<Rest> {
        self.items.get(id.0.checked_sub(1)?).copied()
    }

    /// What is pending outside `node`, when coming back to it is pending in
    /// `id`, and how many steps it took to find out.
    pub fn outside(&self, id: RestId, frame: FrameId, node: NodeId) -> (Option<RestId>, usize) {
        let mut steps = 0;
        let mut at = id;
        while let Some(rest) = self.get(at) {
            steps += 1;
            if rest.frame == frame && rest.node == node {
                return (Some(rest.outer), steps);
            }
            at = rest.outer;
        }
        (None, steps)
    }
}
