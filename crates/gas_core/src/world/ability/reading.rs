//! The runs and the last answer of one grant, read without touching them.

use super::ActivationResult;
use crate::identity::AbilityHandle;
use crate::observe::ScopeRow;
use crate::world::World;

impl World {
    /// What `try_activate` answered `handle` last, none when it was never tried. Kept on the
    /// grant for a debugger; a grant made again or restored starts with none.
    pub fn last_activation(&self, handle: AbilityHandle) -> Option<ActivationResult> {
        self.grant_ref(handle)?.last_answer
    }

    /// The runs of `handle` that have not ended, by instance.
    pub fn activation_scopes(&self, handle: AbilityHandle) -> impl Iterator<Item = ScopeRow> + '_ {
        let held = self.entity(handle.entity());
        held.into_iter().flat_map(move |held| {
            let grant = held.abilities.grant(handle).into_iter();
            let instances = grant.flat_map(|grant| &grant.instances);
            instances.filter_map(move |instance| {
                let run = instance.run.as_ref()?;
                let tasks = held.abilities.tasks.iter();
                Some(ScopeRow {
                    handle,
                    activation: run.id,
                    committed: instance.committed,
                    tasks: tasks
                        .filter(|task| task.handle == handle && task.activation == Some(run.id))
                        .count(),
                })
            })
        })
    }
}
