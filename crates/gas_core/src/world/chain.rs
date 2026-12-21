//! Effects that apply other effects.

use super::{Notice, World};
use crate::effects::{
    ActiveEffect, Conditional, EffectLink, EffectSpec, EvaluationStatus, Refusal, RemovalReason,
};
use crate::identity::EntityId;
use std::rc::Rc;

impl World {
    /// An application of `link` that follows from `parent`.
    fn child(
        &mut self,
        entity: EntityId,
        link: &EffectLink,
        parent: &EffectSpec,
    ) -> Option<EffectSpec> {
        let definition = match link {
            EffectLink::Owned(definition) => Some(Rc::clone(definition)),
            EffectLink::Named(id) => self.definition(*id),
        };
        let Some(definition) = definition else {
            let missing = Refusal::of(EvaluationStatus::InvalidSpec);
            self.emit(entity, Notice::Refused(missing));
            return None;
        };
        let mut child = EffectSpec::new(definition, parent.context, parent.level);
        child.source = parent.source;
        child.chain_depth = parent.chain_depth.saturating_add(1);
        Some(child)
    }

    fn admits(&self, entity: EntityId, conditional: &Conditional, parent: &EffectSpec) -> bool {
        let target = &conditional.target_query;
        let source = &conditional.source_query;
        (target.is_empty()
            || self
                .entity(entity)
                .is_some_and(|held| target.matches(&held.tags)))
            && (source.is_empty()
                || parent
                    .source
                    .and_then(|source| self.entity(source))
                    .is_some_and(|held| source.matches(&held.tags)))
    }

    fn accepts(&self, entity: EntityId, epoch: u64) -> bool {
        self.entity(entity)
            .is_some_and(|held| !held.cleaning && held.epoch == epoch)
    }

    fn apply_matching(
        &mut self,
        entity: EntityId,
        conditionals: &[Conditional],
        parent: &EffectSpec,
        epoch: u64,
    ) {
        for conditional in conditionals {
            if !self.accepts(entity, epoch) {
                return;
            }
            if !self.admits(entity, conditional, parent) {
                continue;
            }
            if let Some(mut child) = self.child(entity, &conditional.effect, parent) {
                child.source_tags.clone_from(&parent.source_tags);
                self.apply_spec(entity, &mut child);
            }
        }
    }

    pub(super) fn fire_on_application(&mut self, entity: EntityId, spec: &Rc<EffectSpec>) {
        let definition = Rc::clone(&spec.definition);
        let (Some(additional), Some(epoch)) = (
            definition.additional(),
            self.entity(entity).map(|held| held.epoch),
        ) else {
            return;
        };
        self.apply_matching(entity, &additional.on_application, spec, epoch);
    }

    pub(super) fn fire_on_removal(
        &mut self,
        entity: EntityId,
        active: &ActiveEffect,
        reason: RemovalReason,
    ) {
        let natural = match reason {
            RemovalReason::Cleanup | RemovalReason::GrantFailed => return,
            RemovalReason::NaturalExpiration => true,
            _ => false,
        };
        let spec = Rc::clone(&active.spec);
        let (Some(additional), Some(epoch)) = (
            spec.definition.additional(),
            self.entity(entity).map(|held| held.epoch),
        ) else {
            return;
        };
        let first = if natural {
            &additional.on_natural_expiration
        } else {
            &additional.on_premature_removal
        };
        self.apply_matching(entity, first, &spec, epoch);
        self.apply_matching(entity, &additional.on_any_removal, &spec, epoch);
    }

    pub(super) fn fire_from_execution(
        &mut self,
        entity: EntityId,
        links: &[EffectLink],
        parent: &EffectSpec,
    ) {
        let Some(epoch) = self.entity(entity).map(|held| held.epoch) else {
            return;
        };
        for link in links {
            if !self.accepts(entity, epoch) {
                return;
            }
            if let Some(mut child) = self.child(entity, link, parent) {
                child.source_tags.clone_from(&parent.source_tags);
                self.apply_spec(entity, &mut child);
            }
        }
    }

    pub(super) fn apply_overflow_effects(
        &mut self,
        entity: EntityId,
        links: &[EffectLink],
        incoming: &EffectSpec,
    ) {
        for link in links {
            if self.entity(entity).is_none_or(|held| held.cleaning) {
                return;
            }
            if let Some(mut child) = self.child(entity, link, incoming) {
                self.apply_spec(entity, &mut child);
            }
        }
    }
}
