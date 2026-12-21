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
        let cue = spec.definition.cues.get(binding)?;
        let held = self.entity(target)?;
        let mut params = CueParams::new(cue.tag);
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
        if let Some(tags) = &spec.source_tags {
            params.source_tags.clone_from(tags);
        }
        params
            .target_tags
            .extend(held.tags.tags().map(|(tag, _)| tag));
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
        Some(params)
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

    fn cue_told(&self, entity: EntityId, mut params: CueParams) -> Option<Rc<CueParams>> {
        let held = self.accepting(entity)?;
        if held.cues_suppressed {
            return None;
        }
        params.target = params.target.or(Some(entity));
        Some(Rc::new(params))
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
