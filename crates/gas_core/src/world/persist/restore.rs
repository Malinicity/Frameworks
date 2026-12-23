//! Putting a record on an entity. Everything that could be refused is judged and built first,
//! then the entity is reset and filled, so that a refusal leaves it as it was.

use super::RestoreError;
use super::load::{Saved, SavedEffect};
use crate::effects::{ActiveEffect, Component, EffectSpec};
use crate::identity::{AttributeId, EntityId};
use crate::net::Catalog;
use crate::tags::TagId;
use crate::values::is_equal_approx;
use crate::world::ability::{Instance, PreparedGrant};
use crate::world::publish::status_of;
use crate::world::{AbilityDefinition, CuePhase, GrantOptions, Notice, World};
use std::rc::Rc;

/// The instances and grants a record needs, built while the entity is still whole.
struct Built {
    direct: Vec<(Rc<AbilityDefinition>, Vec<Instance>, GrantOptions)>,
    granted: Vec<Vec<PreparedGrant>>,
}

impl World {
    /// Replace what `entity` holds with a record written by [`World::save`]. The entity is reset
    /// first, so what another system had put on it is gone and that system puts it again: restore
    /// the entity, then its equipment and its state trees. It keeps its attribute sets, so it
    /// must have the sets the record names.
    pub fn restore(
        &mut self,
        entity: EntityId,
        catalog: &Catalog,
        bytes: &[u8],
    ) -> Result<(), RestoreError> {
        self.accepting(entity).ok_or(RestoreError::Gone)?;
        let mut saved = self.decode(entity, catalog, bytes)?;
        let built = self.prepare_restore(entity, &mut saved)?;
        self.reset(entity).map_err(|_| RestoreError::Gone)?;
        self.install(entity, saved, built);
        Ok(())
    }

    fn prepare_restore(&self, entity: EntityId, saved: &mut Saved) -> Result<Built, RestoreError> {
        self.fits(saved)?;
        let suppressed = self
            .accepting(entity)
            .ok_or(RestoreError::Gone)?
            .suppress_grants;
        let mut room = usize::from(self.limits.abilities);
        let mut direct = Vec::with_capacity(saved.abilities.len());
        for (definition, options) in std::mem::take(&mut saved.abilities) {
            if suppressed {
                return Err(RestoreError::Suppressed);
            }
            room = room.checked_sub(1).ok_or(RestoreError::Capacity)?;
            let instances = self
                .build_instances(&definition)
                .map_err(|_| RestoreError::Instantiation)?;
            direct.push((definition, instances, options));
        }
        let mut granted = Vec::with_capacity(saved.effects.len());
        for effect in &saved.effects {
            let grants = self
                .prepare_grants_within(&effect.spec, room, suppressed)
                .ok_or(RestoreError::Instantiation)?;
            room = room.saturating_sub(grants.len());
            granted.push(grants);
        }
        Ok(Built { direct, granted })
    }

    /// Whether the record fits the capacities an entity has.
    fn fits(&self, saved: &Saved) -> Result<(), RestoreError> {
        let modifiers: usize = saved
            .effects
            .iter()
            .map(|effect| effect.contributions.len())
            .sum();
        let mut tags: Vec<TagId> = saved.tags.iter().map(|(tag, _)| *tag).collect();
        for effect in &saved.effects {
            tags.extend(effect.spec.definition.granted_tags());
        }
        tags.sort_unstable();
        tags.dedup();
        let fits = saved.effects.len() <= usize::from(self.limits.effects)
            && modifiers <= usize::from(self.limits.modifiers)
            && tags.len() <= self.limits.tags as usize;
        if fits {
            Ok(())
        } else {
            Err(RestoreError::Capacity)
        }
    }

    /// Fill the reset entity. Listeners are told as it goes: what they do stays, and if one of
    /// them resets the entity nothing more is put on the new life.
    fn install(&mut self, entity: EntityId, saved: Saved, built: Built) {
        let Some(life) = self.life(entity) else {
            return;
        };
        // The abilities come last, so that no tag coming back wakes one. Their places are kept.
        let mut left = built.direct.len();
        self.keep_places(entity, left);
        self.begin_mutation(entity);
        let mut receipts = self.receipts();
        for &(tag, holds) in &saved.tags {
            if !self.stage_tag_count(entity, tag, holds, &mut receipts) {
                self.emit(entity, Notice::TagRefused(tag));
            }
        }
        self.publish_tags(entity, receipts);
        for (effect, grants) in saved.effects.into_iter().zip(built.granted) {
            if self.life(entity) != Some(life) {
                break;
            }
            self.install_effect(entity, effect, grants);
        }
        if self.life(entity) == Some(life) {
            self.install_bases(entity, &saved.bases);
            // The record holds what was already judged: what an item still has to bring back
            // must not inhibit an effect for the moment it is missing.
            self.forget_what_moved(entity);
        }
        self.end_mutation(entity);
        for (definition, instances, options) in built.direct {
            if self.life(entity) != Some(life) {
                break;
            }
            left = left.saturating_sub(1);
            self.keep_places(entity, left);
            // The place was counted and kept: only an entity that is gone refuses.
            if self
                .commit_grant(entity, definition, instances, options)
                .is_err()
            {
                break;
            }
        }
        self.keep_places(entity, 0);
    }

    fn keep_places(&mut self, entity: EntityId, places: usize) {
        if let Some(held) = self.entity_mut(entity) {
            held.abilities.kept = places;
        }
    }

    /// Put one effect back without applying it: no execution, no chain, no event and no cue of
    /// its application. Its persistent cues play again.
    fn install_effect(&mut self, entity: EntityId, saved: SavedEffect, grants: Vec<PreparedGrant>) {
        let SavedEffect {
            spec,
            stack_count,
            clock,
            inhibited,
            contributions,
        } = saved;
        let spec: Rc<EffectSpec> = Rc::new(spec);
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        let Some(handle) = held.handles.effect() else {
            return;
        };
        held.orders += 1;
        let order = held.orders;
        let mut active = ActiveEffect::new(Rc::clone(&spec), order, Some(handle));
        active.stack_count = stack_count;
        active.contributions = contributions;
        for made in &mut active.contributions {
            made.application = order;
        }
        active.granted_tags.extend(spec.definition.granted_tags());
        active.inhibited = inhibited;
        active.set_clock(clock);
        held.effects.push(active);
        held.index_added(held.effects.len() - 1);
        if !inhibited {
            let receipts = self.stage_attachment(entity, handle, true);
            let moved = self.recompose(entity);
            self.create_bindings(entity, handle);
            self.publish_tags(entity, receipts);
            self.publish_attributes(entity, moved, Some(&spec));
            self.set_cues(entity, handle, CuePhase::Add);
        }
        for grant in grants {
            self.give_prepared(entity, handle, grant);
        }
        let blocks = spec
            .definition
            .components
            .iter()
            .any(|component| matches!(component, Component::BlockAbilities(_)));
        if blocks {
            self.request_reevaluation(entity);
        }
        self.emit(entity, Notice::EffectAdded(handle));
    }

    fn install_bases(&mut self, entity: EntityId, bases: &[(AttributeId, f64)]) {
        // A value may be held down by one written after it: write again until none is.
        for _ in 0..bases.len() {
            let mut held_down = false;
            for &(attribute, value) in bases {
                if let Err(error) = self.set_base(entity, attribute, value) {
                    let refusal = crate::effects::Refusal::new(status_of(error), attribute);
                    self.emit(entity, Notice::Refused(refusal));
                }
                let written = self
                    .attributes(entity)
                    .and_then(|held| held.base(attribute));
                held_down |= !written.is_some_and(|written| is_equal_approx(written, value));
            }
            if !held_down {
                break;
            }
        }
    }
}
