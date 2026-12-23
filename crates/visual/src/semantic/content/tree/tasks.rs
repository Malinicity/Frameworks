//! Which tasks of a state it can do without, kept true as tasks leave.

use super::{TreeState, TreeTask};

impl TreeState {
    /// Whether the state can do without the task at `at`.
    pub fn is_optional(&self, at: usize) -> bool {
        at < self.tasks.len() && u32::from(self.optional) >> at & 1 == 1
    }

    pub fn toggle_optional(&mut self, at: usize) {
        if at < self.tasks.len().min(8) {
            self.optional ^= 1 << at;
        }
    }

    /// Change places of the task at `at` with the one before or after it; its
    /// identity and what it was go with it. False when there is none there.
    pub fn shift_task(&mut self, at: usize, up: bool) -> bool {
        let Some(other) = neighbour(at, up, self.tasks.len().min(8)) else {
            return false;
        };
        if self.task_ids.len() < self.tasks.len() {
            self.task_ids.resize(self.tasks.len(), 0);
        }
        self.tasks.swap(at, other);
        self.task_ids.swap(at, other);
        if self.is_optional(at) != self.is_optional(other) {
            self.optional ^= (1 << at) | (1 << other);
        }
        true
    }

    /// The same for the rule at `at`: the first written is asked first.
    pub fn shift_rule(&mut self, at: usize, up: bool) -> bool {
        let Some(other) = neighbour(at, up, self.rules.len()) else {
            return false;
        };
        self.rules.swap(at, other);
        true
    }

    /// Take out the task at `at`; those after it keep what they were.
    pub fn remove_task(&mut self, at: usize) -> bool {
        if at >= self.tasks.len().min(8) {
            return false;
        }
        self.tasks.remove(at);
        if at < self.task_ids.len() {
            self.task_ids.remove(at);
        }
        let before = self.optional & ((1u8 << at) - 1);
        // Wider, so the last of the eight shifts out rather than over.
        let after = u16::from(self.optional) >> (at + 1) << at;
        self.optional = before | (after as u8);
        true
    }

    /// Take out every task `keep` refuses.
    pub(super) fn keep_tasks(&mut self, mut keep: impl FnMut(&mut TreeTask) -> bool) {
        let mut at = 0;
        while let Some(task) = self.tasks.get_mut(at) {
            if keep(task) || !self.remove_task(at) {
                at += 1;
            }
        }
    }
}

/// The place above or below `at` among `len` of them, when both are there.
fn neighbour(at: usize, up: bool, len: usize) -> Option<usize> {
    let other = if up {
        at.checked_sub(1)
    } else {
        at.checked_add(1)
    };
    other.filter(|other| *other < len && at < len)
}
