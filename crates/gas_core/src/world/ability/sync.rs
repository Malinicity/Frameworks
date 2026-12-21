//! Sync points: waits that pass once the ends they name have arrived.

use super::tasks::Kind;
use super::{CancelReason, Payload, SyncNeeds, SyncSide, Wait};
use crate::identity::{EntityId, PredictionKey, TaskId};
use crate::world::World;

/// The count of a sync wait keeps who arrived, one bit for each end.
fn arrival(side: SyncSide) -> u32 {
    match side {
        SyncSide::Server => 1,
        SyncSide::Client => 2,
    }
}

fn passes(needs: SyncNeeds, arrived: u32) -> bool {
    let needed = match needs {
        SyncNeeds::Server => arrival(SyncSide::Server),
        SyncNeeds::Client => arrival(SyncSide::Client),
        SyncNeeds::Both => arrival(SyncSide::Server) | arrival(SyncSide::Client),
    };
    arrived & needed == needed
}

impl World {
    /// One end reached the sync point of a task.
    pub fn sync_arrive(&mut self, task: TaskId, side: SyncSide) {
        let Some(Kind::Wait {
            wait: Wait::Sync { needs, .. },
            count,
            ..
        }) = self.task_mut(task).map(|held| &mut held.kind)
        else {
            return;
        };
        *count |= arrival(side);
        if passes(*needs, *count) {
            self.succeed_task(task, Payload::Synced { timed_out: false });
        }
    }

    /// The authority answered the guess under `key`.
    pub(crate) fn sync_answered(&mut self, entity: EntityId, key: PredictionKey, accepted: bool) {
        let waiting: Vec<TaskId> = self
            .entity(entity)
            .into_iter()
            .flat_map(|held| held.abilities.tasks.iter())
            .filter(|task| {
                matches!(
                    &task.kind,
                    Kind::Wait { wait: Wait::Sync { key: Some(held), .. }, .. } if *held == key
                )
            })
            .map(|task| task.id)
            .collect();
        for task in waiting {
            if accepted {
                self.sync_arrive(task, SyncSide::Server);
            } else {
                self.cancel_task(task, CancelReason::Aborted, true);
            }
        }
    }
}
