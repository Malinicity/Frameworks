//! The one traversal of the project graph: breadth first, so the chain by which
//! something is reached is a shortest one, within a depth and a count.

use super::{Link, ProjectGraph, Target};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Toward {
    /// From a thing to what depends on it.
    Dependents,
    /// From a thing to what it depends on.
    Dependencies,
}

pub(super) struct Order<'a> {
    pub(super) toward: Toward,
    /// Where it starts, at depth zero.
    pub(super) seeds: &'a [usize],
    /// Whether execution and data connections are followed.
    pub(super) flows: bool,
    pub(super) depth: usize,
    /// How many things besides the seeds are reached.
    pub(super) count: usize,
    /// Stop when this is reached.
    pub(super) goal: Option<usize>,
}

pub(super) struct Reached {
    pub(super) thing: usize,
    pub(super) depth: usize,
    /// The step and link it was reached by.
    by: Option<(usize, usize)>,
}

#[derive(Default)]
pub(super) struct Walked {
    pub(super) reached: Vec<Reached>,
    /// There is more beyond the depth.
    pub(super) deeper: bool,
    /// There is more than the count.
    pub(super) more: bool,
}

impl Walked {
    /// The links from the step `at` back to a seed, the nearest to `at` first.
    pub(super) fn chain(&self, mut at: usize) -> Vec<usize> {
        let mut links = Vec::new();
        while let Some(Reached {
            by: Some((before, link)),
            ..
        }) = self.reached.get(at)
        {
            links.push(*link);
            at = *before;
        }
        links
    }
}

/// The end of `link` to go on from, and the one it leads to.
fn ends(link: &Link, toward: Toward) -> (usize, usize) {
    let (dependent, dependency) = if link.kind.flows() {
        (link.to, link.from)
    } else {
        (link.from, link.to)
    };
    match toward {
        Toward::Dependents => (dependency, dependent),
        Toward::Dependencies => (dependent, dependency),
    }
}

pub(super) fn walk(graph: &ProjectGraph<'_>, order: &Order<'_>) -> Walked {
    let mut next = vec![Vec::new(); graph.things.len()];
    for (at, link) in graph.links.iter().enumerate() {
        if link.kind.flows() && !order.flows {
            continue;
        }
        let (near, far) = ends(link, order.toward);
        // A document holding something does not depend on what became of it.
        let held = order.toward == Toward::Dependents
            && link.kind == super::Kind::Contains
            && matches!(
                graph.things.get(far).map(|thing| &thing.target),
                Some(Target::Document(_))
            );
        if !held && let Some(all) = next.get_mut(near) {
            all.push((far, at));
        }
    }
    let mut seen = vec![false; graph.things.len()];
    let mut walked = Walked::default();
    for seed in order.seeds {
        if let Some(seen) = seen.get_mut(*seed) {
            *seen = true;
            walked.reached.push(Reached {
                thing: *seed,
                depth: 0,
                by: None,
            });
        }
    }
    let seeds = walked.reached.len();
    let mut at = 0;
    while let Some(Reached { thing, depth, .. }) = walked.reached.get(at) {
        let (thing, depth) = (*thing, *depth);
        // What a document depends on is not passed on to those importing it.
        let target = graph.things.get(thing).map(|thing| &thing.target);
        let last = depth > 0
            && order.toward == Toward::Dependents
            && matches!(target, Some(Target::Document(_)));
        let onward = next.get(thing).filter(|_| !last);
        for (far, link) in onward.into_iter().flatten() {
            if seen.get(*far) != Some(&false) {
                continue;
            }
            if depth == order.depth {
                walked.deeper = true;
                continue;
            }
            if walked.reached.len() - seeds == order.count {
                walked.more = true;
                return walked;
            }
            if let Some(seen) = seen.get_mut(*far) {
                *seen = true;
            }
            walked.reached.push(Reached {
                thing: *far,
                depth: depth + 1,
                by: Some((at, *link)),
            });
            if order.goal == Some(*far) {
                return walked;
            }
        }
        at += 1;
    }
    walked
}
