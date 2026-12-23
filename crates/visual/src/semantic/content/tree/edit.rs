//! Changes to a tree that keep every state where its parent says.

use super::{MAX_STATES, REMOVED, StateTree, TreeState};

/// A name no state has yet, from `base`.
fn free_name(states: &[TreeState], base: &str) -> Box<str> {
    let taken = |name: &str| states.iter().any(|state| *state.name == *name);
    let mut name = String::from(base);
    let mut at = 2u32;
    while taken(&name) {
        name = [base, " ", &at.to_string()].concat();
        at += 1;
    }
    name.into()
}

impl StateTree {
    /// A new state under `at`, after the ones it has. Returns where it is.
    pub fn add_child(&mut self, at: usize) -> Option<usize> {
        if self.states.len() >= MAX_STATES {
            return None;
        }
        let parent = u16::try_from(at).ok().filter(|_| at < self.states.len())?;
        let place = self.end(at);
        let state = TreeState {
            name: free_name(&self.states, "State"),
            parent: Some(parent),
            ..TreeState::default()
        };
        let mut order: Vec<usize> = (0..self.states.len()).collect();
        order.insert(place, self.states.len());
        self.states.push(state);
        self.arrange(&order);
        Some(place)
    }

    /// Take the state at `at` and what is under it away. A rule that led there
    /// stays and says so. The root stays.
    pub fn remove(&mut self, at: usize) -> bool {
        if at == 0 || at >= self.states.len() {
            return false;
        }
        let gone = at..self.end(at);
        let order: Vec<usize> = (0..self.states.len())
            .filter(|old| !gone.contains(old))
            .collect();
        self.arrange(&order);
        true
    }

    /// Move the state at `at` before the sibling above it, or after the one
    /// below. Returns where it is now; nothing when there is no sibling there.
    pub fn shift(&mut self, at: usize, up: bool) -> Option<usize> {
        let parent = self.states.get(at)?.parent;
        let sibling = |next: &usize| {
            self.states
                .get(*next)
                .is_some_and(|state| state.parent == parent)
        };
        let end = self.end(at);
        let (first, second) = if up {
            let above = (0..at).rev().find(sibling)?;
            (above..at, at..end)
        } else {
            let below = Some(end).filter(sibling)?;
            (at..end, below..self.end(below))
        };
        let place = if up {
            first.start
        } else {
            first.start + second.len()
        };
        let mut order: Vec<usize> = (0..first.start).collect();
        order.extend(second.clone());
        order.extend(first);
        order.extend(order.len()..self.states.len());
        self.arrange(&order);
        Some(place)
    }

    /// Put the states in `order`, given by where each one is now, and point
    /// parents and rules at where they end up. A rule to a state left out says
    /// that it was removed.
    fn arrange(&mut self, order: &[usize]) {
        let mut moved = vec![None; self.states.len()];
        for (new, old) in order.iter().enumerate() {
            if let Some(slot) = moved.get_mut(*old) {
                *slot = u16::try_from(new).ok();
            }
        }
        let new = |old: u16| moved.get(usize::from(old)).copied().flatten();
        let mut held: Vec<Option<TreeState>> = self.states.drain(..).map(Some).collect();
        for old in order {
            let Some(mut state) = held.get_mut(*old).and_then(Option::take) else {
                continue;
            };
            state.parent = state.parent.and_then(new);
            for rule in &mut state.rules {
                rule.to = match new(rule.to) {
                    Some(to) => to,
                    None => REMOVED,
                };
            }
            self.states.push(state);
        }
    }
}
