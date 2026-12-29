//! What the components of an effect do to abilities.

use super::{AbilityDefinition, GrantOptions, GrantSource, RemovalPolicy, grant::Instance};
use crate::effects::{AbilityGrant, ActiveEffect, Component, EffectSpec, GrantRemoval};
use crate::identity::{EffectHandle, EntityId};
use crate::world::{World, lend};
use std::rc::Rc;

/// A grant an application has made ready and not yet given. Dropping it gives
/// nothing.
pub(crate) struct PreparedGrant {
    definition: Rc<AbilityDefinition>,
    instances: Vec<Instance>,
    level: f64,
    input_id: Option<u32>,
    removal: GrantRemoval,
}

impl PreparedGrant {
    pub(crate) fn definition(&self) -> &AbilityDefinition {
        &self.definition
    }

    pub(crate) fn instance_mut(&mut self, index: usize) -> Option<&mut Instance> {
        self.instances.get_mut(index)
    }
}

/// The abilities the components of a spec grant, in order.
fn authored(spec: &EffectSpec) -> impl Iterator<Item = &AbilityGrant> {
    spec.definition
        .components
        .iter()
        .flat_map(|component| match component {
            Component::GrantAbilities(grants) => grants.as_slice(),
            _ => &[],
        })
}

impl World {
    /// Build every ability a spec grants; `None` refuses the application.
    pub(crate) fn prepare_grants(
        &mut self,
        target: EntityId,
        spec: &EffectSpec,
    ) -> Option<Vec<PreparedGrant>> {
        if authored(spec).next().is_none() {
            return Some(Vec::new());
        }
        let held = self.entity(target)?;
        let room = usize::from(self.limits.abilities).saturating_sub(held.abilities.taken());
        self.prepare_grants_within(spec, room, held.suppress_grants)
    }

    /// The same, for a holder that will have `room` abilities left when it takes them.
    pub(crate) fn prepare_grants_within(
        &mut self,
        spec: &EffectSpec,
        room: usize,
        suppressed: bool,
    ) -> Option<Vec<PreparedGrant>> {
        // A list is taken only for a spec that grants: it comes back once it has been given.
        if authored(spec).next().is_none() {
            return Some(Vec::new());
        }
        let mut prepared = lend(&mut self.scratch.grants);
        for grant in authored(spec) {
            if suppressed || prepared.len() >= room {
                return None;
            }
            let definition = self.ability_definition(grant.ability)?;
            let level = match &grant.level {
                Some(scalable) => scalable.evaluate(spec.level),
                None => spec.level,
            };
            if !level.is_finite() || level <= 0.0 {
                return None;
            }
            let instances = self.build_instances(&definition).ok()?;
            prepared.push(PreparedGrant {
                definition,
                instances,
                level,
                input_id: grant.input,
                removal: grant.removal,
            });
        }
        Some(prepared)
    }

    /// Cancel and grant as the components say, in the order authored.
    pub(crate) fn ability_components_applied(
        &mut self,
        target: EntityId,
        spec: &Rc<EffectSpec>,
        handle: Option<EffectHandle>,
        mut ready: Vec<PreparedGrant>,
    ) {
        let definition = Rc::clone(&spec.definition);
        let mut prepared = ready.drain(..);
        for component in &definition.components {
            match component {
                Component::CancelAbilities(query) => {
                    self.cancel_abilities_matching(target, query, None);
                }
                Component::GrantAbilities(grants) => {
                    for grant in prepared.by_ref().take(grants.len()) {
                        if let Some(handle) = handle {
                            self.give_prepared(target, handle, grant);
                        }
                    }
                }
                Component::BlockAbilities(_) => self.request_reevaluation(target),
                _ => {}
            }
        }
        drop(prepared);
        if ready.capacity() > 0 {
            self.scratch.grants.push(ready);
        }
    }

    pub(crate) fn give_prepared(
        &mut self,
        target: EntityId,
        effect: EffectHandle,
        grant: PreparedGrant,
    ) {
        // The effect may have left while an earlier grant was being given.
        if self.effect(effect).is_none() {
            return;
        }
        let options = GrantOptions {
            level: grant.level,
            input_id: grant.input_id,
            source: Some(GrantSource::Effect(effect)),
            ..GrantOptions::default()
        };
        let Ok(handle) = self.commit_grant(target, grant.definition, grant.instances, options)
        else {
            return;
        };
        match self.effect_mut(effect) {
            Some(active) => active.granted_abilities.push((handle, grant.removal)),
            // It left while the grant was being told.
            None => self.take_back(handle, grant.removal),
        }
    }

    fn take_back(&mut self, handle: crate::identity::AbilityHandle, removal: GrantRemoval) {
        let policy = match removal {
            GrantRemoval::CancelAndRemove => RemovalPolicy::CancelImmediately,
            GrantRemoval::RemoveOnActiveEnd => RemovalPolicy::AfterActiveEnd,
            GrantRemoval::Keep => return,
        };
        // An ability that is already gone needs nothing more.
        let _gone = self.remove_ability(handle, policy);
    }

    /// An effect left: take back what it granted.
    pub(crate) fn ability_components_removed(&mut self, active: &ActiveEffect) {
        for &(handle, removal) in &active.granted_abilities {
            self.take_back(handle, removal);
        }
        let blocked = active
            .spec
            .definition
            .components
            .iter()
            .any(|component| matches!(component, Component::BlockAbilities(_)));
        if blocked && let Some(handle) = active.handle {
            self.request_reevaluation(handle.entity());
        }
    }
}
