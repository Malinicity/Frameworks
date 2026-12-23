//! What a tree must not be: rules that fire at once and never stop.

use visual::semantic::{
    Check, RulePriority, StateTree, TreePick, TreeScore, TreeState, TreeTask, TreeValue, TreeWhen,
};

const PRIORITIES: [RulePriority; 3] = [
    RulePriority::Critical,
    RulePriority::High,
    RulePriority::Normal,
];

fn child(tree: &StateTree, of: usize) -> Option<usize> {
    let mut states = tree.states.iter();
    states.position(|state| state.parent.map(usize::from) == Some(of))
}

/// The leaf that entering `at` always leads to, when no condition can change it.
fn certain(tree: &StateTree, mut at: usize) -> Option<usize> {
    loop {
        let state = tree.states.get(at)?;
        if !state.requires.is_empty() || state.asks != Check::Always {
            return None;
        }
        match child(tree, at) {
            Some(_) if state.pick != TreePick::Ordered => return None,
            Some(below) => at = below,
            None => return Some(at),
        }
    }
}

/// The states from `leaf` to the root.
fn up(tree: &StateTree, leaf: usize) -> Vec<(usize, &TreeState)> {
    let mut way = Vec::new();
    let mut next = Some(leaf);
    while let Some((at, state)) = next.and_then(|at| Some((at, tree.states.get(at)?))) {
        way.push((at, state));
        next = state.parent.map(usize::from);
    }
    way
}

/// Where the first rule at once of `leaf` surely leads. Nothing when it has
/// none, or a condition decides.
fn next(tree: &StateTree, leaf: usize) -> Option<usize> {
    let way = up(tree, leaf);
    let rules = PRIORITIES.iter().flat_map(|priority| {
        way.iter().flat_map(move |(_, state)| {
            let rules = state.rules.iter();
            rules.filter(move |rule| rule.priority == *priority && rule.when == TreeWhen::Now)
        })
    });
    for rule in rules {
        let to = usize::from(rule.to);
        if !rule.reselect && way.iter().any(|(held, _)| *held == to) {
            continue;
        }
        return certain(tree, to);
    }
    None
}

/// Whether every run of rules at once that no condition decides comes to rest.
pub(super) fn settles(tree: &StateTree) -> bool {
    (0..tree.states.len()).all(|start| {
        let mut at = start;
        // More steps than states means one was passed twice.
        for _ in 0..=tree.states.len() {
            let Some(after) = next(tree, at) else {
                return true;
            };
            at = after;
        }
        false
    })
}

/// Every write gives its variable something its kind holds.
pub(super) fn writes(tree: &StateTree) -> Result<(), &'static str> {
    for task in tree.states.iter().flat_map(|state| &state.tasks) {
        let TreeTask::Write {
            variable,
            add,
            value,
        } = task
        else {
            continue;
        };
        let held = tree.variables.get(usize::from(*variable));
        let value = value.get();
        match held.map(|held| held.start) {
            Some(TreeValue::Flag(_)) if *add || (value != 0.0 && value != 1.0) => {
                return Err("A flag is set to 0 or 1, and nothing is added to it.");
            }
            Some(TreeValue::Whole(_)) if value.fract() != 0.0 => {
                return Err("A whole number variable takes whole numbers.");
            }
            Some(TreeValue::Flag(_) | TreeValue::Whole(_) | TreeValue::Number(_)) => {}
            Some(TreeValue::Attribute(_) | TreeValue::Ratio(..))
            | Some(TreeValue::Items(_) | TreeValue::Ready(_)) => {
                return Err("A value read from the game cannot be written.");
            }
            Some(TreeValue::Place | TreeValue::Actor) | None => {
                return Err("A state writes a variable that holds no number.");
            }
        }
    }
    Ok(())
}

/// Every group that scores or draws its children can choose one.
pub(super) fn choices(tree: &StateTree) -> Result<(), &'static str> {
    for (at, state) in tree.states.iter().enumerate() {
        let mut children = tree
            .states
            .iter()
            .filter(|child| child.parent.map(usize::from) == Some(at))
            .peekable();
        if children.peek().is_none() {
            continue;
        }
        match state.pick {
            TreePick::Ordered => {}
            TreePick::Highest => {
                if children.any(|child| child.score == TreeScore::None) {
                    return Err("A state chosen by score needs a score.");
                }
            }
            TreePick::Weighted => {
                if children.all(|child| child.weight.0 == 0) {
                    return Err(
                        "A state that draws by weight needs a child with a weight above zero.",
                    );
                }
            }
        }
    }
    Ok(())
}
