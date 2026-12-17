//! Immediate dominators of an execution graph with several roots, by the
//! iterative algorithm of Cooper, Harvey and Kennedy. Memory is linear in the
//! number of nodes.

use super::Flow;

pub(super) struct Dominators {
    /// For each node, its immediate dominator. The index one past the last
    /// node is a virtual root above all real roots; `None` is unreached.
    parent: Vec<Option<usize>>,
}

impl Dominators {
    pub fn of(flow: &Flow<'_>) -> Self {
        let top = flow.nodes.len();
        let order = postorder(flow);
        let mut rank = vec![0; top + 1];
        for (position, node) in order.iter().enumerate() {
            if let Some(slot) = rank.get_mut(*node) {
                *slot = position;
            }
        }
        if let Some(slot) = rank.get_mut(top) {
            *slot = order.len();
        }
        let mut before = vec![Vec::new(); top];
        for root in &flow.roots {
            if let Some(list) = before.get_mut(*root) {
                list.push(top);
            }
        }
        for node in &order {
            for target in flow.targets(*node) {
                if let Some(list) = before.get_mut(target) {
                    list.push(*node);
                }
            }
        }
        let mut parent: Vec<Option<usize>> = vec![None; top + 1];
        if let Some(slot) = parent.get_mut(top) {
            *slot = Some(top);
        }
        let mut changed = true;
        while changed {
            changed = false;
            for node in order.iter().rev() {
                let mut best: Option<usize> = None;
                for candidate in before.get(*node).into_iter().flatten() {
                    if parent.get(*candidate).copied().flatten().is_none() {
                        continue;
                    }
                    best = Some(match best {
                        None => *candidate,
                        Some(current) => meet(&parent, &rank, current, *candidate),
                    });
                }
                if let Some(slot) = parent.get_mut(*node)
                    && best.is_some()
                    && *slot != best
                {
                    *slot = best;
                    changed = true;
                }
            }
        }
        Self { parent }
    }

    /// Whether every path to `node` passes through `before` first.
    pub fn strictly(&self, before: usize, node: usize) -> bool {
        let mut current = node;
        while let Some(parent) = self.parent.get(current).copied().flatten() {
            if parent == current {
                return false;
            }
            if parent == before {
                return true;
            }
            current = parent;
        }
        false
    }
}

fn meet(parent: &[Option<usize>], rank: &[usize], mut left: usize, mut right: usize) -> usize {
    let rank_of = |node: usize| rank.get(node).copied();
    let up = |node: usize| parent.get(node).copied().flatten();
    while left != right {
        let lower = rank_of(left) < rank_of(right);
        let next = if lower { up(left) } else { up(right) };
        match next {
            Some(next) if lower => left = next,
            Some(next) => right = next,
            None => break,
        }
    }
    left
}

fn postorder(flow: &Flow<'_>) -> Vec<usize> {
    let mut order = Vec::new();
    let mut seen = vec![false; flow.nodes.len()];
    let mut stack: Vec<(usize, bool)> = flow.roots.iter().map(|root| (*root, false)).collect();
    while let Some((node, finished)) = stack.pop() {
        if finished {
            order.push(node);
            continue;
        }
        match seen.get_mut(node) {
            Some(visited) if !*visited => *visited = true,
            _ => continue,
        }
        stack.push((node, true));
        stack.extend(flow.targets(node).map(|target| (target, false)));
    }
    order
}
