//! A loadout: attribute sets, effects and abilities given whole or not at all.

use super::{AbilityDefinition, GrantOptions};
use crate::attributes::SetHandle;
use crate::effects::EffectDefinition;
use crate::identity::{AbilityHandle, EffectHandle, EntityId};
use crate::world::{SetSetup, World};
use std::rc::Rc;

#[derive(Clone)]
pub struct AbilitySetEntry {
    pub definition: Rc<AbilityDefinition>,
    pub level: f64,
    pub input_id: Option<u32>,
}

#[derive(Clone, Default)]
pub struct AbilitySet {
    pub attribute_sets: Vec<SetSetup>,
    pub effects: Vec<Rc<EffectDefinition>>,
    pub abilities: Vec<AbilitySetEntry>,
}

#[derive(Clone, Copy, Debug)]
enum Given {
    AttributeSet(SetHandle),
    Effect(EffectHandle),
    Ability(AbilityHandle),
}

/// What one grant of a set gave, to take it back.
#[derive(Debug)]
pub struct AbilitySetHandles {
    entity: EntityId,
    /// In the order given.
    given: Vec<Given>,
}

impl AbilitySetHandles {
    pub fn abilities(&self) -> impl Iterator<Item = AbilityHandle> + '_ {
        self.given.iter().filter_map(|given| match given {
            Given::Ability(handle) => Some(*handle),
            _ => None,
        })
    }

    pub fn effects(&self) -> impl Iterator<Item = EffectHandle> + '_ {
        self.given.iter().filter_map(|given| match given {
            Given::Effect(handle) => Some(*handle),
            _ => None,
        })
    }
}

impl World {
    /// Give a set to an entity. `None` when any part of it cannot be given,
    /// and then none of it stays.
    pub fn grant_set(
        &mut self,
        entity: EntityId,
        set: &AbilitySet,
        level_multiplier: f64,
    ) -> Option<AbilitySetHandles> {
        self.accepting(entity)?;
        let mut handles = AbilitySetHandles {
            entity,
            given: Vec::with_capacity(
                set.attribute_sets.len() + set.effects.len() + set.abilities.len(),
            ),
        };
        if self.give_set(set, level_multiplier, &mut handles) {
            Some(handles)
        } else {
            self.take_back_set(&mut handles);
            None
        }
    }

    fn give_set(
        &mut self,
        set: &AbilitySet,
        level_multiplier: f64,
        handles: &mut AbilitySetHandles,
    ) -> bool {
        let entity = handles.entity;
        for setup in &set.attribute_sets {
            let Some(handle) = self.register_attribute_set(entity, setup) else {
                return false;
            };
            handles.given.push(Given::AttributeSet(handle));
        }
        for effect in &set.effects {
            let applied = self.apply(entity, Some(entity), effect, level_multiplier);
            if !applied.is_ok() {
                return false;
            }
            // An instant effect leaves nothing to take back.
            handles.given.extend(applied.handle.map(Given::Effect));
        }
        for entry in &set.abilities {
            let options = GrantOptions {
                level: entry.level * level_multiplier,
                input_id: entry.input_id,
                ..GrantOptions::default()
            };
            let Ok(handle) = self.grant(entity, &entry.definition, options) else {
                return false;
            };
            handles.given.push(Given::Ability(handle));
        }
        true
    }

    /// Take back what a grant of a set gave, the last thing first. False if
    /// the entity is gone.
    pub fn take_back_set(&mut self, handles: &mut AbilitySetHandles) -> bool {
        if !self.contains(handles.entity) {
            return false;
        }
        while let Some(given) = handles.given.pop() {
            // Whatever left by itself needs nothing more.
            match given {
                Given::Ability(handle) => {
                    let _gone = self.remove_ability(handle, super::RemovalPolicy::default());
                }
                Given::Effect(handle) => {
                    let _gone = self.remove_effect(handle, None);
                }
                Given::AttributeSet(handle) => {
                    self.unregister_attribute_set(handles.entity, handle);
                }
            }
        }
        true
    }
}
