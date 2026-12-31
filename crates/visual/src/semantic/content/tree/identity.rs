//! The identity each part of a tree keeps for as long as it is in it: a state,
//! a task, a rule or a variable is given one from the tree's own counter and no
//! other part is ever given that one again. What points inside a tree does so
//! by place, and says so when what it pointed at is gone.

use super::{Amount, REMOVED, StateTree, TreeCompare, TreeScore, TreeState, TreeTask};

impl TreeState {
    /// Whether a rule of it goes to a state that was removed.
    pub fn lost_target(&self) -> bool {
        self.rules.iter().any(|rule| rule.to == REMOVED)
    }

    /// Whether it uses a variable that was removed.
    pub fn lost_variable(&self) -> bool {
        let gone = |held: &TreeCompare| {
            held.variable == REMOVED || held.value == Amount::Variable(REMOVED)
        };
        let needs = self.needs.is_some_and(|need| need.variable == REMOVED)
            || self.compares.iter().any(gone);
        let scores = self.score == TreeScore::Variable(REMOVED);
        let linked = self.runs.iter().flat_map(|link| &link.uses);
        let mut tasks = self.tasks.iter();
        needs
            || scores
            || linked.into_iter().any(|held| held.of == REMOVED)
            || tasks.any(|task| match task {
                TreeTask::Aim { target: at, .. }
                | TreeTask::Write { variable: at, .. }
                | TreeTask::Query(_, Some(at)) => *at == REMOVED,
                TreeTask::Watch(watch) => watch.kept().any(|(_, at)| at == REMOVED),
                TreeTask::Wait(_)
                | TreeTask::WaitFor(_)
                | TreeTask::WaitAbout(..)
                | TreeTask::Game(_)
                | TreeTask::Do(_)
                | TreeTask::Talk(_)
                | TreeTask::Query(_, None) => false,
            })
    }
}

impl StateTree {
    /// Whether anything in it still points at what was removed.
    pub fn broken(&self) -> bool {
        let mut states = self.states.iter();
        states.any(|state| state.lost_target() || state.lost_variable())
    }

    /// Give every part that has none the next identity of this tree. False
    /// when the counter is spent.
    pub fn number(&mut self) -> bool {
        let issued = &mut self.issued;
        let mut whole = true;
        let mut give = |held: &mut u32| {
            if *held != 0 {
                return;
            }
            match issued.checked_add(1) {
                Some(next) => {
                    *issued = next;
                    *held = next;
                }
                None => whole = false,
            }
        };
        for variable in &mut self.variables {
            give(&mut variable.id);
        }
        for state in &mut self.states {
            give(&mut state.id);
            state.task_ids.resize(state.tasks.len(), 0);
            state.task_ids.iter_mut().for_each(&mut give);
            state.rules.iter_mut().for_each(|rule| give(&mut rule.id));
        }
        whole
    }

    /// The identity of every part in the order they are written: the variables,
    /// then each state, its tasks and its rules. Zero for one that has none.
    pub fn identities(&self) -> impl Iterator<Item = u32> {
        let variables = self.variables.iter().map(|held| held.id);
        let states = self.states.iter().flat_map(|state| {
            let tasks = (0..state.tasks.len()).map(|at| match state.task_ids.get(at) {
                Some(id) => *id,
                None => 0,
            });
            let rules = state.rules.iter().map(|rule| rule.id);
            std::iter::once(state.id).chain(tasks).chain(rules)
        });
        variables.chain(states)
    }

    /// Take the identities as they were written, in that order. False when
    /// there are not as many as there are parts.
    pub fn identify(&mut self, issued: u32, identities: &[u32]) -> bool {
        if identities.len() != self.identities().count() {
            return false;
        }
        self.issued = issued;
        let mut written = identities.iter().copied();
        let mut take = |held: &mut u32| {
            if let Some(id) = written.next() {
                *held = id;
            }
        };
        for variable in &mut self.variables {
            take(&mut variable.id);
        }
        for state in &mut self.states {
            take(&mut state.id);
            state.task_ids.resize(state.tasks.len(), 0);
            state.task_ids.iter_mut().for_each(&mut take);
            state.rules.iter_mut().for_each(|rule| take(&mut rule.id));
        }
        true
    }

    /// Whether the identities say more than the places of the parts do: one is
    /// not the one its place would be given, or one was given and is gone.
    pub fn renumbered(&self) -> bool {
        let mut count = 0u32;
        let moved = self.identities().any(|id| {
            count = count.saturating_add(1);
            id != 0 && id != count
        });
        moved || self.issued > count
    }

    /// No identity is given twice, and none that was never issued.
    pub(super) fn admit_identities(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        let mut held = self.identities().filter(|id| *id != 0);
        held.all(|id| id <= self.issued && seen.insert(id))
            && self
                .states
                .iter()
                .all(|state| state.task_ids.len() <= state.tasks.len())
    }
}
