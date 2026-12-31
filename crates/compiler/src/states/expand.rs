//! A tree that runs another one, written out as one: the linked states take
//! their place under the state that runs them, their variables are ours where
//! they are bound and new ones where not.

use std::collections::BTreeMap;
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Amount, ContentError, MAX_STATES, StateTree, TreeLink, TreeScore, TreeState, TreeTask,
    TreeValue, TreeVariable, WatchPart,
};

const TOO_MANY: &str = "A tree and the trees it runs hold more states than a tree can.";

/// Where a written state comes from: its place in its own tree, which the
/// written one does not keep, and the identities of its parts.
pub(super) struct Source {
    pub(super) tree: SymbolId,
    pub(super) state: u16,
    pub(super) name: Box<str>,
    pub(super) tasks: Vec<u32>,
    pub(super) rules: Vec<u32>,
    /// Each variable of its own tree, by identity, and where it is in the
    /// written one.
    pub(super) variables: Vec<(u32, u16)>,
}

/// A tree as it is emitted.
pub(super) struct Expanded {
    pub(super) tree: StateTree,
    /// The root of each call and the variables of its own that start over
    /// when it is entered.
    pub(super) fresh: Vec<(usize, Vec<u16>)>,
    /// For each state, what it was written from.
    pub(super) origins: Vec<Source>,
    /// For each tree written whose identities say more than its places, the
    /// place of its first state and every identity it has.
    pub(super) identities: Vec<(u32, Vec<u32>)>,
}

struct Writing<'a> {
    trees: &'a BTreeMap<SymbolId, &'a StateTree>,
    /// The trees being written, to refuse one that comes back to itself.
    open: Vec<SymbolId>,
    out: Expanded,
}

pub(super) fn expand(
    id: SymbolId,
    trees: &BTreeMap<SymbolId, &StateTree>,
) -> Result<Expanded, &'static str> {
    let tree = trees.get(&id).copied().ok_or(TOO_MANY)?;
    let mut writing = Writing {
        trees,
        open: vec![id],
        out: Expanded {
            tree: StateTree {
                states: Vec::new(),
                variables: tree.variables.clone(),
                issued: 0,
            },
            fresh: Vec::new(),
            origins: Vec::new(),
            identities: Vec::new(),
        },
    };
    let own: Vec<u16> = (0u16..).take(tree.variables.len()).collect();
    writing.write(tree, id, None, "", &own)?;
    // Trees count their own identities, so two of them repeat each other: the
    // tree written from both goes by places alone.
    writing
        .out
        .tree
        .variables
        .iter_mut()
        .for_each(|held| held.id = 0);
    writing.out.tree.admit().map_err(|why| match why {
        ContentError::StateName => {
            "The names of a linked state and of the state that runs it are too long together."
        }
        other => other.message(),
    })?;
    nothing_seen(&mut writing.out.tree)?;
    Ok(writing.out)
}

/// What a watch keeps starts as nothing seen, whatever the variable declares:
/// not seen, and very far and very long ago.
fn nothing_seen(tree: &mut StateTree) -> Result<(), &'static str> {
    let far = Float::new(f64::MAX).ok_or("a number is not finite")?;
    let tasks = tree.states.iter().flat_map(|state| &state.tasks);
    let kept = tasks.filter_map(|task| match task {
        TreeTask::Watch(watch) => Some(watch.kept()),
        _ => None,
    });
    let starts: Vec<(u16, TreeValue)> = kept
        .flatten()
        .filter_map(|(part, at)| match part {
            WatchPart::Into => None,
            WatchPart::Seen => Some((at, TreeValue::Flag(false))),
            WatchPart::Distance | WatchPart::Unseen => Some((at, TreeValue::Number(far))),
        })
        .collect();
    for (at, start) in starts {
        if let Some(held) = tree.variables.get_mut(usize::from(at)) {
            held.start = start;
        }
    }
    Ok(())
}

impl Writing<'_> {
    /// Write `tree` under `parent`, its names after `prefix` and its variable
    /// `i` at `ours[i]`.
    fn write(
        &mut self,
        tree: &StateTree,
        id: SymbolId,
        parent: Option<u16>,
        prefix: &str,
        ours: &[u16],
    ) -> Result<(), &'static str> {
        if tree.renumbered() {
            let first = u32::try_from(self.out.tree.states.len()).map_err(|_| TOO_MANY)?;
            let held = (first, tree.identities().collect());
            self.out.identities.push(held);
        }
        let mut places = Vec::with_capacity(tree.states.len());
        for (local, state) in (0u16..).zip(&tree.states) {
            let at = u16::try_from(self.out.tree.states.len()).map_err(|_| TOO_MANY)?;
            if usize::from(at) >= MAX_STATES {
                return Err(TOO_MANY);
            }
            places.push(at);
            let above = state.parent.and_then(|at| places.get(usize::from(at)));
            let mut written = moved(state, ours)?;
            written.name = [prefix, &state.name].concat().into();
            written.parent = above.copied().or(parent);
            written.runs = None;
            let name = written.name.clone();
            self.out.tree.states.push(written);
            self.out.origins.push(Source {
                tree: id,
                state: local,
                name: state.name.clone(),
                tasks: state.task_ids.clone(),
                rules: state.rules.iter().map(|rule| rule.id).collect(),
                variables: (tree.variables.iter().map(|held| held.id))
                    .zip(ours.iter().copied())
                    .collect(),
            });
            if let Some(link) = &state.runs {
                self.call(link, at, &name, ours)?;
            }
        }
        // Rules name states of their own tree: point them where those went.
        for (state, at) in tree.states.iter().zip(&places) {
            let written = self.out.tree.states.get_mut(usize::from(*at));
            let rules = written.ok_or(TOO_MANY)?.rules.iter_mut();
            for (rule, held) in rules.zip(&state.rules) {
                let to = places.get(usize::from(held.to));
                rule.to = *to.ok_or("A rule goes to a state that is gone.")?;
            }
        }
        Ok(())
    }

    /// Write the tree the state at `at` runs.
    fn call(
        &mut self,
        link: &TreeLink,
        at: u16,
        name: &str,
        ours: &[u16],
    ) -> Result<(), &'static str> {
        let linked = self.trees.get(&link.tree).copied();
        let linked = linked.ok_or("A state runs a tree that is not in the document.")?;
        if self.open.contains(&link.tree) {
            return Err("A tree cannot run itself, directly or through another.");
        }
        let has = |name: &str| linked.variables.iter().any(|held| *held.name == *name);
        if !link.uses.iter().all(|held| has(&held.variable)) {
            return Err("A state binds a variable that the tree it runs does not have.");
        }
        let prefix = [name, "/"].concat();
        let mut places = Vec::with_capacity(linked.variables.len());
        let mut fresh = Vec::new();
        for variable in &linked.variables {
            let place = match link.of(&variable.name) {
                Some(of) => self.bound(of, variable, ours)?,
                None => {
                    let place = self.declare(&prefix, variable)?;
                    fresh.push(place);
                    place
                }
            };
            places.push(place);
        }
        // A distance of its own is to a place of its tree, where that one is now.
        for place in &fresh {
            let declared = self.out.tree.variables.get_mut(usize::from(*place));
            if let Some(TreeValue::Distance(to)) = declared.map(|held| &mut held.start)
                && let Some(now) = places.get(usize::from(*to))
            {
                *to = *now;
            }
        }
        let root = self.out.tree.states.len();
        if !fresh.is_empty() {
            self.out.fresh.push((root, fresh));
        }
        self.open.push(link.tree);
        self.write(linked, link.tree, Some(at), &prefix, &places)?;
        self.open.pop();
        Ok(())
    }

    /// Where our variable `of` is, when it is of the kind of the linked one.
    fn bound(&self, of: u16, linked: &TreeVariable, ours: &[u16]) -> Result<u16, &'static str> {
        const KIND: &str =
            "A state binds a variable of another kind than the one the tree it runs has.";
        let place = *ours.get(usize::from(of)).ok_or(KIND)?;
        let held = self.out.tree.variables.get(usize::from(place));
        let same = held.is_some_and(|held| held.start.word() == linked.start.word());
        same.then_some(place).ok_or(KIND)
    }

    /// A variable of one call, of its own.
    fn declare(&mut self, prefix: &str, variable: &TreeVariable) -> Result<u16, &'static str> {
        let place = u16::try_from(self.out.tree.variables.len()).map_err(|_| TOO_MANY)?;
        self.out.tree.variables.push(TreeVariable {
            id: 0,
            name: [prefix, &variable.name].concat().into(),
            start: variable.start.clone(),
        });
        Ok(place)
    }
}

/// The state with every variable it names at its new place.
fn moved(state: &TreeState, ours: &[u16]) -> Result<TreeState, &'static str> {
    let place = |at: u16| {
        let found = ours.get(usize::from(at)).copied();
        found.ok_or("A state needs or writes a variable that is gone.")
    };
    let mut out = state.clone();
    out.id = 0;
    out.task_ids.clear();
    out.rules.iter_mut().for_each(|rule| rule.id = 0);
    if let Some(need) = &mut out.needs {
        need.variable = place(need.variable)?;
    }
    for held in &mut out.compares {
        held.variable = place(held.variable)?;
        if let Amount::Variable(other) = &mut held.value {
            *other = place(*other)?;
        }
    }
    if let TreeScore::Variable(variable) = out.score {
        out.score = TreeScore::Variable(place(variable)?);
    }
    for task in &mut out.tasks {
        match task {
            TreeTask::Write { variable, .. } => *variable = place(*variable)?,
            TreeTask::Query(_, Some(into)) => *into = place(*into)?,
            TreeTask::Aim { target, .. } => *target = place(*target)?,
            TreeTask::Watch(watch) => {
                for part in WatchPart::ALL {
                    if let Some(at) = watch.held_mut(part) {
                        *at = place(*at)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}
