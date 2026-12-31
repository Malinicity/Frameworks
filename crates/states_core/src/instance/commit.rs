//! What changes the active path, and the pass over its tasks.

use super::{Instance, TickError};
use crate::level::{Level, Status, Task, outcome};
use crate::scope::{Scope, ScopeError};
use crate::tree::{Move, Tree};
use crate::{MAX_DEPTH, MAX_TASKS};

impl<T: Tree, S: Scope<T>> Instance<T, S> {
    /// Leave the levels the choice does not keep and enter the new ones. What
    /// does not fit, and a scope that is refused, are refused before anything
    /// moves.
    pub(super) fn commit(
        &mut self,
        chosen: Move<T::State>,
        world: &mut T::World<'_>,
    ) -> Result<(), TickError> {
        let to = chosen.to;
        if to.len() > MAX_DEPTH || chosen.target >= to.len() {
            return Err(TickError::Depth);
        }
        let slots = to.iter().try_fold(0usize, |sum, state| {
            sum.checked_add(self.tree.tasks(*state))
        });
        if !slots.is_some_and(|slots| slots <= MAX_TASKS) {
            return Err(TickError::Tasks);
        }
        let entering = to.get(chosen.keep..).ok_or(TickError::Depth)?;
        let change = self
            .scope
            .exchange(&self.tree, chosen.keep, entering, world)
            .map_err(TickError::Scope)?;
        self.retire(chosen.keep, world);
        self.active = to;
        // What a level came to was said of the path that is gone.
        self.outcomes = [Status::Running; MAX_DEPTH];
        let mut first = 0;
        let levels = self.elapsed.iter_mut().zip(&mut self.fresh);
        for (depth, (state, (elapsed, fresh))) in to.iter().zip(levels).enumerate() {
            let count = self.tree.tasks(*state);
            if depth >= chosen.keep {
                (*elapsed, *fresh) = (0.0, true);
                for task in self.tasks.iter_mut().skip(first).take(count) {
                    *task = Task::default();
                }
                self.tree.enter(*state, &mut self.memory, world);
            }
            first += count;
        }
        self.scope.publish(change, world);
        Ok(())
    }

    /// Leave every level and give up what they hold, or say why some of it is
    /// still held.
    pub(super) fn leave(&mut self, world: &mut T::World<'_>) -> Option<ScopeError> {
        self.closed = 0;
        let released = self.scope.exchange(&self.tree, 0, &[], world);
        self.retire(0, world);
        match released {
            Ok(change) => {
                self.scope.publish(change, world);
                None
            }
            Err(why) => Some(why),
        }
    }

    /// Run the exit of the levels below the first `keep`, leaf first.
    pub(super) fn retire(&mut self, keep: usize, world: &mut T::World<'_>) {
        let Some((kept, left)) = self.active.split_at_checked(keep) else {
            return;
        };
        for state in left.iter().rev() {
            self.tree.exit(*state, &mut self.memory, world);
        }
        self.active = kept;
    }

    /// Run the tasks of the active path, root first, and settle what each level
    /// came to.
    pub(super) fn pass(&mut self, delta: f64, world: &mut T::World<'_>) -> Result<(), TickError> {
        let active = self.active;
        let (mut failed, mut overrun, mut first) = (false, false, 0);
        let levels = self.elapsed.iter().zip(&self.fresh);
        for (state, (elapsed, fresh)) in active.iter().zip(levels) {
            let end = first + self.tree.tasks(*state);
            let tasks = self.tasks.get_mut(first..end).ok_or(TickError::Tasks)?;
            let running = running_of(tasks);
            let mut level = Level {
                tasks,
                failed: &mut failed,
                overrun: &mut overrun,
                delta: if *fresh { 0.0 } else { delta },
                elapsed: *elapsed,
                seed: &mut self.seed,
            };
            self.tree.tick(*state, &mut level, &mut self.memory, world);
            self.closed |= (running & !running_of(level.tasks)) << first;
            first = end;
        }
        self.fresh = [false; MAX_DEPTH];
        self.settle()?;
        if overrun {
            return Err(TickError::Tasks);
        }
        Ok(())
    }

    /// Say what each level comes to from the tasks of the active path.
    pub(super) fn settle(&mut self) -> Result<(), TickError> {
        let active = self.active;
        let slots = active.iter().map(|state| self.tree.tasks(*state));
        let mut end: usize = slots.sum();
        let mut below = None;
        for (state, came) in active.iter().zip(&mut self.outcomes).rev() {
            let start = end.saturating_sub(self.tree.tasks(*state));
            let tasks = self.tasks.get(start..end).ok_or(TickError::Tasks)?;
            *came = outcome(tasks, below);
            below = Some(*came);
            end = start;
        }
        Ok(())
    }
}

/// The slots of a level that have not ended, one bit each.
fn running_of<F>(tasks: &[Task<F>]) -> u32 {
    let slots = tasks.iter().take(MAX_TASKS).enumerate();
    slots.fold(0, |held, (slot, task)| {
        let running = matches!(task.status, Status::Running);
        held | u32::from(running) << slot
    })
}
