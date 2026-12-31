//! Whether what a tree says about its variables holds, and which of the newer
//! things a tree says, so that it is written in a schema that can hold them.

use super::{
    Amount, MAX_TREE_VARIABLES, REMOVED, StateTree, TagAsk, TreeLink, TreeScore, TreeTask,
    TreeValue, is_word,
};

impl StateTree {
    /// The names are words no other variable has, and every reference is to a
    /// variable of a kind it can read or write.
    pub(super) fn admit_variables(&self) -> bool {
        let mut names = std::collections::BTreeSet::new();
        let named = self.variables.len() <= MAX_TREE_VARIABLES
            && self
                .variables
                .iter()
                .all(|held| is_word(&held.name) && names.insert(&held.name));
        let kind = |at: u16| self.variables.get(usize::from(at)).map(|held| &held.start);
        // What was removed is a draft the compiler refuses, not a wrong tree.
        let fits =
            |at: u16, takes: fn(&TreeValue) -> bool| at == REMOVED || kind(at).is_some_and(takes);
        let sources = self.variables.iter().all(|held| match &held.start {
            TreeValue::Attribute(row) | TreeValue::Items(row) | TreeValue::Ready(row) => {
                row.admitted()
            }
            TreeValue::Ratio(of, over) => of.admitted() && over.admitted(),
            TreeValue::Distance(to) => fits(*to, |value| *value == TreeValue::Place),
            _ => true,
        });
        let number = |at: u16| fits(at, TreeValue::is_number);
        let needed = |at: u16| fits(at, |value| *value != TreeValue::Place);
        let written = |at: u16| fits(at, |value| value.is_number() && !value.is_read());
        named
            && sources
            && self.states.iter().all(|state| {
                let ours = |link: &TreeLink| link.uses.iter().all(|held| fits(held.of, |_| true));
                state.runs.as_ref().is_none_or(ours)
                    && state.needs.is_none_or(|need| needed(need.variable))
                    && state.compares.iter().all(|held| {
                        let other = match held.value {
                            Amount::Variable(other) => needed(other),
                            Amount::Fixed(_) | Amount::Cell(_) => true,
                        };
                        needed(held.variable) && other
                    })
                    && match state.score {
                        TreeScore::Variable(variable) => number(variable),
                        TreeScore::None | TreeScore::Attribute(_) => true,
                    }
                    && state.tasks.iter().all(|task| match task {
                        TreeTask::Write { variable, .. } => written(*variable),
                        TreeTask::Aim { target, .. } => {
                            fits(*target, |value| *value == TreeValue::Actor)
                        }
                        TreeTask::Query(_, Some(into)) => fits(*into, |value| {
                            matches!(value, TreeValue::Place | TreeValue::Actor)
                        }),
                        TreeTask::Watch(watch) => watch.kept().all(|(part, at)| {
                            at == REMOVED || kind(at).is_some_and(|value| part.takes(value))
                        }),
                        _ => true,
                    })
            })
    }

    /// Whether it says what a tree of the first form could not.
    pub(crate) fn widened(&self) -> bool {
        let mut variables = self.variables.iter();
        let mut tasks = self.states.iter().flat_map(|state| &state.tasks);
        variables.any(|held| matches!(held.start, TreeValue::Ready(_) | TreeValue::Actor))
            || self.renumbered()
            || self.broken()
            || tasks.any(|task| matches!(task, TreeTask::Aim { .. }))
            || self.states.iter().any(|state| {
                let asked = state.requires.len() > 1 || state.matching != TagAsk::All;
                asked || !state.groups.is_empty() || !state.effects.is_empty()
            })
    }

    /// Whether it says what only schema 25 can hold.
    #[must_use]
    pub fn measures(&self) -> bool {
        let mut variables = self.variables.iter();
        variables.any(|held| matches!(held.start, TreeValue::Distance(_)))
    }

    /// The first variable that holds a place, which a new distance is to.
    pub(super) fn first_place(&self) -> u16 {
        let mut held = (0u16..).zip(&self.variables);
        let found = held.find(|(_, variable)| variable.start == TreeValue::Place);
        found.map_or(REMOVED, |(at, _)| at)
    }
}
