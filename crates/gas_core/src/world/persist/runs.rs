//! The runs that are going: written with what each one holds, and put on the grants of another
//! entity without activating or paying anything again.

use super::load::{count, maybe};
use super::pending::Placed;
use super::restore::Direct;
use super::save;
use super::scholar::{AbilityRef, SavedCue, SavedRun, Scholar};
use super::scribe::Scribe;
use super::{MAX_SNAPSHOT, RestoreError, SaveError};
use crate::identity::{AbilityHandle, ActivationId, EntityId};
use crate::tags::TagId;
use crate::world::ability::{PreparedGrant, Run};
use crate::world::entity::Entity;
use crate::world::{ActivationContext, World};
use snapshot::{Reader, SnapshotError};
use std::rc::Rc;

/// One run of the entity being saved.
pub(super) struct Running {
    pub handle: AbilityHandle,
    pub index: usize,
    pub activation: ActivationId,
}

/// The runs of an entity, the oldest first, which is the order of the record.
pub(super) fn running(held: &Entity) -> Vec<Running> {
    let mut runs: Vec<Running> = held
        .abilities
        .grants
        .iter()
        .flat_map(|grant| {
            let instances = grant.instances.iter().enumerate();
            instances.filter_map(|(index, instance)| {
                instance.run.as_ref().map(|run| Running {
                    handle: grant.handle,
                    index,
                    activation: run.id,
                })
            })
        })
        .collect();
    runs.sort_by_key(|run| run.activation);
    runs
}

impl World {
    pub(super) fn write_runs(&self, scribe: &mut Scribe<'_>) -> Result<(), SaveError> {
        let (held, runs) = (scribe.held, scribe.runs);
        save::count(scribe.writer, runs.len())?;
        let mut cues = Vec::new();
        for going in runs {
            let refused = SaveError::NotResumable(going.handle);
            scribe.unsaved = refused;
            // A grant that is leaving is not written, so neither is what it runs.
            let grant = held.abilities.grant(going.handle);
            if grant.is_none_or(|grant| grant.pending_remove || grant.retiring) {
                return Err(refused);
            }
            let instance = self.settled_run(going.handle, going.index).ok_or(refused)?;
            let run = instance.run.as_ref().ok_or(refused)?;
            let state = instance.ability.save_run(self).ok_or(refused)?;
            // Refuses a grant that another system brings back.
            scribe.ability(going.handle)?;
            scribe.writer.bool(run.cancelable.is_some());
            if let Some(cancelable) = run.cancelable {
                scribe.writer.bool(cancelable);
            }
            scribe.writer.bool(instance.committed);
            scribe.context(run.context.effect.as_ref())?;
            scribe.writer.bool(run.context.event.is_some());
            if let Some(event) = &run.context.event {
                scribe.event(event)?;
            }
            scribe
                .writer
                .bytes(&state)
                .map_err(|_| SaveError::TooLarge)?;
            let started: Vec<_> = self.run_cues(going.handle, going.activation).collect();
            save::count(scribe.writer, started.len())?;
            for (handle, params) in started {
                scribe.unsaved = SaveError::UnsavedCue(handle);
                scribe.cue(params)?;
                cues.push(handle);
            }
        }
        // One whose run is on its way out has nothing to come back with.
        match self
            .cues_of_runs(scribe.entity)
            .find(|cue| !cues.contains(cue))
        {
            Some(cue) => Err(SaveError::UnsavedCue(cue)),
            None => Ok(()),
        }
    }

    pub(super) fn read_runs(scholar: &mut Scholar<'_, '_>) -> Result<Vec<SavedRun>, RestoreError> {
        let mut runs = Vec::new();
        for _ in 0..count(scholar.reader)? {
            let ability = scholar.ability()?;
            if ability == AbilityRef::Gone {
                return Err(SnapshotError::Invalid.into());
            }
            let cancelable = maybe(scholar.reader, Reader::bool)?;
            let committed = scholar.reader.bool()?;
            let effect = scholar.context()?;
            let event = if scholar.reader.bool()? {
                // A run of a removed event goes on without it.
                scholar.event()?
            } else {
                None
            };
            let state = scholar.reader.bytes(MAX_SNAPSHOT)?.to_vec();
            let mut cues: Vec<SavedCue> = Vec::new();
            for _ in 0..count(scholar.reader)? {
                cues.extend(scholar.cue()?);
            }
            runs.push(SavedRun {
                ability,
                cancelable,
                committed,
                effect,
                event,
                state,
                cues,
            });
        }
        Ok(runs)
    }

    /// Put the runs on the grants that are back, oldest first, with their cues. Says which
    /// instance of which grant has which run now.
    pub(super) fn resume_runs(
        &mut self,
        entity: EntityId,
        runs: Vec<SavedRun>,
        instances: &[Option<usize>],
        placed: &mut Placed,
    ) -> Vec<(AbilityHandle, usize, ActivationId)> {
        let life = self.life(entity);
        let first = self.reserve_activations(entity, runs.len());
        // Every run gets its names before any is described: a command may name one.
        for (number, (run, index)) in (first..).zip(runs.iter().zip(instances)) {
            let handle = index.and_then(|_| self.placed_ability(entity, run.ability, placed));
            let named = handle.map(|handle| (handle, ActivationId::new(number)));
            placed.runs.push(named);
        }
        let mut resumed = Vec::with_capacity(runs.len());
        let named = placed.runs.clone();
        for ((run, &index), named) in runs.into_iter().zip(instances).zip(named) {
            if self.life(entity) != life {
                break;
            }
            let (Some(index), Some((handle, activation))) = (index, named) else {
                continue;
            };
            let context = ActivationContext {
                effect: self.placed_context(entity, run.effect, placed),
                event: run
                    .event
                    .map(|event| Rc::new(self.placed_event(entity, event, placed))),
            };
            let going = Run {
                id: activation,
                context,
                cancelable: run.cancelable,
                activated: true,
            };
            self.attach_run(handle, index, going, run.committed);
            for cue in run.cues {
                if self.is_activation_current(handle, activation) {
                    self.place_cue(entity, cue, placed, Some((handle, activation)));
                }
            }
            resumed.push((handle, index, activation));
        }
        resumed
    }
}

/// Give each saved run an instance of those built for its grant and let it take back its state.
/// The instance stays busy until the run is on it. Returns where each run goes, nowhere for one
/// of a removed ability, and the tags the running abilities own.
pub(super) fn keep_instances(
    runs: &[SavedRun],
    direct: &mut [Direct],
    granted: &mut [Option<Vec<PreparedGrant>>],
) -> Result<(Vec<Option<usize>>, Vec<TagId>), RestoreError> {
    let mut places = Vec::with_capacity(runs.len());
    let mut owned = Vec::new();
    for (at, run) in runs.iter().enumerate() {
        let removed = match run.ability {
            AbilityRef::Direct(grant) => matches!(direct.get(grant), Some(None)),
            AbilityRef::Granted(effect, _) => matches!(granted.get(effect), Some(None)),
            AbilityRef::Lapsed => true,
            AbilityRef::Gone => false,
        };
        if removed {
            places.push(None);
            continue;
        }
        let index = runs
            .iter()
            .take(at)
            .filter(|earlier| earlier.ability == run.ability)
            .count();
        let instance =
            match run.ability {
                AbilityRef::Direct(grant) => direct
                    .get_mut(grant)
                    .and_then(Option::as_mut)
                    .and_then(|built| {
                        owned.extend_from_slice(&built.0.activation_owned_tags);
                        built.1.get_mut(index)
                    }),
                AbilityRef::Granted(effect, grant) => granted
                    .get_mut(effect)
                    .and_then(Option::as_mut)
                    .and_then(|grants| grants.get_mut(grant))
                    .and_then(|built| {
                        owned.extend_from_slice(&built.definition().activation_owned_tags);
                        built.instance_mut(index)
                    }),
                AbilityRef::Gone | AbilityRef::Lapsed => None,
            };
        let instance = instance.ok_or(RestoreError::Capacity)?;
        if !instance.ability.load_run(&run.state) {
            return Err(RestoreError::NotResumable);
        }
        instance.busy += 1;
        places.push(Some(index));
    }
    Ok((places, owned))
}
