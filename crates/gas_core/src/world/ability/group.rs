//! Several tasks of one run waited on as one: all of them, or the first.

use super::tasks::{Kind, Member, Waiting};
use super::{CancelReason, GroupMode, Outcome, Payload, TaskError};
use crate::identity::{AbilityHandle, ActivationId, TaskId};
use crate::world::{World, lend};
use std::rc::Rc;

impl World {
    /// Wait for several tasks of one run as one. Their own wakes are not told.
    pub(crate) fn start_group(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        activation: Option<ActivationId>,
        mode: GroupMode,
        wanted: &[TaskId],
    ) -> Result<TaskId, TaskError> {
        let held = self.entity(handle.entity()).ok_or(TaskError::Ended)?;
        let fits = |id: &TaskId| {
            let waiting = held.abilities.tasks.iter().any(|task| {
                task.id == *id
                    && task.handle == handle
                    && task.index == index
                    && task.activation == activation
                    && task.group.is_none()
            });
            // One that was over before the group could take it.
            waiting
                || held.abilities.wakes.iter().any(|pending| {
                    pending.wake.task == *id
                        && pending.handle == handle
                        && pending.wake.outcome != Outcome::Progress
                })
        };
        let unique = wanted
            .iter()
            .enumerate()
            .all(|(position, id)| !wanted.iter().take(position).any(|earlier| earlier == id));
        if wanted.is_empty() || !unique || !wanted.iter().all(fits) {
            return Err(TaskError::Members);
        }
        let mut members = lend(&mut self.scratch.members);
        members.extend(wanted.iter().map(|&id| Member {
            id,
            succeeded: None,
        }));
        let group = self.register(handle, index, activation, Kind::Group { mode, members })?;
        for &member in wanted {
            match self.task_mut(member) {
                Some(task) => task.group = Some(group),
                None => self.fold_settled(group, member),
            }
        }
        Ok(group)
    }

    /// Give a group the outcome of a member that was already over.
    fn fold_settled(&mut self, group: TaskId, member: TaskId) {
        let Some(held) = self.entity_mut(group.entity()) else {
            return;
        };
        let wakes = &mut held.abilities.wakes;
        let Some(position) = wakes.iter().position(|pending| pending.wake.task == member) else {
            return;
        };
        let pending = wakes.remove(position);
        self.member_settled(group, member, pending.wake.outcome, pending.wake.payload);
    }

    pub(super) fn member_settled(
        &mut self,
        group: TaskId,
        member: TaskId,
        outcome: Outcome,
        seen: Payload,
    ) {
        let Some(Kind::Group { mode, members }) = self.task_mut(group).map(|task| &mut task.kind)
        else {
            return;
        };
        let succeeded = outcome == Outcome::Succeeded;
        let mode = *mode;
        let Some(index) = members.iter().position(|held| held.id == member) else {
            return;
        };
        if let Some(held) = members.get_mut(index) {
            held.succeeded = Some(succeeded);
        }
        let pending = members.iter().any(|held| held.succeeded.is_none());
        let every = members.iter().all(|held| held.succeeded == Some(true));
        let reason = match outcome {
            Outcome::Cancelled(reason) => reason,
            _ => CancelReason::Manual,
        };
        if mode == GroupMode::Any && succeeded {
            let payload = self.shared_winner(seen);
            self.finish_group(group, Payload::Winner { index, payload });
        } else if mode == GroupMode::All && !succeeded {
            self.cancel_task(group, reason, true);
        } else if every {
            self.finish_group(group, Payload::None);
        } else if !pending {
            self.cancel_task(group, reason, true);
        }
    }

    /// What the winner saw, in the room of one nobody reads any more.
    fn shared_winner(&mut self, seen: Payload) -> Rc<Payload> {
        let mut room = self.scratch.winners.take(|| Payload::None);
        *Rc::make_mut(&mut room) = seen;
        self.scratch.winners.keep(&room);
        room
    }

    fn finish_group(&mut self, group: TaskId, payload: Payload) {
        let Some(task) = self.take_task(group) else {
            return;
        };
        self.stop(&task, CancelReason::Manual);
        match task.group {
            Some(outer) => self.member_settled(outer, group, Outcome::Succeeded, payload),
            None => self.deliver(&task, Outcome::Succeeded, payload),
        }
        self.recycle_task(task);
    }

    /// Keep the room of a task that is over for one to come.
    pub(super) fn recycle_task(&mut self, task: Waiting) {
        if let Kind::Group { mut members, .. } = task.kind {
            members.clear();
            self.scratch.members.push(members);
        }
    }
}
