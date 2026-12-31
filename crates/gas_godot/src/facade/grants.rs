//! Grants by instance: what a graph does when an entity holds the same ability twice and the
//! name cannot say which one. Each function is one call of the world on the grant it is given,
//! and a grant that belongs to another entity, or is leaving, is refused before anything runs.

use super::{names, on_entity, tag_of};
use crate::report::{refused, report};
use crate::{AbilitySystemComponent, GasGrant};
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::signals::EventData;
use gas_core::world::{
    AbilityDefinition, ActivationContext, GrantOptions, GrantSource, RemovalPolicy, World,
};
use godot::prelude::*;
use std::rc::Rc;

/// Whether `handle` is a grant of `owner` that is not on its way out.
fn usable(world: &World, owner: EntityId, handle: AbilityHandle) -> bool {
    handle.entity() == owner
        && world
            .ability(handle)
            .is_some_and(|grant| !grant.pending_remove)
}

/// The grants of `definition` that `entity` holds and are not on their way out.
pub(super) fn grants_of<'a>(
    world: &'a World,
    entity: EntityId,
    definition: &'a Rc<AbilityDefinition>,
) -> impl Iterator<Item = AbilityHandle> + 'a {
    world.abilities(entity).filter(move |&handle| {
        world
            .ability(handle)
            .is_some_and(|grant| !grant.pending_remove && Rc::ptr_eq(grant.definition, definition))
    })
}

fn refuse_foreign() {
    refused(&["GAS_Core: the grant is not one of this component's, or it is gone."]);
}

impl AbilitySystemComponent {
    /// Grants the named ability once and answers the grant it made.
    pub(super) fn grant_handle(&self, name: &StringName) -> Option<AbilityHandle> {
        let mut made = None;
        on_entity(self, |world, library, entity| {
            let Some(definition) = names::ability(library, name) else {
                report(&["GAS_Core: no ability is named ", &name.to_string()]);
                return false;
            };
            let options = GrantOptions {
                source: Some(GrantSource::Named(Rc::from("graph"))),
                ..GrantOptions::default()
            };
            made = world.grant(entity, &definition, options).ok();
            made.is_some()
        });
        made
    }

    /// Runs `work` on a grant of this component, or refuses a grant that is not one.
    fn on_grant(
        &self,
        grant: &Gd<GasGrant>,
        work: impl FnOnce(&mut World, EntityId, AbilityHandle) -> bool,
    ) -> bool {
        let handle = grant.bind().handle();
        on_entity(self, |world, _, entity| {
            if !usable(world, entity, handle) {
                refuse_foreign();
                return false;
            }
            work(world, entity, handle)
        })
    }
}

#[godot_api(secondary)]
impl AbilitySystemComponent {
    /// Grants the ability and gives the grant back, or nothing when the world said no.
    #[func]
    pub fn grant_ability_ref(&self, name: StringName) -> Option<Gd<GasGrant>> {
        self.grant_handle(&name).map(GasGrant::wrap)
    }

    /// Every grant of the ability this entity holds, in the order they were made.
    #[func]
    pub fn ability_grants(&self, name: StringName) -> Array<Gd<GasGrant>> {
        let mut found = Vec::new();
        on_entity(self, |world, library, entity| {
            let Some(definition) = names::ability(library, &name) else {
                report(&["GAS_Core: no ability is named ", &name.to_string()]);
                return false;
            };
            found = grants_of(world, entity, &definition).collect();
            true
        });
        found.into_iter().map(GasGrant::wrap).collect()
    }

    /// The level the entity holds the ability at, such as the rank of a spell;
    /// 0 when it does not hold it. With several grants, that of the first one,
    /// as `ability_grants` lists them.
    #[func]
    pub fn get_ability_level(&self, name: StringName) -> f64 {
        let mut level = 0.0;
        on_entity(self, |world, library, entity| {
            let Some(definition) = names::ability(library, &name) else {
                report(&["GAS_Core: no ability is named ", &name.to_string()]);
                return false;
            };
            let first = grants_of(world, entity, &definition).next();
            level = first
                .and_then(|handle| world.ability(handle))
                .map_or(0.0, |held| held.level);
            true
        });
        level
    }

    /// Gives the grant its input slot; the others lose it when `exclusive`.
    #[func]
    pub fn bind_grant_input(&self, grant: Gd<GasGrant>, input: i64, exclusive: bool) -> bool {
        let Ok(input) = u32::try_from(input) else {
            return false;
        };
        self.on_grant(&grant, |world, _, handle| {
            world.bind_ability_input(handle, input, exclusive)
        })
    }

    /// Asks the world to activate this grant. The world may say no for a cost, a cooldown or a tag.
    #[func]
    pub fn try_activate_grant(&self, grant: Gd<GasGrant>) -> bool {
        self.on_grant(&grant, |world, _, handle| {
            world
                .try_activate(handle, ActivationContext::default())
                .is_ok()
        })
    }

    /// Activates this grant as if `event` had come from this entity to `target`.
    #[func]
    pub fn activate_grant_on(
        &self,
        grant: Gd<GasGrant>,
        event: StringName,
        target: Gd<AbilitySystemComponent>,
    ) -> bool {
        // The target may be this very component, already borrowed by the call.
        let to = if target.instance_id() == self.to_gd().instance_id() {
            self.entity()
        } else {
            target.bind().entity()
        };
        let Some(to) = to else {
            report(&["GAS_Core: the target component is not ready."]);
            return false;
        };
        self.on_grant(&grant, |world, entity, handle| {
            if !world.contains(to) {
                report(&["GAS_Core: the target is gone."]);
                return false;
            }
            let Some(tag) = tag_of(world, &event) else {
                return false;
            };
            let mut data = EventData::new(tag);
            data.instigator = Some(entity);
            data.target = Some(to);
            let context = world.context_from_event(data);
            world.try_activate(handle, context).is_ok()
        })
    }

    /// Cancels what runs of this grant and keeps it granted. `false` when
    /// nothing that can be cancelled was running.
    #[func]
    pub fn cancel_grant(&self, grant: Gd<GasGrant>) -> bool {
        self.on_grant(&grant, |world, _, handle| world.cancel_ability(handle))
    }

    /// Takes this grant away at once; the other grants of the ability stay.
    #[func]
    pub fn remove_grant(&self, grant: Gd<GasGrant>) -> bool {
        self.on_grant(&grant, |world, _, handle| {
            world
                .remove_ability(handle, RemovalPolicy::CancelImmediately)
                .is_ok()
        })
    }

    /// The input with this number went down: the grants bound to it hear it, and
    /// so do the waits for it. False when it is no input or the entity is not ready.
    #[func]
    pub fn press_input(&self, input: i64) -> bool {
        let Ok(input) = u32::try_from(input) else {
            return false;
        };
        on_entity(self, |world, _, entity| {
            world.press(entity, input);
            true
        })
    }

    /// The input with this number went up.
    #[func]
    pub fn release_input(&self, input: i64) -> bool {
        let Ok(input) = u32::try_from(input) else {
            return false;
        };
        on_entity(self, |world, _, entity| {
            world.release(entity, input);
            true
        })
    }

    /// Says yes to what this entity's tasks ask. True when it reached the entity.
    #[func]
    pub fn confirm_input(&self) -> bool {
        on_entity(self, |world, _, entity| {
            world.confirm(entity);
            true
        })
    }

    /// Says no to what this entity's tasks ask. True when it reached the entity.
    #[func]
    pub fn cancel_input(&self) -> bool {
        on_entity(self, |world, _, entity| {
            world.cancel_input(entity);
            true
        })
    }
}
