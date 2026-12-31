//! What a graph or a script does to an entity, by the names the game declared.
//!
//! Each function is one call of the world on this component's entity: the
//! same call Rust code makes through [`crate::with_world`]. Definitions are
//! found by the names of the registered library, tags by their dotted names.
//! Nothing here keeps a state of its own, and a name nobody declared is
//! reported in the engine's error list and answered with `false`.

use crate::locator::actor;
use crate::report::report;
use crate::{AbilitySystemComponent, library, with_world};
use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::signals::{Actor, CueParams, EventData};
use gas_core::tags::{TagChange, TagId};
use gas_core::world::{ActivationContext, RemovalPolicy, World};
use godot::prelude::*;
use std::rc::Rc;

mod apply;
mod cooldowns;
mod grants;
mod names;
mod net;
mod outgoing;
mod save;
mod timing;

pub(crate) use names::{Names, attribute_name, failure_name, tag_name};
pub use outgoing::GasSpec;

fn tag_of(world: &World, name: &StringName) -> Option<TagId> {
    let found = names::tag(world, name);
    if found.is_none() {
        report(&["GAS_Core: no tag is named ", &name.to_string()]);
    }
    found
}

fn unheld(name: &StringName) {
    report(&[
        "GAS_Core: the entity holds no attribute ",
        &name.to_string(),
        ": no set named in its attribute_sets declares it.",
    ]);
}

fn changed(change: TagChange) -> bool {
    !matches!(change, TagChange::None | TagChange::Refused)
}

/// Runs `work` on the entity of `component`, and answers `false` when it has
/// none or the world cannot be lent.
fn on_entity(
    component: &AbilitySystemComponent,
    work: impl FnOnce(&mut World, &Library, EntityId) -> bool,
) -> bool {
    let (Some(entity), Some(library)) = (component.entity(), library()) else {
        report(&["GAS_Core: the component is not ready, or no world is installed."]);
        return false;
    };
    match with_world(|world| work(world, &library, entity)) {
        Ok(done) => done,
        Err(error) => {
            report(&["GAS_Core: ", error.reason()]);
            false
        }
    }
}

#[godot_api(secondary)]
impl AbilitySystemComponent {
    /// Whether the entity has the tag or one below it.
    #[func]
    pub fn has_tag(&self, tag: StringName) -> bool {
        self.tag_count(tag) > 0
    }

    /// How many times the tag, or one below it, is held.
    #[func]
    pub fn tag_count(&self, tag: StringName) -> i64 {
        let mut count = 0;
        on_entity(self, |world, _, entity| {
            if let (Some(id), Some(held)) = (tag_of(world, &tag), world.tags(entity)) {
                count = i64::from(held.count(id));
            }
            true
        });
        count
    }

    #[func]
    pub fn add_loose_tag(&self, tag: StringName) -> bool {
        on_entity(self, |world, _, entity| {
            tag_of(world, &tag).is_some_and(|id| changed(world.add_tag(entity, id)))
        })
    }

    #[func]
    pub fn remove_loose_tag(&self, tag: StringName) -> bool {
        on_entity(self, |world, _, entity| {
            tag_of(world, &tag).is_some_and(|id| changed(world.remove_tag(entity, id)))
        })
    }

    /// The current value of an attribute, base and modifiers together.
    #[func]
    pub fn get_attribute(&self, name: StringName) -> f64 {
        self.reading(&name, false)
    }

    /// The base value of an attribute.
    #[func]
    pub fn get_base_attribute(&self, name: StringName) -> f64 {
        self.reading(&name, true)
    }

    #[func]
    pub fn set_base_attribute(&self, name: StringName, value: f64) -> bool {
        on_entity(self, |world, library, entity| {
            let Some(id) = names::attribute(library, &name) else {
                report(&["GAS_Core: no attribute is named ", &name.to_string()]);
                return false;
            };
            let held = world.attributes(entity).and_then(|held| held.base(id));
            if held.is_none() {
                unheld(&name);
                return false;
            }
            world.set_base(entity, id, value).is_ok()
        })
    }

    /// Removes every active effect made from the definition; how many went.
    #[func]
    pub fn remove_effect(&self, name: StringName) -> i64 {
        let mut removed = 0;
        on_entity(self, |world, library, entity| {
            let Some(definition) = names::effect(library, &name) else {
                report(&["GAS_Core: no effect is named ", &name.to_string()]);
                return false;
            };
            let gone = world.remove_effects_of(entity, &definition);
            removed = gone as i64;
            true
        });
        removed
    }

    #[func]
    pub fn has_effect(&self, name: StringName) -> bool {
        on_entity(self, |world, library, entity| {
            names::effect(library, &name).is_some_and(|definition| {
                world
                    .effects(entity)
                    .iter()
                    .any(|held| Rc::ptr_eq(&held.spec().definition, &definition))
            })
        })
    }

    /// Grants an ability of the library, under the name of this node as its source.
    #[func]
    pub fn grant_ability(&self, name: StringName) -> bool {
        self.grant_handle(&name).is_some()
    }

    #[func]
    pub fn remove_ability(&self, name: StringName) -> bool {
        self.with_ability(&name, |world, handle| {
            world
                .remove_ability(handle, RemovalPolicy::AfterActiveEnd)
                .is_ok()
        })
    }

    #[func]
    pub fn has_ability(&self, name: StringName) -> bool {
        on_entity(self, |world, library, entity| {
            let Some(definition) = names::ability(library, &name) else {
                report(&["GAS_Core: no ability is named ", &name.to_string()]);
                return false;
            };
            grants::grants_of(world, entity, &definition)
                .next()
                .is_some()
        })
    }

    /// Asks the granted ability to activate; the world may refuse for a cost, a cooldown or a tag.
    #[func]
    pub fn try_activate_ability(&self, name: StringName) -> bool {
        self.with_ability(&name, |world, handle| {
            world
                .try_activate(handle, ActivationContext::default())
                .is_ok()
        })
    }

    /// Whether the granted ability would activate now: no cost, cooldown or tag
    /// refuses it. Nothing is spent or started.
    #[func]
    pub fn can_activate_ability(&self, name: StringName) -> bool {
        self.with_ability(&name, |world, handle| world.can_activate(handle).is_ok())
    }

    /// Spends turns of this entity's turn-based effects and cooldowns. The
    /// turn manager of the game calls it; frames never spend them. `false`
    /// when nothing was spent: fewer than one turn, or a call from inside
    /// another advance.
    #[func]
    pub fn advance_turn(&self, #[opt(default = 1)] turns: i64) -> bool {
        let Ok(turns) = u32::try_from(turns) else {
            return false;
        };
        on_entity(self, |world, _, entity| world.advance_turns(entity, turns))
    }

    #[func]
    pub fn cancel_all_abilities(&self) -> bool {
        on_entity(self, |world, _, entity| {
            world.cancel_all_abilities(entity);
            true
        })
    }

    /// Cancels what runs of every grant of the named ability, from outside it.
    /// `false` when nothing that can be cancelled was running.
    #[func]
    pub fn cancel_ability(&self, name: StringName) -> bool {
        on_entity(self, |world, library, entity| {
            let Some(definition) = names::ability(library, &name) else {
                report(&["GAS_Core: no ability is named ", &name.to_string()]);
                return false;
            };
            world.cancel_ability_definition(entity, &definition)
        })
    }

    /// Cancels what runs of every ability that carries `tag` or a tag under it.
    /// `false` when nothing that can be cancelled was running.
    #[func]
    pub fn cancel_abilities_with_tag(&self, tag: StringName) -> bool {
        on_entity(self, |world, _, entity| {
            let found = tag_of(world, &tag);
            found.is_some_and(|tag| world.cancel_abilities_with_tags(entity, &[tag]))
        })
    }

    /// Tells this entity that something happened, and starts what listens for it.
    #[func]
    pub fn send_gameplay_event(&self, tag: StringName, magnitude: f64) -> bool {
        on_entity(self, |world, _, entity| {
            let Some(id) = tag_of(world, &tag) else {
                return false;
            };
            let mut event = EventData::new(id);
            event.target = Some(entity);
            event.magnitude = magnitude;
            world.send_event(entity, event)
        })
    }

    /// As `send_gameplay_event`, about another entity: an ability waiting here reads it as the
    /// target of the event, such as one that a search found.
    #[func]
    pub fn send_gameplay_event_about(
        &self,
        tag: StringName,
        magnitude: f64,
        target: Gd<AbilitySystemComponent>,
    ) -> bool {
        let Some(about) = self.entity_of(&target) else {
            return false;
        };
        on_entity(self, |world, _, entity| {
            if !world.contains(about) {
                report(&["GAS_Core: the target is gone."]);
                return false;
            }
            let Some(id) = tag_of(world, &tag) else {
                return false;
            };
            let mut event = EventData::new(id);
            event.target = Some(about);
            event.magnitude = magnitude;
            world.send_event(entity, event)
        })
    }

    /// Plays a cue of the game on this entity.
    #[func]
    pub fn execute_gameplay_cue(&self, tag: StringName) -> bool {
        on_entity(self, |world, _, entity| {
            tag_of(world, &tag).is_some_and(|id| world.execute_cue(entity, CueParams::new(id)))
        })
    }

    /// As `execute_gameplay_cue`, telling the cue where it happens, the way the surface there
    /// faces, who caused it and how much: each arrives in its `CueArgs`. `location` and
    /// `normal` are a `Vector3` or null; `instigator` is a node or null.
    #[func]
    pub fn execute_gameplay_cue_with(
        &self,
        tag: StringName,
        location: Variant,
        normal: Variant,
        instigator: Option<Gd<Node>>,
        #[opt(default = 0.0)] magnitude: f64,
    ) -> bool {
        let (Some(location), Some(normal)) = (spot(&location), spot(&normal)) else {
            report(&["GAS_Core: the location or normal of a cue is not a finite Vector3."]);
            return false;
        };
        if !magnitude.is_finite() {
            report(&["GAS_Core: the magnitude of a cue is not a finite number."]);
            return false;
        }
        let instigator = instigator.map(|node| {
            let component = node.clone().try_cast::<AbilitySystemComponent>().ok();
            component
                .and_then(|component| self.entity_of(&component))
                .map_or_else(|| actor(&node), Actor::Entity)
        });
        on_entity(self, |world, _, entity| {
            tag_of(world, &tag).is_some_and(|id| {
                let mut params = CueParams::new(id);
                params.location = location;
                params.normal = normal;
                params.instigator = instigator;
                params.set_magnitude(magnitude, 0.0, 1.0);
                world.execute_cue(entity, params)
            })
        })
    }
}

/// The place `value` names: none for null, and nothing at all for what is no place.
fn spot(value: &Variant) -> Option<Option<[f32; 3]>> {
    if value.is_nil() {
        return Some(None);
    }
    let at = value.try_to::<Vector3>().ok().filter(|at| at.is_finite())?;
    Some(Some([at.x, at.y, at.z]))
}

impl AbilitySystemComponent {
    /// The entity of `target`, said to be missing when it is not ready.
    fn entity_of(&self, target: &Gd<AbilitySystemComponent>) -> Option<EntityId> {
        // The target may be this very component, already borrowed by the call.
        let of = if target.instance_id() == self.to_gd().instance_id() {
            self.entity()
        } else {
            target.bind().entity()
        };
        if of.is_none() {
            report(&["GAS_Core: the target component is not ready."]);
        }
        of
    }

    fn reading(&self, name: &StringName, base: bool) -> f64 {
        let mut value = 0.0;
        on_entity(self, |world, library, entity| {
            let Some(id) = names::attribute(library, name) else {
                report(&["GAS_Core: no attribute is named ", &name.to_string()]);
                return false;
            };
            let held = world.attributes(entity);
            let Some(number) = held.and_then(|held| {
                if base {
                    held.base(id)
                } else {
                    held.current(id)
                }
            }) else {
                unheld(name);
                return false;
            };
            value = number;
            true
        });
        value
    }

    /// Runs `work` on the grant of the named ability. With several, the name means the
    /// first one, as `ability_grants` lists them.
    fn with_ability(
        &self,
        name: &StringName,
        work: impl FnOnce(&mut World, gas_core::identity::AbilityHandle) -> bool,
    ) -> bool {
        on_entity(self, |world, library, entity| {
            let Some(definition) = names::ability(library, name) else {
                report(&["GAS_Core: no ability is named ", &name.to_string()]);
                return false;
            };
            let held = world.first_grant(entity, &definition);
            held.is_some_and(|handle| work(world, handle))
        })
    }
}

/// The first grant of the named ability that `entity` holds.
pub fn ability_handle(
    world: &mut World,
    entity: gas_core::identity::EntityId,
    name: &str,
) -> Option<gas_core::identity::AbilityHandle> {
    let library = crate::host::library()?;
    let definition = library.find_ability(name)?;
    world.first_grant(entity, definition)
}
