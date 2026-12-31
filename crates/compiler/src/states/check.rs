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

/// Where entering a state, or following the rules of a leaf, can lead.
#[derive(Default)]
struct Ways {
    leaves: Vec<usize>,
    /// No condition can keep it from leading to one of them.
    sure: bool,
}

/// Whether the choice by score can read this one and get a number every time.
fn always_scored(tree: &StateTree, score: &TreeScore) -> bool {
    match score {
        TreeScore::None => true,
        TreeScore::Variable(at) => matches!(
            tree.variables.get(usize::from(*at)).map(|held| &held.start),
            Some(TreeValue::Flag(_) | TreeValue::Whole(_) | TreeValue::Number(_))
        ),
        TreeScore::Attribute(_) => false,
    }
}

/// The leaves that entering `at` can end on.
fn entry(tree: &StateTree, at: usize) -> Ways {
    let Some(state) = tree.states.get(at) else {
        return Ways::default();
    };
    let tagged = !state.requires.is_empty() || !state.groups.is_empty();
    let free = !tagged
        && state.asks == Check::Always
        && state.needs.is_none()
        && state.compares.is_empty();
    if child(tree, at).is_none() {
        return Ways {
            leaves: vec![at],
            sure: free,
        };
    }
    let mut ways = Ways::default();
    let mut scored = true;
    for (below, held) in tree.states.iter().enumerate() {
        let drawn = state.pick != TreePick::Weighted || held.weight.0 > 0;
        if held.parent.map(usize::from) != Some(at) || !drawn {
            continue;
        }
        let found = entry(tree, below);
        ways.leaves.extend(found.leaves);
        ways.sure |= found.sure;
        scored &= state.pick != TreePick::Highest || always_scored(tree, &held.score);
        // In order, what follows a child that is surely entered is not reached.
        if ways.sure && state.pick == TreePick::Ordered {
            break;
        }
    }
    ways.sure &= free && scored;
    ways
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

/// Where the rules at once of `leaf` can lead, asked in order up to the first
/// that surely moves.
fn next(tree: &StateTree, leaf: usize) -> Ways {
    let way = up(tree, leaf);
    let rules = PRIORITIES.iter().flat_map(|priority| {
        way.iter().flat_map(move |(_, state)| {
            let rules = state.rules.iter();
            rules.filter(move |rule| rule.priority == *priority && rule.when == TreeWhen::Now)
        })
    });
    let mut ways = Ways::default();
    for rule in rules {
        let to = usize::from(rule.to);
        if !rule.reselect && way.iter().any(|(held, _)| *held == to) {
            continue;
        }
        let found = entry(tree, to);
        ways.leaves.extend(found.leaves);
        if found.sure {
            ways.sure = true;
            break;
        }
    }
    ways
}

/// Whether rules at once can come to rest from everywhere: there are no leaves
/// that, whatever the conditions say, each move on and only to one another.
pub(super) fn settles(tree: &StateTree) -> bool {
    let moves: Vec<Ways> = (0..tree.states.len())
        .map(|at| match child(tree, at) {
            Some(_) => Ways::default(),
            None => next(tree, at),
        })
        .collect();
    // Start from every leaf that surely moves and drop those that can get out.
    let mut caught: Vec<bool> = moves.iter().map(|held| held.sure).collect();
    loop {
        let held = |at: &usize| caught.get(*at) == Some(&true);
        let out = moves
            .iter()
            .enumerate()
            .find(|(at, ways)| held(at) && !ways.leaves.iter().all(held))
            .map(|(at, _)| at);
        let Some(out) = out.and_then(|at| caught.get_mut(at)) else {
            break;
        };
        *out = false;
    }
    !caught.contains(&true)
}

/// No two watches of one path keep what they see in the same variable: its
/// seconds would be counted twice.
pub(super) fn watches(tree: &StateTree) -> Result<(), &'static str> {
    for leaf in 0..tree.states.len() {
        let mut kept = std::collections::BTreeSet::new();
        for (_, state) in up(tree, leaf) {
            for task in &state.tasks {
                let TreeTask::Watch(watch) = task else {
                    continue;
                };
                if !watch.kept().all(|(_, at)| kept.insert(at)) {
                    return Err("Two watches of one path keep what they see in the same variable.");
                }
            }
        }
    }
    Ok(())
}

/// Every write gives its variable something its kind holds.
pub(super) fn distances(tree: &StateTree) -> Result<(), &'static str> {
    let held = |to: u16| tree.variables.get(usize::from(to)).map(|held| &held.start);
    let lost = tree.variables.iter().any(|variable| {
        matches!(variable.start, TreeValue::Distance(to) if held(to) != Some(&TreeValue::Place))
    });
    if lost {
        return Err("A distance is to a place that was removed or not chosen.");
    }
    Ok(())
}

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
        match held.map(|held| &held.start) {
            Some(TreeValue::Flag(_)) if *add || (value != 0.0 && value != 1.0) => {
                return Err("A flag is set to 0 or 1, and nothing is added to it.");
            }
            Some(TreeValue::Whole(_)) if value.fract() != 0.0 => {
                return Err("A whole number variable takes whole numbers.");
            }
            Some(TreeValue::Flag(_) | TreeValue::Whole(_) | TreeValue::Number(_)) => {}
            Some(TreeValue::Attribute(_) | TreeValue::Ratio(..))
            | Some(TreeValue::Items(_) | TreeValue::Ready(_) | TreeValue::Distance(_)) => {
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
