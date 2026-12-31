//! Putting a record on an entity. Everything that could be refused is judged and built first,
//! then the entity is reset and filled, so that a refusal leaves it as it was.

use super::RestoreError;
use super::load::{Saved, SavedEffect};
use super::pending::Placed;
use super::runs::keep_instances;
use crate::effects::{ActiveEffect, Component, EffectSpec};
use crate::identity::{AttributeId, EffectHandle, EntityId};
use crate::net::Catalog;
use crate::tags::TagId;
use crate::values::is_equal_approx;
use crate::world::ability::{Instance, PreparedGrant};
use crate::world::publish::status_of;
use crate::world::{AbilityDefinition, CuePhase, GrantOptions, Notice, World};
use std::rc::Rc;

/// A saved ability with its instances, none for one the game no longer has.
pub(super) type Direct = Option<(Rc<AbilityDefinition>, Vec<Instance>, GrantOptions)>;

/// The instances and grants a record needs, built while the entity is still whole.
struct Built {
    direct: Vec<Direct>,
    granted: Vec<Option<Vec<PreparedGrant>>>,
    /// The instance of its grant that each saved run goes to.
    runs: Vec<Option<usize>>,
}

impl World {
    /// Replace what `entity` holds with a record written by [`World::save`]. The entity is reset
    /// first, so what another system had put on it is gone and that system puts it again: restore
    /// the entity, then its equipment and its state trees. It keeps its attribute sets, so it
    /// must have the sets the record names.
    ///
    /// An attribute, a loose tag, an effect or an ability the game no longer has is left out and
    /// named in the answer, which the caller warns of. A removed effect brings none of its
    /// modifiers, tags or grants, and a removed ability none of its runs. Empty when everything
    /// came back.
    pub fn restore(
        &mut self,
        entity: EntityId,
        catalog: &Catalog,
        bytes: &[u8],
    ) -> Result<Vec<String>, RestoreError> {
        if self.accepting(entity).ok_or(RestoreError::Gone)?.loading {
            return Err(RestoreError::Restoring);
        }
        let mut saved = self.decode(entity, catalog, bytes)?;
        let built = self.prepare_restore(entity, &mut saved)?;
        let skipped = std::mem::take(&mut saved.skipped);
        self.reset(entity).map_err(|_| RestoreError::Gone)?;
        self.set_loading(entity, true);
        self.install(entity, saved, built);
        self.set_loading(entity, false);
        Ok(skipped)
    }

    fn set_loading(&mut self, entity: EntityId, loading: bool) {
        if let Some(held) = self.entity_mut(entity) {
            held.loading = loading;
        }
    }

    fn prepare_restore(
        &mut self,
        entity: EntityId,
        saved: &mut Saved,
    ) -> Result<Built, RestoreError> {
        let held = self.accepting(entity).ok_or(RestoreError::Gone)?;
        if let Some(queue) = &saved.queue {
            let fits = queue.commands.len() <= usize::from(self.limits.commands)
                && queue
                    .commands
                    .iter()
                    .all(|(delay, _)| held.commands.can_wait(*delay));
            if !fits {
                return Err(RestoreError::Capacity);
            }
        }
        let suppressed = held.suppress_grants;
        let mut room = usize::from(self.limits.abilities);
        let mut direct = Vec::with_capacity(saved.abilities.len());
        for held in std::mem::take(&mut saved.abilities) {
            let Some((definition, options)) = held else {
                direct.push(None);
                continue;
            };
            if suppressed {
                return Err(RestoreError::Suppressed);
            }
            room = room.checked_sub(1).ok_or(RestoreError::Capacity)?;
            let instances = self
                .build_instances(&definition)
                .map_err(|_| RestoreError::Instantiation)?;
            direct.push(Some((definition, instances, options)));
        }
        let mut granted = Vec::with_capacity(saved.effects.len());
        for effect in &saved.effects {
            let Some(effect) = effect else {
                granted.push(None);
                continue;
            };
            let grants = self
                .prepare_grants_within(&effect.spec, room, suppressed)
                .ok_or(RestoreError::Instantiation)?;
            room = room.saturating_sub(grants.len());
            granted.push(Some(grants));
        }
        let (runs, owned) = keep_instances(&saved.runs, &mut direct, &mut granted)?;
        self.fits(saved, owned)?;
        Ok(Built {
            direct,
            granted,
            runs,
        })
    }

    /// Whether the record fits the capacities an entity has, with the tags its runs own.
    fn fits(&self, saved: &Saved, mut tags: Vec<TagId>) -> Result<(), RestoreError> {
        let effects = || saved.effects.iter().flatten();
        let modifiers: usize = effects().map(|effect| effect.contributions.len()).sum();
        tags.extend(saved.tags.iter().map(|(tag, _)| *tag));
        for effect in effects() {
            tags.extend(effect.spec.definition.granted_tags());
        }
        tags.sort_unstable();
        tags.dedup();
        let fits = effects().count() <= usize::from(self.limits.effects)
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
        // The queue is held still until what it names is back. What is queued meanwhile goes
        // behind the saved commands.
        let reserved = saved.queue.as_ref().and_then(|queue| {
            let commands = self.commands_mut(entity)?;
            Some(commands.reserve(queue.order, queue.commands.len()))
        });
        let mut placed = Placed {
            effects: Vec::with_capacity(saved.effects.len()),
            abilities: Vec::with_capacity(built.direct.len()),
            runs: Vec::with_capacity(saved.runs.len()),
        };
        // Grants start nothing and nothing is judged again until every run is back on them.
        let was_restoring = self.set_restoring(entity, true);
        // The abilities come last, so that no tag coming back wakes one. Their places are kept.
        let mut left = built.direct.iter().flatten().count();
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
            let handle = effect
                .zip(grants)
                .and_then(|(effect, grants)| self.install_effect(entity, effect, grants));
            placed.effects.push(handle);
        }
        if self.life(entity) == Some(life) {
            self.install_bases(entity, &saved.bases);
            // The record holds what was already judged: what an item still has to bring back
            // must not inhibit an effect for the moment it is missing.
            self.forget_what_moved(entity);
        }
        self.end_mutation(entity);
        for held in built.direct {
            if self.life(entity) != Some(life) {
                break;
            }
            let Some((definition, instances, options)) = held else {
                placed.abilities.push(None);
                continue;
            };
            left = left.saturating_sub(1);
            self.keep_places(entity, left);
            // The place was counted and kept: only an entity that is gone refuses.
            let Ok(handle) = self.commit_grant(entity, definition, instances, options) else {
                break;
            };
            placed.abilities.push(Some(handle));
        }
        self.keep_places(entity, 0);
        for cue in saved.cues {
            if self.life(entity) != Some(life) {
                break;
            }
            self.place_cue(entity, cue, &placed, None);
        }
        let mut resumed = Vec::new();
        if self.life(entity) == Some(life) {
            resumed = self.resume_runs(entity, saved.runs, &built.runs, &mut placed);
        }
        // The tags the runs brought back wake nobody, as the loose ones did not.
        // A new life has none of them to be lenient with.
        if self.life(entity) == Some(life)
            && let Some(held) = self.entity_mut(entity)
        {
            held.abilities.woken.clear();
            // What a run requires may still be on its way, with the bag or a state tree.
            held.abilities.unjudged = !resumed.is_empty();
            for (handle, ..) in &resumed {
                if let Some(grant) = held.abilities.grant_mut(*handle) {
                    grant.restored_start = true;
                }
            }
        }
        self.set_restoring(entity, was_restoring);
        for (handle, index, activation) in resumed {
            self.call_restored(handle, index, activation);
        }
        if self.life(entity) == Some(life) {
            let granted = self.granted_list(entity);
            for &handle in &granted {
                self.granted_policy(handle);
            }
            self.recycle_abilities(granted);
        }
        let Some(reserved) = reserved else {
            return;
        };
        // A new life takes none of them, and still lets its queue go.
        let mut commands = Vec::new();
        if let Some(queue) = saved.queue
            && self.life(entity) == Some(life)
        {
            for (delay, command) in queue.commands {
                if let Some(command) = self.placed_command(entity, command, &placed) {
                    commands.push((delay, command));
                }
            }
        }
        if let Some(queue) = self.commands_mut(entity) {
            queue.put_back(reserved, commands);
        }
    }

    /// Says what it was before.
    fn set_restoring(&mut self, entity: EntityId, restoring: bool) -> bool {
        self.entity_mut(entity)
            .is_some_and(|held| std::mem::replace(&mut held.abilities.restoring, restoring))
    }

    fn keep_places(&mut self, entity: EntityId, places: usize) {
        if let Some(held) = self.entity_mut(entity) {
            held.abilities.kept = places;
        }
    }

    /// Put one effect back without applying it: no execution, no chain, no event and no cue of
    /// its application. Its persistent cues play again.
    fn install_effect(
        &mut self,
        entity: EntityId,
        saved: SavedEffect,
        grants: Vec<PreparedGrant>,
    ) -> Option<EffectHandle> {
        let SavedEffect {
            spec,
            stack_count,
            clock,
            inhibited,
            contributions,
        } = saved;
        let spec: Rc<EffectSpec> = Rc::new(spec);
        let held = self.entity_mut(entity)?;
        let handle = held.handles.effect()?;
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
        Some(handle)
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
