//! What following a rule changes of the active path, as far as the tree alone
//! says it: what holds both the state of the rule and its target stays.

use visual::semantic::{StateTree, TreeRule};

/// The states from the root to `at`.
fn way(tree: &StateTree, at: usize) -> Vec<usize> {
    let above = |at: &usize| tree.states.get(*at)?.parent.map(usize::from);
    let states = std::iter::successors(Some(at), above);
    let mut way: Vec<usize> = states.take(tree.states.len()).collect();
    way.reverse();
    way
}

/// Whether another state can be active under the one at `at`.
fn holds(tree: &StateTree, at: usize) -> bool {
    let mut states = tree.states.iter();
    let runs = tree
        .states
        .get(at)
        .is_some_and(|state| state.runs.is_some());
    runs || states.any(|state| state.parent.map(usize::from) == Some(at))
}

/// What `rule` of the state at `from` leaves and enters. Nothing for a rule
/// whose target was removed.
pub(super) fn changed(tree: &StateTree, from: usize, rule: &TreeRule) -> Option<String> {
    let to = usize::from(rule.to);
    let source = &tree.states.get(from)?.name;
    let target = &tree.states.get(to)?.name;
    let (held, wanted) = (way(tree, from), way(tree, to));
    let pairs = held.iter().zip(&wanted);
    let mut shared = pairs.take_while(|(held, wanted)| held == wanted).count();
    let named = |states: Option<&[usize]>| {
        let states = states.into_iter().flatten();
        let names = states.filter_map(|at| tree.states.get(*at));
        names
            .map(|state| &*state.name)
            .collect::<Vec<_>>()
            .join(", ")
    };
    // The target holds the state of the rule, or is it: it is active.
    if shared == wanted.len() {
        if !rule.reselect {
            return Some(["Skipped: ", target, " is active already"].concat());
        }
        shared = shared.saturating_sub(1);
    }
    let (leaves, mut enters) = if shared == held.len() {
        // The target is under the state of the rule: it may be active or not.
        let under = ["what is active under ", source, " off the way to "].concat();
        let leaves = if rule.reselect {
            ["Leaves ", &under, target, ", and ", target].concat()
        } else {
            let skipped = ["Skipped while ", target, " is active · else leaves "];
            [&skipped.concat(), &under, "it"].concat()
        };
        let mut enters = named(wanted.get(shared..));
        if wanted.len() > shared + 1 {
            enters.push_str(" as far as not active");
        }
        (leaves, enters)
    } else {
        let mut leaves = ["Leaves ", &named(held.get(shared..))].concat();
        if holds(tree, from) {
            leaves.push_str(" and what is active under it");
        }
        (leaves, named(wanted.get(shared..)))
    };
    if holds(tree, to) {
        enters.push_str(" and what it picks under it");
    }
    Some([&leaves, " · enters ", &enters].concat())
}
