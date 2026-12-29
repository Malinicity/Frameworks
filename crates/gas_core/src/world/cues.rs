//! Cues asked for directly, and what a cue of an effect is told.

use super::{CuePhase, Notice, World};
use crate::effects::EffectSpec;
use crate::identity::{AbilityHandle, ActivationId, CueHandle, EffectHandle, EntityId};
use crate::signals::CueParams;
use std::rc::Rc;

/// A cue that plays until somebody stops it.
#[derive(Debug)]
pub(super) struct ActiveCue {
    handle: CueHandle,
    /// The run that started it, when one did.
    run: Option<(AbilityHandle, ActivationId)>,
    params: Rc<CueParams>,
}

impl World {
    /// What the cue of `binding` is told, read now.
    pub fn cue_params(
        &self,
        target: EntityId,
        spec: &EffectSpec,
        effect: Option<EffectHandle>,
        binding: usize,
    ) -> Option<CueParams> {
        let tag = spec.definition.cues.get(binding)?.tag;
        let mut params = CueParams::new(tag);
        self.fill_cue_params(target, spec, effect, binding, &mut params)
            .then_some(params)
    }

    /// [`World::cue_params`] into a value the caller keeps, whose lists keep their room, so
    /// that asking again asks the allocator for nothing. `false`, with `params` as it was,
    /// when the target is gone or the effect has no such cue.
    pub fn fill_cue_params(
        &self,
        target: EntityId,
        spec: &EffectSpec,
        effect: Option<EffectHandle>,
        binding: usize,
        params: &mut CueParams,
    ) -> bool {
        let Some(cue) = spec.definition.cues.get(binding) else {
            return false;
        };
        let Some(held) = self.entity(target) else {
            return false;
        };
        let mut source_tags = std::mem::take(&mut params.source_tags);
        let mut target_tags = std::mem::take(&mut params.target_tags);
        source_tags.clear();
        target_tags.clear();
        if let Some(tags) = &spec.source_tags {
            source_tags.extend_from_slice(tags);
        }
        target_tags.extend(held.tags.tags().map(|(tag, _)| tag));
        *params = CueParams {
            source_tags,
            target_tags,
            ..CueParams::new(cue.tag)
        };
        params.instigator = spec.context.instigator;
        params.causer = spec.context.causer;
        params.source_object = spec.context.source_object;
        params.target = Some(target);
        params.effect = effect;
        params.stack_count = spec.stack_count;
        params.effect_level = spec.level;
        if let Some(ability) = spec.context.ability
            && let Some(reading) = self.ability(ability)
        {
            params.ability_level = reading.level;
        }
        if let Some(aimed) = &spec.aimed {
            params.hit = aimed.first_hit_for(self.effect_target(target)).copied();
        }
        let measured = match cue.magnitude_attribute {
            Some(reference) => held
                .attributes
                .read(reference)
                .map_or(0.0, |reading| reading.current),
            None => spec.level,
        };
        params.set_magnitude(measured, cue.min_level, cue.max_level);
        true
    }

    /// Stop or allow the cues of an entity. Those already playing go on.
    pub fn suppress_cues(&mut self, entity: EntityId, suppressed: bool) -> bool {
        match self.entity_mut(entity) {
            Some(held) => {
                held.cues_suppressed = suppressed;
                true
            }
            None => false,
        }
    }

    fn cue_told(&mut self, entity: EntityId, mut params: CueParams) -> Option<Rc<CueParams>> {
        let held = self.accepting(entity)?;
        if held.cues_suppressed {
            return None;
        }
        params.target = params.target.or(Some(entity));
        Some(self.shared_cue(params))
    }

    /// What is told of a cue, in the room of one nobody reads any more.
    fn shared_cue(&mut self, params: CueParams) -> Rc<CueParams> {
        let tag = params.tag;
        let mut room = self.scratch.cue_params.take(|| CueParams::new(tag));
        *Rc::make_mut(&mut room) = params;
        self.scratch.cue_params.keep(&room);
        room
    }

    /// Play a cue once.
    pub fn execute_cue(&mut self, entity: EntityId, params: CueParams) -> bool {
        let Some(params) = self.cue_told(entity, params) else {
            return false;
        };
        let phase = CuePhase::Execute;
        self.emit(
            entity,
            Notice::DirectCue {
                phase,
                handle: None,
                params,
            },
        );
        true
    }

    /// Start a cue that plays until it is removed.
    pub fn add_cue(&mut self, entity: EntityId, params: CueParams) -> Option<CueHandle> {
        self.start_cue(entity, params, None)
    }

    pub(super) fn start_cue(
        &mut self,
        entity: EntityId,
        params: CueParams,
        run: Option<(AbilityHandle, ActivationId)>,
    ) -> Option<CueHandle> {
        let params = self.cue_told(entity, params)?;
        let held = self.entity_mut(entity)?;
        let handle = held.handles.cue()?;
        held.cues.push(ActiveCue {
            handle,
            run,
            params: Rc::clone(&params),
        });
        let phase = CuePhase::Add;
        self.emit(
            entity,
            Notice::DirectCue {
                phase,
                handle: Some(handle),
                params,
            },
        );
        Some(handle)
    }

    /// The cues started with [`World::add_cue`] that still play, the oldest first, each with the
    /// handle that removes it. After a restore this is how their new handles are found. What a
    /// run started stops with it and is not listed.
    pub fn added_cues(&self, entity: EntityId) -> impl Iterator<Item = (CueHandle, &CueParams)> {
        self.entity(entity)
            .into_iter()
            .flat_map(|held| held.cues.iter())
            .filter(|cue| cue.run.is_none())
            .map(|cue| (cue.handle, &*cue.params))
    }

    /// The cues `run` of `ability` started that still play, the oldest first.
    pub(super) fn run_cues(
        &self,
        ability: AbilityHandle,
        run: ActivationId,
    ) -> impl Iterator<Item = (CueHandle, &CueParams)> {
        self.entity(ability.entity())
            .into_iter()
            .flat_map(|held| held.cues.iter())
            .filter(move |cue| cue.run == Some((ability, run)))
            .map(|cue| (cue.handle, &*cue.params))
    }

    /// The cues that play and were started by a run.
    pub(super) fn cues_of_runs(&self, entity: EntityId) -> impl Iterator<Item = CueHandle> {
        self.entity(entity)
            .into_iter()
            .flat_map(|held| held.cues.iter())
            .filter(|cue| cue.run.is_some())
            .map(|cue| cue.handle)
    }

    /// Start a saved cue again, for the run that had started it if one had. It is kept even
    /// where cues are suppressed, and then not told.
    pub(super) fn put_back_cue(
        &mut self,
        entity: EntityId,
        params: CueParams,
        run: Option<(AbilityHandle, ActivationId)>,
    ) {
        if self.entity(entity).is_none() {
            return;
        }
        let params = self.shared_cue(params);
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        let Some(handle) = held.handles.cue() else {
            return;
        };
        let silenced = held.cues_suppressed;
        held.cues.push(ActiveCue {
            handle,
            run,
            params: Rc::clone(&params),
        });
        if !silenced {
            let phase = CuePhase::Add;
            self.emit(
                entity,
                Notice::DirectCue {
                    phase,
                    handle: Some(handle),
                    params,
                },
            );
        }
    }

    pub fn remove_cue(&mut self, entity: EntityId, handle: CueHandle) -> bool {
        self.stop_first(entity, |cue| cue.handle == handle)
    }

    /// Remove a cue only if `run` of `ability` started it.
    pub(super) fn remove_run_cue(
        &mut self,
        ability: AbilityHandle,
        run: ActivationId,
        handle: CueHandle,
    ) -> bool {
        self.stop_first(ability.entity(), |cue| {
            cue.handle == handle && cue.run == Some((ability, run))
        })
    }

    /// Remove every cue that was asked for directly.
    pub fn remove_all_cues(&mut self, entity: EntityId) {
        while self.stop_first(entity, |_| true) {}
    }

    /// Stop what a run started; every run of the ability when none is named.
    pub(super) fn end_run_cues(&mut self, ability: AbilityHandle, run: Option<ActivationId>) {
        while self.stop_first(ability.entity(), |cue| {
            cue.run.is_some_and(|(owner, started)| {
                owner == ability && run.is_none_or(|run| run == started)
            })
        }) {}
    }

    fn stop_first(&mut self, entity: EntityId, wanted: impl Fn(&ActiveCue) -> bool) -> bool {
        let Some(held) = self.entity_mut(entity) else {
            return false;
        };
        let Some(position) = held.cues.iter().position(wanted) else {
            return false;
        };
        let cue = held.cues.remove(position);
        let phase = CuePhase::Remove;
        self.emit(
            entity,
            Notice::DirectCue {
                phase,
                handle: Some(cue.handle),
                params: cue.params,
            },
        );
        true
    }
}
