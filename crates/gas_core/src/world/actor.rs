//! An entity as a whole: the host objects it stands for, what can be read of
//! it, and resetting or disposing it.

use super::{CancelReason, Notice, SetSetup, World};
use crate::attributes::{Attributes, SetHandle};
use crate::effects::{ActiveEffect, EvaluationStatus, Refusal};
use crate::identity::EntityId;
use crate::signals::Actor;
use crate::tags::TagCounts;
use std::rc::Rc;

/// The host objects an entity acts for. None is owned by the core.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActorInfo {
    pub owner: Option<Actor>,
    /// The body in the world; the owner when none is named.
    pub avatar: Option<Actor>,
    pub controller: Option<Actor>,
}

impl ActorInfo {
    pub fn new(owner: Option<Actor>, avatar: Option<Actor>, controller: Option<Actor>) -> Self {
        Self {
            owner,
            avatar: avatar.or(owner),
            controller,
        }
    }
}

/// The entity was disposed or never was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stale;

#[derive(Clone, Copy)]
pub struct EntityReading<'a> {
    pub id: EntityId,
    pub tags: &'a TagCounts,
    pub attributes: &'a Attributes,
    pub effects: &'a [ActiveEffect],
    pub actor: &'a ActorInfo,
}

impl World {
    pub fn reading(&self, entity: EntityId) -> Option<EntityReading<'_>> {
        self.entity(entity).map(|held| EntityReading {
            id: entity,
            tags: &held.tags,
            attributes: &held.attributes,
            effects: &held.effects,
            actor: &held.actor,
        })
    }

    /// Name the host objects, telling the abilities when the body changes.
    pub fn bind_actor(&mut self, entity: EntityId, info: ActorInfo) -> Result<(), Stale> {
        let held = self.entity_mut(entity).ok_or(Stale)?;
        let old = held.actor;
        held.actor = info;
        if old.avatar == info.avatar {
            return Ok(());
        }
        let granted = self.granted_list(entity);
        for &handle in &granted {
            if self
                .grant_ref(handle)
                .is_some_and(|grant| grant.definition.is_per_actor())
            {
                self.call_instance(handle, 0, |ability, cx| {
                    ability.avatar_changed(cx, old.avatar, info.avatar);
                });
            }
        }
        self.recycle_abilities(granted);
        self.emit(entity, Notice::ActorInfoChanged { old, new: info });
        Ok(())
    }

    /// What effects made by this entity act from.
    pub fn effect_target(&self, entity: EntityId) -> Actor {
        let bound = self
            .entity(entity)
            .and_then(|held| held.actor.avatar.or(held.actor.owner));
        match bound {
            Some(actor) => actor,
            None => Actor::Entity(entity),
        }
    }

    /// Give an entity one more set, leaving its other values alone. `None`
    /// when it does not fit the declared capacity.
    pub fn register_attribute_set(
        &mut self,
        entity: EntityId,
        setup: &SetSetup,
    ) -> Option<SetHandle> {
        self.accepting(entity)?;
        let held = self.entity_mut(entity)?;
        let mut not_finite = None;
        let handle = held
            .attributes
            .adopt(&setup.definition, |attribute| not_finite = Some(attribute))
            .ok()?;
        if let Some(rules) = &setup.execute {
            held.rules.push((setup.definition.name, Rc::clone(rules)));
        }
        if let Some(attribute) = not_finite {
            let refusal = Refusal::new(EvaluationStatus::NonFinite, attribute);
            self.emit(entity, Notice::Refused(refusal));
        }
        Some(handle)
    }

    /// Let go of a set. Modifiers stay: they name attributes.
    pub fn unregister_attribute_set(&mut self, entity: EntityId, handle: SetHandle) -> bool {
        let Some(held) = self.entity_mut(entity) else {
            return false;
        };
        if !held.attributes.release(handle) {
            return false;
        }
        let attributes = &held.attributes;
        held.rules.retain(|entry| attributes.holds_set(entry.0));
        true
    }

    /// Which life of the entity this is. It moves at every reset, which takes away everything
    /// that was put on the entity before it.
    pub fn life(&self, entity: EntityId) -> Option<u64> {
        self.entity(entity).map(|held| held.epoch)
    }

    /// Cancel, remove and forget everything, leaving the entity to start over.
    pub fn reset(&mut self, entity: EntityId) -> Result<(), Stale> {
        let held = self.entity_mut(entity).ok_or(Stale)?;
        if held.resetting {
            return Ok(());
        }
        held.resetting = true;
        self.cancel_commands(entity);
        self.abort_all(entity, CancelReason::Cleanup);
        self.remove_all_cues(entity);
        self.cleanup(entity);
        self.clear_abilities(entity);
        let Some(held) = self.entity_mut(entity) else {
            return Ok(());
        };
        held.tags.clear_all();
        held.resetting = false;
        if held.leaving {
            self.forget(entity);
        }
        Ok(())
    }

    /// Remove an entity with everything it holds.
    pub fn dispose(&mut self, entity: EntityId) -> Result<(), Stale> {
        let held = self.entity_mut(entity).ok_or(Stale)?;
        held.leaving = true;
        // A reset under way disposes it when it ends.
        if !held.resetting {
            self.reset(entity)?;
        }
        Ok(())
    }

    fn forget(&mut self, entity: EntityId) {
        if self.slots.release(entity)
            && let Some(slot) = self.entities.get_mut(entity.slot() as usize)
        {
            *slot = None;
        }
    }

    /// An entity that can be given work.
    pub(super) fn accepting(&self, entity: EntityId) -> Option<&super::entity::Entity> {
        self.entity(entity).filter(|held| !held.resetting)
    }
}
