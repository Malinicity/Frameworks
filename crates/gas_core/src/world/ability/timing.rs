//! The tasks that live on time, moved once an update.

use super::tasks::{Kind, MAX_WAKES};
use super::{CancelReason, Payload, TaskCx, TaskStep, Wait};
use crate::effects::TICK_EPSILON_SECONDS;
use crate::identity::{EntityId, TaskId};
use crate::world::{World, lend};
use std::rc::Rc;

impl World {
    pub(super) fn apply_step(&mut self, id: TaskId, step: TaskStep) {
        match step {
            TaskStep::Pending => {}
            TaskStep::Succeeded(payload) => self.succeed_task(id, payload),
            TaskStep::Cancelled(reason) => self.cancel_task(id, reason, true),
        }
    }

    /// Move the tasks that live on time.
    pub(crate) fn advance_tasks(&mut self, entity: EntityId, delta: f64) {
        let Some(held) = self.entity(entity) else {
            return;
        };
        if held.abilities.tasks.is_empty() {
            return;
        }
        let epoch = held.epoch;
        let mut list = lend(&mut self.scratch.tasks);
        if let Some(held) = self.entity(entity) {
            list.extend(held.abilities.tasks.iter().map(|task| task.id));
        }
        for &id in &list {
            if self.entity(entity).is_none_or(|held| held.epoch != epoch) {
                break;
            }
            self.advance_task(id, delta);
        }
        list.clear();
        self.scratch.tasks.push(list);
    }

    fn advance_task(&mut self, id: TaskId, delta: f64) {
        let Some(task) = self.task_mut(id) else {
            return;
        };
        let handle = task.handle;
        match &mut task.kind {
            Kind::Wait {
                wait,
                elapsed,
                count,
            } => {
                *elapsed += delta;
                let (elapsed, done) = (*elapsed, *count);
                match wait {
                    Wait::Delay(duration) if elapsed >= duration.max(0.0) => {
                        self.succeed_task(id, Payload::None);
                    }
                    Wait::Repeat { interval, times } => {
                        let due = ((elapsed + TICK_EPSILON_SECONDS) / *interval).floor();
                        let (times, owed) = (*times, (due as u32).saturating_sub(done));
                        self.repeat(id, owed, times);
                    }
                    Wait::Until {
                        condition,
                        give_up_after,
                    } => {
                        let (condition, patience) = (Rc::clone(condition), *give_up_after);
                        if condition(self, handle.entity()) {
                            self.succeed_task(id, Payload::None);
                        } else if patience > 0.0 && elapsed >= patience {
                            self.cancel_task(id, CancelReason::Ended, true);
                        }
                    }
                    Wait::Sync { give_up_after, .. }
                        if *give_up_after > 0.0 && elapsed >= *give_up_after =>
                    {
                        self.succeed_task(id, Payload::Synced { timed_out: true });
                    }
                    _ => {}
                }
            }
            Kind::Custom(custom) => {
                let custom = Rc::clone(custom);
                let mut cx = TaskCx {
                    world: self,
                    task: id,
                    handle,
                };
                let step = custom.advance(&mut cx, delta);
                self.apply_step(id, step);
            }
            Kind::Group { .. } => {}
        }
    }

    fn repeat(&mut self, id: TaskId, owed: u32, times: u32) {
        for _ in 0..owed.min(MAX_WAKES as u32) {
            let Some(Kind::Wait { count, .. }) = self.task_mut(id).map(|task| &mut task.kind)
            else {
                return;
            };
            let repetition = *count;
            *count += 1;
            self.report_task(id, Payload::Repeated(repetition));
            if times > 0 && repetition + 1 >= times {
                self.succeed_task(id, Payload::None);
                return;
            }
        }
    }
}
